//! Where the picks fall between the beats of the song.

use std::sync::atomic::{AtomicBool, Ordering};

use nice_plug::prelude::AtomicF32;

use super::handover::Shared;
use super::onsets::Picking;

/// How many picks are looked at.
pub const PICKS: usize = 32;
/// Fewer say nothing about how someone plays.
pub const FEWEST: usize = 8;
/// Picks that wait for the window to be done with the list.
const WAITING: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pick {
    /// Its place in the song, in beats.
    pub beat: f64,
    /// How long a beat was then, in milliseconds.
    pub beat_ms: f32,
}

impl Pick {
    /// How many milliseconds it is late, or early below zero, to the nearest of so many steps in a
    /// beat, when everything arrives with a delay.
    pub fn late_by(&self, steps: u32, delay_ms: f32) -> f32 {
        let steps = f64::from(steps);
        let place = (self.beat - f64::from(delay_ms / self.beat_ms)) * steps;
        ((place - place.round()) / steps) as f32 * self.beat_ms
    }
}

/// The latest picks, the oldest first.
#[derive(Clone, Copy, Debug)]
pub struct Picks {
    list: [Pick; PICKS],
    count: usize,
}

impl Default for Picks {
    fn default() -> Self {
        Self { list: [Pick::default(); PICKS], count: 0 }
    }
}

impl Picks {
    pub fn add(&mut self, pick: Pick) {
        if self.count == PICKS {
            self.list.rotate_left(1);
            self.count -= 1;
        }
        self.list[self.count] = pick;
        self.count += 1;
    }

    pub fn all(&self) -> &[Pick] {
        &self.list[..self.count]
    }

    /// The delay with which most of them would be on the beat. Around a circle, as the last step
    /// before a beat is next to the beat.
    pub fn delay_ms(&self, steps: u32) -> Option<f32> {
        if self.count < FEWEST {
            return None;
        }
        let steps_f = f64::from(steps);
        let (mut x, mut y) = (0.0, 0.0);
        for pick in self.all() {
            let angle = std::f64::consts::TAU * (pick.beat * steps_f).fract();
            (x, y) = (x + angle.cos(), y + angle.sin());
        }
        let share = (y.atan2(x) / std::f64::consts::TAU / steps_f) as f32;
        let middle = share * self.all()[self.count - 1].beat_ms;
        // The mean leans to picks that went wrong, the median doesn't.
        let mut rest: Vec<f32> =
            self.all().iter().map(|pick| pick.late_by(steps, middle)).collect();
        Some(middle + median(&mut rest))
    }

    /// How they were played, once there are enough.
    pub fn verdict(&self, steps: u32, delay_ms: f32) -> Option<Verdict> {
        if self.count < FEWEST {
            return None;
        }
        let mut late: Vec<f32> =
            self.all().iter().map(|pick| pick.late_by(steps, delay_ms)).collect();
        let half = late.len() / 2;
        let turned = median(&mut late[half..].to_vec()) - median(&mut late[..half].to_vec());
        let middle = median(&mut late);
        let mut apart: Vec<f32> = late.iter().map(|late| (late - middle).abs()).collect();
        Some(Verdict { late_ms: middle, spread_ms: median(&mut apart), turned_ms: turned })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Verdict {
    /// How late the picks are, or early below zero.
    pub late_ms: f32,
    /// Half of the picks are closer than this to that.
    pub spread_ms: f32,
    /// How much later the newer half is than the older one.
    pub turned_ms: f32,
}

fn median(values: &mut [f32]) -> f32 {
    values.sort_unstable_by(f32::total_cmp);
    values[values.len() / 2]
}

/// What the audio thread and the window share.
#[derive(Default)]
pub struct TimingControl {
    wanted: AtomicBool,
    /// Whether the song plays.
    playing: AtomicBool,
    picks: Shared<Picks>,
    /// How loud the click is, or zero for none.
    pub click: AtomicF32,
    /// How late the interface brings the guitar, as far as that was measured.
    pub delay_ms: AtomicF32,
}

impl TimingControl {
    /// Whether someone looks at it. It costs nothing otherwise.
    pub fn is_wanted(&self) -> bool {
        self.wanted.load(Ordering::Relaxed)
    }

    pub fn want(&self, wanted: bool) {
        self.wanted.store(wanted, Ordering::Relaxed);
    }

    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::Relaxed)
    }

    pub fn picks(&self) -> Picks {
        *self.picks.wait()
    }

    #[cfg(test)]
    pub fn show(&self, picks: Picks) {
        *self.picks.wait() = picks;
    }
}

/// The audio thread's side.
pub struct Timer {
    rate: f32,
    picking: Picking,
    was_playing: bool,
    /// Whether the list still has the picks of the last time.
    is_stale: bool,
    waiting: [Pick; WAITING],
    count: usize,
}

impl Timer {
    pub fn new(rate: f32) -> Self {
        Self {
            rate,
            picking: Picking::new(rate),
            was_playing: false,
            is_stale: false,
            waiting: [Pick::default(); WAITING],
            count: 0,
        }
    }

    /// Takes in the guitar with its place in the song in beats, while the song plays. What was
    /// played stays in sight after a stop, until the song starts again.
    pub fn hear(
        &mut self,
        control: &TimingControl,
        song: Option<f64>,
        tempo: f32,
        left: &[f32],
        right: &[f32],
    ) {
        control.playing.store(song.is_some(), Ordering::Relaxed);
        if song.is_some() && !self.was_playing {
            (self.is_stale, self.count) = (true, 0);
            self.picking.reset();
        }
        self.was_playing = song.is_some();
        let beats_per_sample = f64::from(tempo / (60.0 * self.rate));
        for (index, (left, right)) in left.iter().zip(right).enumerate() {
            let is_picked = self.picking.hear(left.abs().max(right.abs()));
            if let Some(song) = song.filter(|_| is_picked && self.count < WAITING) {
                let beat = song + index as f64 * beats_per_sample;
                self.waiting[self.count] = Pick { beat, beat_ms: 60_000.0 / tempo };
                self.count += 1;
            }
        }
        if !self.is_stale && self.count == 0 {
            return;
        }
        if let Some(mut picks) = control.picks.peek() {
            if std::mem::take(&mut self.is_stale) {
                *picks = Picks::default();
            }
            self.waiting[..self.count].iter().for_each(|pick| picks.add(*pick));
            self.count = 0;
        }
    }
}

/// How long the click takes to fade, and how high it is on the first beat of a bar and on others.
const FADE_SECONDS: f32 = 0.012;
const CLICK_HZ: [f32; 2] = [1_600.0, 1_000.0];
/// A beat this long ago, in seconds, was missed by a jump of the song, and is left out.
const MISSED_SECONDS: f64 = 0.005;

/// Where the song is, in quarter notes.
#[derive(Clone, Copy, Debug)]
pub struct Song {
    pub at: f64,
    pub bar: f64,
    /// How many quarter notes a beat has, and how many beats a bar.
    pub beat: f64,
    pub beats: i64,
    pub tempo: f32,
}

/// Plays a click on the beats of the song.
pub struct Clicker {
    rate: f32,
    /// How loud what is left of the last click is.
    level: f32,
    phase: f32,
    step: f32,
    /// The beat that clicked last, and where the song was then, in quarter notes.
    last: Option<f64>,
    at: f64,
}

impl Clicker {
    pub fn new(rate: f32) -> Self {
        Self { rate, level: 0.0, phase: 0.0, step: 0.0, last: None, at: 0.0 }
    }

    /// Adds the click to the sound, `latency` samples late, as the host plays everything from the
    /// plugin that much early. Without a song the last click fades.
    pub fn play(
        &mut self,
        song: Option<Song>,
        gain: f32,
        latency: usize,
        left: &mut [f32],
        right: &mut [f32],
    ) {
        if song.is_none() {
            self.last = None;
            if self.level <= 0.0 {
                return;
            }
        }
        let fade = (-1.0 / (FADE_SECONDS * self.rate)).exp();
        for (index, (left, right)) in left.iter_mut().zip(right).enumerate() {
            if let Some(song) = song {
                self.look(&song, index as f64 - latency as f64, gain);
            }
            if self.level > 0.0 {
                let click = self.level * (std::f32::consts::TAU * self.phase).sin();
                self.phase = (self.phase + self.step).fract();
                self.level *= fade;
                if self.level < 1e-5 {
                    self.level = 0.0;
                }
                *left += click;
                *right += click;
            }
        }
    }

    /// Starts a click if a beat falls on this sample.
    fn look(&mut self, song: &Song, sample: f64, gain: f32) {
        let per_second = f64::from(song.tempo) / 60.0;
        let at = song.at + sample * per_second / f64::from(self.rate);
        // Hosts round, so going back a little is no jump.
        if at < self.at - MISSED_SECONDS * per_second {
            self.last = None;
        }
        self.at = at;
        let count = ((at - song.bar) / song.beat + 1e-6).floor();
        let beat = song.bar + count * song.beat;
        let is_new = self.last.is_none_or(|last| (beat - last).abs() > 0.5 * song.beat);
        if is_new && at - beat < MISSED_SECONDS * per_second {
            let is_first = (count as i64).rem_euclid(song.beats.max(1)) == 0;
            self.last = Some(beat);
            (self.level, self.phase) = (gain, 0.0);
            self.step = CLICK_HZ[usize::from(!is_first)] / self.rate;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::*;

    const RATE: f32 = 48_000.0;
    const TEMPO: f32 = 120.0;

    /// Picks eighths at 120 bpm, each so many milliseconds late.
    fn play(late: &[f32]) -> Vec<f32> {
        let mut sound = vec![0.0; (late.len() + 2) * RATE as usize / 4];
        for (index, late) in late.iter().enumerate() {
            let from = ((index + 1) as f32 * 0.25 + late / 1_000.0) * RATE;
            for (i, sample) in sound[from as usize..].iter_mut().take(11_000).enumerate() {
                let t = i as f32 / RATE;
                *sample += 0.4 * (-12.0 * t).exp() * (TAU * 196.0 * t).cos();
            }
        }
        sound
    }

    fn hear(control: &TimingControl, timer: &mut Timer, sound: &[f32]) {
        for (index, block) in sound.chunks(441).enumerate() {
            let song = 8.0 + (index * 441) as f64 / f64::from(RATE) * 2.0;
            timer.hear(control, Some(song), TEMPO, block, block);
        }
    }

    #[test]
    fn picks_are_as_late_as_they_were_played() {
        let control = TimingControl::default();
        let mut timer = Timer::new(RATE);
        let late = [0.0, 12.0, -15.0, 30.0, -30.0, 5.0, 0.0, 20.0];
        hear(&control, &mut timer, &play(&late));
        let picks = control.picks();
        assert_eq!(picks.all().len(), late.len());
        for (pick, late) in picks.all().iter().zip(late) {
            assert!((pick.late_by(2, 0.0) - late).abs() < 2.0, "{pick:?} instead of {late}");
        }
        // They stay after a stop, and go once the song starts again.
        timer.hear(&control, None, TEMPO, &[0.0; 64], &[0.0; 64]);
        assert!(!control.is_playing() && control.picks().all().len() == late.len());
        timer.hear(&control, Some(0.0), TEMPO, &[0.0; 64], &[0.0; 64]);
        assert!(control.is_playing() && control.picks().all().is_empty());
    }

    /// Where the clicks start when the song plays from one place to another in blocks of a size, and
    /// how high they are.
    fn clicks(
        from: f64,
        to: f64,
        block: usize,
        latency: usize,
        meter: (f64, i64),
    ) -> Vec<(f64, f32)> {
        let mut clicker = Clicker::new(RATE);
        let mut sound = Vec::new();
        let mut steps = Vec::new();
        let per_sample = 2.0 / f64::from(RATE);
        let bar = meter.0 * meter.1 as f64;
        while from + sound.len() as f64 * per_sample < to {
            let at = from + sound.len() as f64 * per_sample;
            let song = Song {
                at,
                bar: (at / bar).floor() * bar,
                beat: meter.0,
                beats: meter.1,
                tempo: TEMPO,
            };
            let (mut left, mut right) = (vec![0.0; block], vec![0.0; block]);
            clicker.play(Some(song), 0.5, latency, &mut left, &mut right);
            assert_eq!(left, right);
            sound.extend(left);
            steps.resize(sound.len(), clicker.step);
        }
        let mut found = Vec::new();
        let mut quiet = 1_000;
        for (index, sample) in sound.iter().enumerate() {
            if sample.abs() > 1e-4 {
                if quiet > 400 {
                    let hz = steps[(index + block).min(steps.len() - 1)] * RATE;
                    found.push((from + index as f64 * per_sample, hz));
                }
                quiet = 0;
            } else {
                quiet += 1;
            }
        }
        found
    }

    #[test]
    fn it_clicks_once_on_every_beat_whatever_the_blocks() {
        for block in [1, 64, 441, 512, 4_096] {
            let found = clicks(0.0, 9.8, block, 0, (1.0, 4));
            assert_eq!(found.len(), 10, "blocks of {block}: {found:?}");
            for (index, (at, hz)) in found.iter().enumerate() {
                assert!((at - index as f64).abs() < 0.001, "{at} instead of {index}");
                let high = if index % 4 == 0 { 1_600.0 } else { 1_000.0 };
                assert!((hz - high).abs() < 1.0, "{index}: {hz} Hz in blocks of {block}");
            }
        }
        // Seven eighths, and a start between two beats.
        let found = clicks(0.0, 6.9, 480, 0, (0.5, 7));
        assert_eq!(found.iter().filter(|(_, hz)| *hz > 1_500.0).count(), 2, "{found:?}");
        assert_eq!(found.len(), 14);
        let found = clicks(2.5, 4.4, 480, 0, (1.0, 4));
        assert_eq!(found.len(), 2, "{found:?}");
        // The host plays the plugin's sound early by its delay.
        let found = clicks(0.5, 2.9, 480, 2_400, (1.0, 4));
        assert!((found[0].0 - 1.1).abs() < 0.001, "{found:?}");
    }

    #[test]
    fn a_click_follows_the_song_back_and_fades_once_it_stops() {
        let mut clicker = Clicker::new(RATE);
        let song = |at: f64| Some(Song { at, bar: 0.0, beat: 1.0, beats: 4, tempo: TEMPO });
        let mut play = |song: Option<Song>, gain: f32| {
            let (mut left, mut right) = (vec![0.0; 480], vec![0.0; 480]);
            clicker.play(song, gain, 0, &mut left, &mut right);
            left.iter().fold(0.0f32, |most, sample| most.max(sample.abs()))
        };
        assert!(play(song(0.0), 0.5) > 0.3);
        assert!(play(None, 0.5) > 0.05, "it fades instead of stopping short");
        for _ in 0..40 {
            play(None, 0.5);
        }
        assert_eq!(play(None, 0.5), 0.0);
        // A loop of one beat, and a jump between two beats.
        assert!(play(song(0.0), 0.5) > 0.3);
        for block in 1..50 {
            play(song(f64::from(block) * 0.02), 0.5);
        }
        assert!(play(song(0.0), 0.5) > 0.3);
        for block in 1..45 {
            play(song(f64::from(block) * 0.02), 0.5);
        }
        assert!(play(song(2.5), 0.5) < 1e-3);
    }

    #[test]
    fn picks_wait_while_the_window_reads_the_list() {
        let control = TimingControl::default();
        let mut timer = Timer::new(RATE);
        let sound = play(&[0.0; 3]);
        let held = control.picks.wait();
        hear(&control, &mut timer, &sound);
        drop(held);
        timer.hear(&control, Some(20.0), TEMPO, &[0.0; 64], &[0.0; 64]);
        assert_eq!(control.picks().all().len(), 3);
    }

    fn picks(late: impl Iterator<Item = f32>) -> Picks {
        let mut picks = Picks::default();
        for (index, late) in late.enumerate() {
            let beat = index as f64 / 2.0 + f64::from(late) / 500.0;
            picks.add(Pick { beat, beat_ms: 500.0 });
        }
        picks
    }

    #[test]
    fn the_delay_is_found_even_across_the_middle_between_two_steps() {
        for delay in [-20.0, 0.0, 14.0, 60.0, 110.0] {
            // One pick in eight goes wrong.
            let wobble = |i: usize| if i % 8 == 3 { 60.0 } else { (i % 3) as f32 - 1.0 };
            let picks = picks((0..32).map(|i| delay + wobble(i)));
            let found = picks.delay_ms(2).unwrap();
            assert!((found - delay).abs() < 1.5, "{found} instead of {delay}");
            let verdict = picks.verdict(2, found).unwrap();
            assert!(verdict.late_ms.abs() < 1.5 && verdict.spread_ms < 1.5, "{verdict:?}");
        }
        assert_eq!(picks((0..5).map(|_| 0.0)).delay_ms(2), None, "too few");
    }

    #[test]
    fn rushing_and_dragging_show_whatever_the_delay() {
        // The list keeps the last 32 of these.
        let rushed = picks((0..40).map(|i| 20.0 - i as f32)).verdict(2, 0.0).unwrap();
        assert!((rushed.turned_ms + 16.0).abs() < 1.5, "{rushed:?}");
        let dragged = picks((0..32).map(|i| i as f32)).verdict(2, 9.0).unwrap();
        assert!((dragged.turned_ms - 16.0).abs() < 1.5, "{dragged:?}");
    }
}
