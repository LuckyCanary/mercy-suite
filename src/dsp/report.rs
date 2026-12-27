//! Listens to the guitar while the host records, and tells afterwards what went wrong and when. While
//! the window is open it also tells at once when the strings are out of tune.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use nice_plug::prelude::AtomicF32;

use super::double::{Loose, Place, Takes};
use super::gain_to_db;
use super::handover::Shared;
use super::onsets::Picking;
use super::tuning::{Drift, Tuning};

/// Shorter recordings are false starts.
const SHORTEST_SECONDS: f32 = 4.0;
/// An input at full scale for so many samples in a row was cut off.
const FULL: f32 = 0.999;
const FULL_SAMPLES: usize = 3;
/// Clips closer together than this, in seconds, are one.
const APART_SECONDS: f64 = 1.0;
const CLIPS: usize = 3;
/// Where hard playing should peak once the gains before the effects are added: hot enough for drives
/// and amps, with room for harder playing.
pub const TARGET_DB: f32 = -12.0;
/// Further from it than this, the effects don't sound as they should.
pub const FAR_DB: f32 = 9.0;
/// Hard playing should peak above this as it comes from the interface.
const QUIET_DB: f32 = -40.0;
/// Below this nothing was played at all, which needs no report.
const NOTHING_DB: f32 = -70.0;
/// Noise shows where the level holds still for this many stretches in a row, as no string does.
const STRETCH_SECONDS: f32 = 0.1;
const STILL: usize = 8;
const STILL_DB: f32 = 1.0;
/// Noise this far below the peaks isn't worth a word.
const CLEAN_DB: f32 = 48.0;
/// Picks that are kept of one take, which is half an hour of fast playing.
const MOST_PICKS: usize = 16_384;
/// How long the window shows it.
const NEWS_LASTS: Duration = Duration::from_secs(90);

/// What was found in a take. Times are in seconds of the song.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Findings {
    clips: usize,
    clipped_at: [f64; CLIPS],
    /// How far the peaks were from where the effects need them, if that is far.
    level_db: Option<f32>,
    /// The highest peak, if it is too low.
    quiet_db: Option<f32>,
    /// How far the noise is below the peaks, if that isn't far.
    noise_db: Option<f32>,
    /// How far the notes were off in the end.
    off: Drift,
    /// Where it isn't tight with the same part on another track.
    loose: Option<Loose>,
}

fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u32;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// The first of so many places.
fn places(at: &[f64], count: usize) -> String {
    let times = at.iter().take(count).map(|at| clock(*at)).collect::<Vec<_>>().join(", ");
    format!("{times}{}", if count > at.len() { " and later" } else { "" })
}

impl Findings {
    /// Nothing when all is well. What can't be repaired later comes first.
    pub fn text(&self) -> Option<String> {
        let mut parts = Vec::new();
        if self.clips > 0 {
            let times = places(&self.clipped_at, self.clips);
            parts.push(format!("clipped at {times}, so turn your interface down"));
        }
        if let Some((cents, since)) = self.off {
            let way = if cents < 0.0 { "flat" } else { "sharp" };
            parts.push(format!("{:.0} cents {way} since {}", cents.abs(), clock(since)));
        }
        if let Some(Loose { count, of, at }) = self.loose {
            let times = places(&at, count);
            parts
                .push(format!("{count} of {of} picks not tight with your other track, at {times}"));
        }
        if let Some(db) = self.quiet_db {
            parts.push(format!("peaks at only {db:.0} dB, so turn your interface up"));
        }
        if let Some(db) = self.level_db {
            let way = if db < 0.0 { "quiet" } else { "loud" };
            let db = db.abs();
            parts.push(format!(
                "{db:.0} dB too {way} for the effects, see Set gain on the Play page"
            ));
        }
        if let Some(db) = self.noise_db {
            parts.push(format!("noise only {db:.0} dB below your playing"));
        }
        (!parts.is_empty()).then(|| format!("Last take: {}.", parts.join("; ")))
    }
}

/// A take as the audio thread leaves it.
struct Ended {
    findings: Option<Findings>,
    /// Where the picks were, in seconds of the song.
    picks: Vec<f64>,
}

/// What the audio thread and the window share.
pub struct ReportControl {
    ended: Shared<Ended>,
    place: Place,
    found: Shared<Option<Findings>>,
    /// The words for it, and since when the window shows them.
    news: Shared<Option<(Instant, String)>>,
    /// What A4 is tuned to, in hertz.
    pub reference: AtomicF32,
    /// How far the strings are off right now, in cents, or zero while they aren't.
    pub drift: AtomicF32,
}

impl Default for ReportControl {
    fn default() -> Self {
        // Tests run side by side in one process, and must not hear each other.
        Self::among(if cfg!(test) { Arc::default() } else { Takes::shared() })
    }
}

impl ReportControl {
    fn among(takes: Arc<Takes>) -> Self {
        Self {
            ended: Shared::new(Ended { findings: None, picks: Vec::with_capacity(MOST_PICKS) }),
            place: Place::new(takes),
            found: Shared::default(),
            news: Shared::default(),
            reference: AtomicF32::new(440.0),
            drift: AtomicF32::new(0.0),
        }
    }

    /// Compares the take that just ended with the other tracks, from any thread but the audio
    /// thread.
    pub fn settle(&self) {
        let (findings, picks) = {
            let mut ended = self.ended.wait();
            (ended.findings.take(), ended.picks.clone())
        };
        if let Some(mut findings) = findings {
            findings.loose = self.place.add(&picks);
            *self.found.wait() = Some(findings);
        }
    }

    /// What to say about the last take, for a while after the window first shows it.
    pub fn news(&self) -> Option<String> {
        let found = self.found.wait().take();
        let mut news = self.news.wait();
        if let Some(found) = found {
            *news = found.text().map(|text| (Instant::now(), text));
        }
        let news = news.as_ref().filter(|(since, _)| since.elapsed() < NEWS_LASTS);
        news.map(|(_, text)| text.clone())
    }

    pub fn dismiss(&self) {
        *self.news.wait() = None;
    }
}

/// The audio thread's side.
pub struct Reporter {
    /// What is added before the effects, in dB.
    pub gain_db: f32,
    rate: f32,
    is_recording: bool,
    is_watched: bool,
    tuning: Tuning,
    seconds: f32,
    findings: Findings,
    last_clip: f64,
    full: usize,
    /// The stretch that isn't over yet: its power and length.
    power: f32,
    count: usize,
    /// The levels of the last stretches, and the quietest that held still.
    levels: [f32; STILL],
    stretches: usize,
    noise_db: Option<f32>,
    picking: Picking,
    picks: Vec<f64>,
}

impl Reporter {
    pub fn new(rate: f32) -> Self {
        Self {
            gain_db: 0.0,
            rate,
            is_recording: false,
            is_watched: false,
            tuning: Tuning::new(rate),
            seconds: 0.0,
            findings: Findings::default(),
            last_clip: f64::NEG_INFINITY,
            full: 0,
            power: 0.0,
            count: 0,
            levels: [0.0; STILL],
            stretches: 0,
            noise_db: None,
            picking: Picking::new(rate),
            picks: Vec::with_capacity(MOST_PICKS),
        }
    }

    /// Forgets the take before, without setting any memory aside.
    fn start(&mut self) {
        self.is_recording = true;
        (self.seconds, self.findings) = (0.0, Findings::default());
        (self.last_clip, self.full) = (f64::NEG_INFINITY, 0);
        (self.power, self.count, self.stretches, self.noise_db) = (0.0, 0, 0, None);
        self.tuning.reset();
        self.picking.reset();
        self.picks.clear();
    }

    /// Takes in the guitar as it comes in, before any gain, with its place in the song in seconds
    /// while the host records. While watched, the tuning is followed without a recording, too.
    /// Returns whether a take ended, which then has to be settled on another thread.
    #[must_use]
    pub fn hear(
        &mut self,
        control: &ReportControl,
        recording: Option<f64>,
        is_watched: bool,
        left: &[f32],
        right: &[f32],
    ) -> bool {
        let has_ended = recording.is_none() && self.is_recording && self.finish(control);
        self.is_recording &= recording.is_some();
        // Who comes back from the tuner has tuned.
        if is_watched && !self.is_watched && !self.is_recording {
            self.tuning.reset();
        }
        self.is_watched = is_watched;
        if let Some(song) = recording {
            if !self.is_recording {
                self.start();
            }
            self.check(song, left, right);
        }
        if recording.is_some() || is_watched {
            let reference = control.reference.load(Ordering::Relaxed);
            let song = recording.unwrap_or(0.0);
            for (index, (left, right)) in left.iter().zip(right).enumerate() {
                let at = song + index as f64 / f64::from(self.rate);
                self.tuning.hear(*left, *right, at, reference);
            }
        }
        let drift = self.tuning.drift().filter(|_| is_watched);
        control.drift.store(drift.map_or(0.0, |(cents, _)| cents), Ordering::Relaxed);
        has_ended
    }

    /// Looks for what else can go wrong in a recording.
    fn check(&mut self, song: f64, left: &[f32], right: &[f32]) {
        for (index, (left, right)) in left.iter().zip(right).enumerate() {
            let at = song + index as f64 / f64::from(self.rate);
            let size = left.abs().max(right.abs());
            self.full = if size >= FULL { self.full + 1 } else { 0 };
            if self.full == FULL_SAMPLES {
                self.clip(at);
            }
            if self.picking.hear(size) && self.picks.len() < MOST_PICKS {
                self.picks.push(at);
            }
            let mono = 0.5 * (left + right);
            self.power += mono * mono;
            self.count += 1;
            if self.count as f32 >= STRETCH_SECONDS * self.rate {
                self.end_stretch();
            }
        }
        self.seconds += left.len() as f32 / self.rate;
    }

    fn clip(&mut self, at: f64) {
        // A song that jumped back is another place, too.
        if (at - self.last_clip).abs() > APART_SECONDS {
            if let Some(place) = self.findings.clipped_at.get_mut(self.findings.clips) {
                *place = at;
            }
            self.findings.clips += 1;
        }
        self.last_clip = at;
    }

    fn end_stretch(&mut self) {
        let level = gain_to_db((self.power / self.count as f32).sqrt());
        (self.power, self.count) = (0.0, 0);
        self.levels[self.stretches % STILL] = level;
        self.stretches += 1;
        if self.stretches < STILL {
            return;
        }
        let most = self.levels.iter().copied().fold(f32::MIN, f32::max);
        let least = self.levels.iter().copied().fold(f32::MAX, f32::min);
        if most - least < STILL_DB && most > -100.0 {
            self.noise_db = Some(self.noise_db.map_or(most, |noise| noise.min(most)));
        }
    }

    /// Returns whether there is something to settle.
    fn finish(&mut self, control: &ReportControl) -> bool {
        let peak_db = self.tuning.peak_db();
        if self.seconds < SHORTEST_SECONDS || peak_db < NOTHING_DB {
            return false;
        }
        let mut findings = self.findings;
        findings.off = self.tuning.drift();
        findings.quiet_db = (peak_db < QUIET_DB).then_some(peak_db);
        let level_db = peak_db + self.gain_db - TARGET_DB;
        findings.level_db =
            Some(level_db).filter(|db| db.abs() > FAR_DB && findings.quiet_db.is_none());
        findings.noise_db =
            self.noise_db.map(|noise| peak_db - noise).filter(|below| *below < CLEAN_DB);
        let Some(mut ended) = control.ended.peek() else { return false };
        ended.findings = Some(findings);
        std::mem::swap(&mut ended.picks, &mut self.picks);
        true
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::*;

    const RATE: f32 = 48_000.0;

    /// Plucks one note after the other, half a second each: a MIDI note with cents, over noise.
    fn play(notes: &[f32], gain: f32, noise: f32) -> Vec<f32> {
        let mut seed = 1u32;
        let mut hiss = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 23) as f32 - 1.0
        };
        let mut sound = Vec::new();
        for note in notes {
            let hz = 440.0 * ((note - 69.0) / 12.0).exp2();
            sound.extend((0..RATE as usize / 2).map(|i| {
                let t = i as f32 / RATE;
                let wave: f32 = (1..5)
                    .map(|h| (TAU * (h as f32 * hz * t).fract()).sin() / (h * h) as f32)
                    .sum();
                0.7 * gain * (-3.0 * t).exp() * (t / 0.003).min(1.0) * wave + noise * hiss()
            }));
        }
        // A pause, in which only the noise is left.
        sound.extend((0..2 * RATE as usize).map(|_| noise * hiss()));
        sound
    }

    fn report(sound: &[f32], from: f64) -> Option<String> {
        let control = ReportControl::default();
        report_on(&control, sound, from);
        control.news()
    }

    fn report_on(control: &ReportControl, sound: &[f32], from: f64) {
        let mut reporter = Reporter::new(RATE);
        for (index, block) in sound.chunks(480).enumerate() {
            let _ = reporter.hear(control, Some(from + index as f64 * 0.01), false, block, block);
        }
        if reporter.hear(control, None, false, &[0.0; 64], &[0.0; 64]) {
            control.settle();
        }
    }

    const RIFF: [f32; 12] =
        [40.0, 43.0, 45.0, 47.0, 50.0, 52.0, 50.0, 47.0, 45.0, 43.0, 40.0, 52.0];

    #[test]
    fn a_good_take_needs_no_words() {
        assert_eq!(report(&play(&RIFF, 0.4, 0.000_2), 0.0), None);
        // Neither do false starts, silence and playing without recording.
        assert_eq!(report(&play(&RIFF[..2], 0.001, 0.0), 0.0), None);
        assert_eq!(report(&vec![0.0; 480_000], 0.0), None);
        let control = ReportControl::default();
        let loud = [1.0; 480];
        let mut reporter = Reporter::new(RATE);
        for _ in 0..1_000 {
            assert!(!reporter.hear(&control, None, false, &loud, &loud));
        }
        assert_eq!(control.news(), None);
    }

    #[test]
    fn clips_are_told_with_their_time_in_the_song() {
        let mut sound = play(&RIFF, 0.4, 0.000_2);
        for at in [2.0, 2.3, 5.0] {
            let at = (at * RATE) as usize;
            sound[at..at + 10].fill(1.0);
        }
        // One full sample alone isn't cut off.
        sound[(3.5 * RATE) as usize] = 1.0;
        let text = report(&sound, 70.0).unwrap();
        assert!(text.contains("clipped at 1:12, 1:15,"), "{text}");
    }

    #[test]
    fn quiet_and_noisy_takes_are_told() {
        let text = report(&play(&RIFF, 0.004, 0.000_001), 0.0).unwrap();
        assert!(text.contains("peaks at only -51 dB") && text.contains("interface up"), "{text}");
        assert!(!text.contains("noise"), "{text}");
        let text = report(&play(&RIFF, 0.4, 0.01), 0.0).unwrap();
        assert!(text.contains("noise only"), "{text}");
    }

    #[test]
    fn a_level_far_from_what_the_effects_need_is_told() {
        let sound = play(&RIFF, 0.08, 0.000_02);
        let with = |gain_db: f32| {
            let control = ReportControl::default();
            let mut reporter = Reporter { gain_db, ..Reporter::new(RATE) };
            for (index, block) in sound.chunks(480).enumerate() {
                let _ = reporter.hear(&control, Some(index as f64 * 0.01), false, block, block);
            }
            if reporter.hear(&control, None, false, &[0.0; 64], &[0.0; 64]) {
                control.settle();
            }
            control.news()
        };
        assert!(with(-6.0).unwrap().contains("dB too quiet for the effects"));
        assert_eq!(with(12.0), None);
        assert!(with(30.0).unwrap().contains("dB too loud for the effects"));
    }

    #[test]
    fn a_string_that_slips_is_told_but_bends_and_other_tunings_are_not() {
        let good = RIFF.repeat(2);
        let flat = |cents: f32| RIFF.map(|note| note + cents / 100.0).repeat(2);
        let sound = play(&[good.clone(), flat(-22.0)].concat(), 0.4, 0.000_2);
        let text = report(&sound, 0.0).unwrap();
        assert!(text.contains("22 cents flat since 0:1"), "{text}");
        // Every fourth note is bent, by a quarter tone.
        let mut bent = good.clone();
        bent.iter_mut().step_by(4).for_each(|note| *note += 0.5);
        assert_eq!(report(&play(&bent, 0.4, 0.000_2), 0.0), None);
        // Hum of the mains is between two notes, and heard whenever the guitar rests.
        let mut humming = Vec::new();
        for note in RIFF {
            humming.extend(play(&[note], 0.4, 0.000_1));
        }
        for (i, sample) in humming.iter_mut().enumerate() {
            *sample += 0.001 * (TAU * (60.0 * i as f32 / RATE).fract()).sin();
        }
        assert_eq!(report(&humming, 0.0), None);
        // A guitar tuned to 432 Hz, and a tuner that knows.
        let sound = play(&flat(-31.8), 0.4, 0.000_2);
        assert!(report(&sound, 0.0).is_some());
        let control = ReportControl::default();
        control.reference.store(432.0, Ordering::Relaxed);
        report_on(&control, &sound, 0.0);
        assert_eq!(control.news(), None);
    }

    #[test]
    fn a_loose_double_is_told_on_the_second_track() {
        let takes = Arc::new(Takes::default());
        let [left, right] = [(); 2].map(|()| ReportControl::among(takes.clone()));
        let tight = play(&RIFF, 0.4, 0.000_2);
        report_on(&left, &tight, 60.0);
        report_on(&right, &tight, 60.0);
        assert_eq!((left.news(), right.news()), (None, None));
        // The pick after 2 and the one after 4 seconds come late.
        let mut loose = tight;
        for at in [2.0, 4.0] {
            let at = (at * RATE) as usize;
            loose[at - 2_400..at + 21_000].rotate_right(2_160);
        }
        report_on(&right, &loose, 60.0);
        let text = right.news().unwrap();
        assert!(text.contains("2 of 12 picks not tight") && text.contains("1:02, 1:04"), "{text}");
        assert_eq!(left.news(), None);
    }

    #[test]
    fn the_news_goes_away_when_dismissed_and_with_a_better_take() {
        let control = ReportControl::default();
        report_on(&control, &play(&RIFF, 0.004, 0.0), 0.0);
        assert!(control.news().is_some());
        report_on(&control, &play(&RIFF, 0.4, 0.0), 0.0);
        assert_eq!(control.news(), None);
        report_on(&control, &play(&RIFF, 0.004, 0.0), 0.0);
        assert!(control.news().is_some());
        control.dismiss();
        assert_eq!(control.news(), None);
    }

    #[test]
    fn a_drift_shows_at_once_while_watched_until_it_is_tuned() {
        let control = ReportControl::default();
        let mut reporter = Reporter::new(RATE);
        let mut hear = |sound: &[f32], recording: Option<f64>, is_watched: bool| {
            for block in sound.chunks(480) {
                let _ = reporter.hear(&control, recording, is_watched, block, block);
            }
            control.drift.load(Ordering::Relaxed)
        };
        let good = play(&RIFF, 0.4, 0.000_2);
        let flat = play(&RIFF.map(|note| note - 0.22), 0.4, 0.000_2);
        let is_told = |cents: f32| (cents + 22.0).abs() < 3.0;
        assert_eq!(hear(&good, None, true), 0.0);
        assert!(is_told(hear(&flat, None, true)));
        assert_eq!(hear(&good, None, true), 0.0, "tuned up");
        assert!(is_told(hear(&flat, Some(3.0), true)), "while recording, too");
        assert_eq!(hear(&flat[..480], None, false), 0.0, "the tuner is open");
        assert_eq!(hear(&good[..4_800], None, true), 0.0, "and starts anew after it");
        // Vibrato as wide as a quarter tone.
        let sway = |i: usize| 0.25 * (TAU * 5.5 * i as f32 / RATE).sin();
        let mut phase = 0.0;
        let mut singing = play(&[0.0; 20], 0.0, 0.000_2);
        for (i, sample) in singing.iter_mut().enumerate().take(10 * RATE as usize) {
            phase = (phase + 220.0 * ((sway(i) + 0.25) / 12.0).exp2() / RATE).fract();
            let t = i as f32 / RATE % 0.5;
            *sample += 0.3 * (-3.0 * t).exp() * (t / 0.003).min(1.0) * (TAU * phase).sin();
        }
        assert_eq!(hear(&singing, None, true), 0.0, "vibrato");
    }

    /// Prints what it says about the takes in `MERCY_AUDIO`.
    #[test]
    #[ignore = "prints numbers"]
    fn report_report() {
        let paths = std::env::var("MERCY_AUDIO").expect("MERCY_AUDIO lists WAV files");
        let (takes, mut controls) = (Arc::new(Takes::default()), Vec::new());
        for path in paths.split(';') {
            let file = crate::wav::read(&std::fs::read(path).unwrap()).unwrap();
            // As if each was recorded on a track of its own, from the start of the song.
            controls.push(ReportControl::among(takes.clone()));
            let control = controls.last().unwrap();
            let mut reporter = Reporter::new(file.sample_rate);
            let mut shown = 0;
            let started = Instant::now();
            for (index, block) in file.frames.chunks(480).enumerate() {
                let (left, right): (Vec<f32>, Vec<f32>) =
                    block.iter().map(|x| (x[0], x[1])).unzip();
                let at = index as f64 * 480.0 / f64::from(file.sample_rate);
                let _ = reporter.hear(control, Some(at), true, &left, &right);
                shown += usize::from(control.drift.load(Ordering::Relaxed) != 0.0);
            }
            let load =
                started.elapsed().as_secs_f32() * file.sample_rate / file.frames.len() as f32;
            if reporter.hear(control, None, false, &[0.0], &[0.0]) {
                control.settle();
            }
            let said = control.news();
            let shown = 480.0 * shown as f32 / file.sample_rate;
            println!("{path}: {:.2}% load, off for {shown:.1} s: {said:?}", 100.0 * load);
        }
    }
}
