//! Records a phrase for tab: a bar of count-in, then the playing. As the clock is its own, it knows
//! where every beat is.

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use nice_plug::prelude::AtomicF32;

use super::jam::{self, Meter};
use super::phrase::{Phrase, Sound};
use super::{Grid, ear};
use crate::dsp::handover::Shared;
use crate::dsp::timing::Song;

pub const LONGEST_SECONDS: f32 = 180.0;
/// Who comes in a little early is still heard, in beats before the first one.
const EARLY: f64 = 0.5;
const FADE_SECONDS: f32 = 0.005;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Idle,
    /// Counting in, or recording once that is over.
    Playing,
    /// Looking for the notes.
    Finding,
}

struct Recording {
    /// Set aside before, so that the audio thread only fills it.
    sound: Vec<f32>,
    rate: f32,
    meter: Meter,
    /// Where the song was at the first sample, if it leads instead of the count-in.
    start: f64,
}

/// The recording while it is played to check the tab.
struct Playing {
    sound: Arc<Sound>,
    /// The next sample of it.
    at: f64,
    gain: f32,
}

#[derive(Default)]
pub struct TabControl {
    stage: AtomicU8,
    is_ending: AtomicBool,
    room: Shared<Option<Box<Recording>>>,
    done: Shared<Option<Box<Recording>>>,
    /// In beats from the first one after the count-in.
    beat: AtomicF32,
    rate: AtomicF32,
    /// Of the project, or zero for none.
    tempo: AtomicF32,
    phrase: Mutex<Option<Arc<Phrase>>>,
    /// The fret that new tabs are played around, or zero for none.
    near: AtomicI32,
    message: Mutex<String>,
    /// Only freed by the window, as the audio thread must not.
    playing: Shared<Option<Playing>>,
    is_hushed: AtomicBool,
    /// Where it plays, in seconds from the start and one more, or zero while it doesn't.
    place: AtomicF32,
    /// Held while something is worked out on another thread. See `CatchControl::rest`.
    work: Mutex<()>,
}

fn open<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl TabControl {
    pub fn stage(&self) -> Stage {
        match self.stage.load(Ordering::Acquire) {
            0 => Stage::Idle,
            1 => Stage::Playing,
            _ => Stage::Finding,
        }
    }

    fn go(&self, stage: Stage) {
        self.stage.store(stage as u8, Ordering::Release);
    }

    /// Below zero while it counts in.
    pub fn beat(&self) -> f32 {
        self.beat.load(Ordering::Relaxed)
    }

    pub fn project_tempo(&self) -> Option<f32> {
        Some(self.tempo.load(Ordering::Relaxed)).filter(|tempo| *tempo > 0.0)
    }

    pub fn show_tempo(&self, tempo: Option<f64>) {
        self.tempo.store(tempo.unwrap_or(0.0) as f32, Ordering::Relaxed);
    }

    pub fn use_rate(&self, rate: f32) {
        self.rate.store(rate, Ordering::Relaxed);
    }

    pub fn phrase(&self) -> Option<Arc<Phrase>> {
        open(&self.phrase).clone()
    }

    pub fn near(&self) -> Option<i32> {
        Some(self.near.load(Ordering::Relaxed)).filter(|fret| *fret > 0)
    }

    /// Where on the neck tabs are played from now on.
    pub fn play_near(&self, near: Option<i32>) {
        self.near.store(near.unwrap_or(0), Ordering::Relaxed);
    }

    /// Puts a corrected phrase in place of the one there.
    pub fn change(&self, phrase: Arc<Phrase>) {
        *open(&self.phrase) = Some(phrase);
    }

    /// Plays a recording from a moment on, in seconds.
    pub fn play(&self, sound: Arc<Sound>, from: f64) {
        let at = from.max(0.0) * f64::from(sound.rate);
        self.is_hushed.store(false, Ordering::Relaxed);
        self.place.store(1.0 + from.max(0.0) as f32, Ordering::Relaxed);
        let _old = self.playing.wait().replace(Playing { sound, at, gain: 0.0 });
    }

    pub fn hush(&self) {
        self.is_hushed.store(true, Ordering::Relaxed);
    }

    /// Where the recording is played, in seconds.
    pub fn place(&self) -> Option<f32> {
        Some(self.place.load(Ordering::Relaxed) - 1.0).filter(|place| *place >= 0.0)
    }

    /// Puts the recording in place of the guitar while it is played. For the audio thread.
    pub fn play_into(&self, rate: f32, left: &mut [f32], right: &mut [f32]) {
        if self.place().is_none() {
            return;
        }
        let Some(mut playing) = self.playing.peek() else { return };
        let Some(Playing { sound, at, gain }) = &mut *playing else { return };
        let is_hushed = self.is_hushed.load(Ordering::Relaxed);
        let fade = if is_hushed { -1.0 } else { 1.0 } / (FADE_SECONDS * rate);
        for (left, right) in left.iter_mut().zip(right) {
            *gain = (*gain + fade).clamp(0.0, 1.0);
            let share = at.fract() as f32;
            let sample = |index: usize| sound.samples.get(index).copied().unwrap_or(0.0);
            let (this, next) = (sample(*at as usize), sample(*at as usize + 1));
            (*left, *right) = ([*gain * (this + share * (next - this)); 2]).into();
            *at += f64::from(sound.rate / rate);
        }
        let is_over = is_hushed && *gain == 0.0 || *at >= sound.samples.len() as f64;
        let place = if is_over { 0.0 } else { 1.0 + (*at / f64::from(sound.rate)) as f32 };
        self.place.store(place, Ordering::Relaxed);
    }

    pub fn message(&self) -> String {
        open(&self.message).clone()
    }

    fn tell(&self, text: impl Into<String>) {
        *open(&self.message) = text.into();
    }

    /// Sets memory aside, and has the audio thread count in. Not for that one.
    pub fn start(&self, meter: Meter) {
        let rate = self.rate.load(Ordering::Relaxed);
        if self.stage() != Stage::Idle || rate <= 0.0 {
            return;
        }
        self.hush();
        let _work = open(&self.work);
        let mut sound = vec![0.0; (LONGEST_SECONDS * rate) as usize];
        // The system only hands memory over once it is written to.
        sound.iter_mut().step_by(1_024).for_each(|x| *std::hint::black_box(x) = 0.0);
        sound.clear();
        self.tell("");
        self.is_ending.store(false, Ordering::Relaxed);
        self.beat.store(-(meter.count as f32), Ordering::Relaxed);
        let old = self.room.wait().replace(Box::new(Recording { sound, rate, meter, start: 0.0 }));
        drop(old);
        self.go(Stage::Playing);
    }

    pub fn stop(&self) {
        self.is_ending.store(true, Ordering::Relaxed);
    }

    /// Finds the notes of what was recorded. `delay_ms` is how late the interface brings the guitar.
    /// Not for the audio thread.
    pub fn find(&self, delay_ms: f32) {
        let _work = open(&self.work);
        let Some(recording) = self.done.wait().take() else { return };
        let Recording { sound, rate, meter, start } = *recording;
        let frames: Vec<_> = sound.iter().map(|x| [*x; 2]).collect();
        let notes = ear::find_notes(&frames, rate);
        let late = f64::from(delay_ms) / 60_000.0 * meter.tempo;
        // What was set aside for a longer recording isn't needed.
        let sound = Arc::new(Sound { samples: sound.as_slice().into(), rate });
        let grid = Grid::new(meter.tempo, start - late, meter.count, meter.unit);
        let grid = grid.ok_or("This tempo or time signature can't be written down.".to_owned());
        self.finish(grid.map(|grid| Phrase { notes, grid, sound, moves: Vec::new(), near: None }));
    }

    /// Makes the tab of a jam that was caught, whose beats have to be guessed.
    pub fn open_jam(&self, jam: &std::path::Path, meter: Option<Meter>) {
        let _work = open(&self.work);
        self.go(Stage::Finding);
        self.finish(jam::find_notes(jam, meter));
    }

    fn finish(&self, phrase: Result<Phrase, String>) {
        match phrase {
            Ok(phrase) if phrase.notes.is_empty() => self.tell("No notes were heard."),
            Ok(phrase) => {
                self.tell("");
                self.change(Arc::new(Phrase { near: self.near(), ..phrase }));
            }
            Err(why) => self.tell(why),
        }
        self.go(Stage::Idle);
    }

    /// Gives up on a recording and waits for what is still being worked out, before the plugin may
    /// be unloaded.
    pub fn rest(&self) {
        drop(open(&self.work));
        if self.stage() == Stage::Playing {
            self.go(Stage::Idle);
        }
    }
}

/// The audio thread's side.
#[derive(Default)]
pub struct Tabber {
    recording: Option<Box<Recording>>,
    /// Beats from the first one, at the next sample.
    at: f64,
    /// Whether the song of the host leads.
    has_song: bool,
}

/// What the plugin has to do for a buffer.
#[derive(Debug, Default, PartialEq)]
pub struct Turn {
    /// Where the click is, if there should be one.
    pub click: Option<ClickAt>,
    /// Whether the notes have to be found now, on another thread.
    pub has_ended: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClickAt {
    pub at: f64,
    pub beats: i64,
    pub beat: f64,
    pub tempo: f32,
}

impl From<ClickAt> for Song {
    fn from(ClickAt { at, beats, beat, tempo }: ClickAt) -> Self {
        Self { at, bar: 0.0, beat, beats, tempo }
    }
}

impl Tabber {
    /// Takes in the guitar. While the host plays a song that leads, and otherwise a count-in and a
    /// click do.
    pub fn hear(
        &mut self,
        control: &TabControl,
        song: Option<Song>,
        left: &[f32],
        right: &[f32],
    ) -> Turn {
        if control.stage() != Stage::Playing {
            // Freed by the other side, as this thread must not.
            if self.recording.is_some()
                && let Some(mut room) = control.room.peek()
                && room.is_none()
            {
                *room = self.recording.take();
            }
            return Turn::default();
        }
        if self.recording.is_none() {
            self.recording = control.room.peek().and_then(|mut room| room.take());
            let Some(recording) = &mut self.recording else { return Turn::default() };
            self.has_song = song.is_some();
            let beat = 4.0 / f64::from(recording.meter.unit);
            match song {
                Some(song) => {
                    recording.meter.tempo = f64::from(song.tempo);
                    (self.at, recording.start) = (song.at - song.bar, song.at - song.bar);
                }
                None => {
                    self.at = -beat * f64::from(recording.meter.count);
                    recording.start = -beat * EARLY;
                }
            }
        }
        let Some(recording) = &mut self.recording else { return Turn::default() };
        let beat = 4.0 / f64::from(recording.meter.unit);
        let per_sample = recording.meter.tempo / 60.0 / f64::from(recording.rate);
        let click = (!self.has_song).then_some(ClickAt {
            at: self.at,
            beats: i64::from(recording.meter.count),
            beat,
            tempo: recording.meter.tempo as f32,
        });
        let first = self.at;
        let mut is_full = false;
        for (index, (left, right)) in left.iter().zip(right).enumerate() {
            if first + index as f64 * per_sample < recording.start {
                continue;
            }
            is_full = recording.sound.len() == recording.sound.capacity();
            if is_full {
                break;
            }
            recording.sound.push(0.5 * (left + right));
        }
        self.at += left.len() as f64 * per_sample;
        control.beat.store((self.at / beat) as f32, Ordering::Relaxed);
        // A song that stops has nothing more to say, either.
        let is_over = self.has_song && song.is_none();
        if (is_full || is_over || control.is_ending.load(Ordering::Relaxed))
            && let Some(mut done) = control.done.peek()
            && done.is_none()
        {
            *done = self.recording.take();
            control.go(Stage::Finding);
            return Turn { click: None, has_ended: true };
        }
        Turn { click, has_ended: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;
    const METER: Meter = Meter { tempo: 120.0, count: 4, unit: 4 };
    const STRINGS: [i32; 6] = [40, 45, 50, 55, 59, 64];

    /// Plucks notes at beats of 120 bpm, so many milliseconds late.
    fn play(notes: &[(f32, i32)], late_ms: f32, seconds: f32) -> Vec<f32> {
        let mut sound = vec![0.0; (seconds * RATE) as usize];
        for (index, (beat, pitch)) in notes.iter().enumerate() {
            let from = ((beat * 0.5 + late_ms / 1_000.0) * RATE) as usize;
            let until = notes.get(index + 1).map_or(beat + 1.0, |next| next.0);
            let length = ((until - beat) * 0.5 * RATE) as usize;
            let hz = 440.0 * ((*pitch as f32 - 69.0) / 12.0).exp2();
            for (i, sample) in sound[from..].iter_mut().take(length).enumerate() {
                let t = i as f32 / RATE;
                let wave = |h: f32| (std::f32::consts::TAU * (h * hz * t).fract()).sin() / h;
                *sample = 0.2 * (-3.0 * t).exp() * (wave(1.0) + wave(2.0) + wave(3.0));
            }
        }
        sound
    }

    fn hear(control: &TabControl, tabber: &mut Tabber, sound: &[f32], delay_ms: f32) -> Vec<f64> {
        let mut clicks = Vec::new();
        for block in sound.chunks(441) {
            let turn = tabber.hear(control, None, block, block);
            clicks.extend(turn.click.map(|click| click.at));
            if turn.has_ended {
                control.find(delay_ms);
            }
        }
        clicks
    }

    /// The pentatonic up and down, after the bar of count-in.
    const RIFF: [(f32, i32); 8] =
        [(4.0, 45), (5.0, 48), (5.5, 50), (6.0, 52), (7.0, 55), (8.0, 57), (9.0, 55), (10.0, 52)];

    #[test]
    fn a_riff_after_the_count_in_is_on_its_beats() {
        for delay_ms in [0.0, 40.0] {
            let control = TabControl::default();
            control.use_rate(RATE);
            let mut tabber = Tabber::default();
            hear(&control, &mut tabber, &[0.0; 4_800], 0.0);
            control.start(METER);
            let clicks = hear(&control, &mut tabber, &play(&RIFF, delay_ms, 6.0), delay_ms);
            assert!((clicks[0] + 4.0).abs() < 1e-9 && control.beat() > 7.9);
            assert_eq!(control.stage(), Stage::Playing);
            control.stop();
            hear(&control, &mut tabber, &[0.0; 4_800], delay_ms);
            assert_eq!((control.stage(), control.message().as_str()), (Stage::Idle, ""));
            let sheet = control.phrase().unwrap().sheet(&STRINGS);
            let starts: Vec<f32> = sheet
                .notes
                .iter()
                .map(|note| note.from as f32 / crate::takes::tab::QUARTER as f32)
                .collect();
            let expected: Vec<f32> = RIFF.iter().map(|(beat, _)| beat - 4.0).collect();
            assert_eq!(starts, expected, "{delay_ms} ms late");
            let pitches = sheet.notes.iter().map(|note| {
                let (string, fret) = note.place.unwrap();
                STRINGS[string] + fret
            });
            assert!(pitches.eq(RIFF.iter().map(|(_, pitch)| *pitch)));
        }
    }

    #[test]
    fn a_song_that_plays_leads_instead_of_the_count_in() {
        let control = TabControl::default();
        control.use_rate(RATE);
        let mut tabber = Tabber::default();
        control.start(Meter { tempo: 90.0, ..METER });
        // It starts on the third beat of a bar of the song.
        let sound = play(&[(1.0, 45), (2.0, 48), (3.0, 50)], 0.0, 3.0);
        for (index, block) in sound.chunks(480).enumerate() {
            let at = 10.0 + index as f64 * 0.02;
            let song = Song { at, bar: 8.0, beat: 1.0, beats: 4, tempo: 120.0 };
            assert_eq!(tabber.hear(&control, Some(song), block, block), Turn::default());
        }
        let turn = tabber.hear(&control, None, &[0.0; 480], &[0.0; 480]);
        assert!(turn.has_ended, "the song stopped");
        control.find(0.0);
        let sheet = control.phrase().unwrap().sheet(&STRINGS);
        let starts: Vec<i32> =
            sheet.notes.iter().map(|x| x.from / crate::takes::tab::QUARTER).collect();
        assert_eq!(starts, [3, 4, 5]);
    }

    #[test]
    fn silence_a_restart_and_giving_up_are_no_trouble() {
        let control = TabControl::default();
        control.use_rate(RATE);
        let mut tabber = Tabber::default();
        control.start(METER);
        control.stop();
        hear(&control, &mut tabber, &[0.0; 4_800], 0.0);
        assert!(control.message().starts_with("No notes") && control.phrase().is_none());
        control.start(METER);
        hear(&control, &mut tabber, &[0.0; 4_800], 0.0);
        control.rest();
        assert_eq!(control.stage(), Stage::Idle);
        hear(&control, &mut tabber, &[0.0; 4_800], 0.0);
        assert!(tabber.recording.is_none() && control.room.wait().is_some());
        control.start(METER);
        assert_eq!(hear(&control, &mut tabber, &[0.0; 441], 0.0), [-4.0]);
    }

    #[test]
    fn it_ends_by_itself_when_there_is_no_more_room() {
        let control = TabControl::default();
        control.use_rate(RATE);
        let mut tabber = Tabber::default();
        control.use_rate(1_000.0);
        control.start(METER);
        let block = [0.0; 1_000];
        let ended = (0..200).position(|_| tabber.hear(&control, None, &block, &block).has_ended);
        // The count-in takes two seconds, of which the last quarter is heard.
        assert_eq!(ended, Some(181));
    }
}
