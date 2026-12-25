//! Listens to the guitar while the host records, and tells afterwards what went wrong and when.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use nice_plug::prelude::AtomicF32;

use super::handover::Shared;
use super::onsets::Onsets;
use super::pitch::tracker::Tracker;
use super::{db_to_gain, gain_to_db};

/// Shorter recordings are false starts.
const SHORTEST_SECONDS: f32 = 4.0;
/// An input at full scale for so many samples in a row was cut off.
const FULL: f32 = 0.999;
const FULL_SAMPLES: usize = 3;
/// Clips closer together than this, in seconds, are one.
const APART_SECONDS: f64 = 1.0;
const CLIPS: usize = 3;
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
/// How far off a string may be, in cents, and over how many held notes that is judged.
const TUNED_CENTS: f32 = 12.0;
const NOTES: usize = 9;
/// A note is held once its pitch stays within so many cents for so many looks, 5 ms apart.
const HELD_CENTS: f32 = 6.0;
const HELD_LOOKS: usize = 40;
const LOOK_SECONDS: f32 = 0.005;
/// Quieter than this below the peaks is hum rather than a note, and hum is never in tune.
const NOTE_DB: f32 = -36.0;
/// How long the window shows it.
const NEWS_LASTS: Duration = Duration::from_secs(90);

/// What was found in a take. Times are in seconds of the song.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Findings {
    clips: usize,
    clipped_at: [f64; CLIPS],
    /// The highest peak, if it is too low.
    quiet_db: Option<f32>,
    /// How far the noise is below the peaks, if that isn't far.
    noise_db: Option<f32>,
    /// How far the notes were off in the end, in cents, and since when.
    off: Option<(f32, f64)>,
}

fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u32;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

impl Findings {
    /// Nothing when all is well. What can't be repaired later comes first.
    pub fn text(&self) -> Option<String> {
        let mut parts = Vec::new();
        if self.clips > 0 {
            let shown = &self.clipped_at[..self.clips.min(CLIPS)];
            let times = shown.iter().map(|at| clock(*at)).collect::<Vec<_>>().join(", ");
            let more = if self.clips > CLIPS { " and later" } else { "" };
            parts.push(format!("clipped at {times}{more}, so turn your interface down"));
        }
        if let Some((cents, since)) = self.off {
            let way = if cents < 0.0 { "flat" } else { "sharp" };
            parts.push(format!("{:.0} cents {way} since {}", cents.abs(), clock(since)));
        }
        if let Some(db) = self.quiet_db {
            parts.push(format!("peaks at only {db:.0} dB, so turn your interface up"));
        }
        if let Some(db) = self.noise_db {
            parts.push(format!("noise only {db:.0} dB below your playing"));
        }
        (!parts.is_empty()).then(|| format!("Last take: {}.", parts.join("; ")))
    }
}

/// What the audio thread and the window share.
pub struct ReportControl {
    found: Shared<Option<Findings>>,
    /// The words for it, and since when the window shows them.
    news: Shared<Option<(Instant, String)>>,
    /// What A4 is tuned to, in hertz.
    pub reference: AtomicF32,
}

impl Default for ReportControl {
    fn default() -> Self {
        let reference = AtomicF32::new(440.0);
        Self { found: Shared::default(), news: Shared::default(), reference }
    }
}

impl ReportControl {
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
    rate: f32,
    is_recording: bool,
    seconds: f32,
    findings: Findings,
    last_clip: f64,
    full: usize,
    peak: f32,
    onsets: Onsets,
    /// The stretch that isn't over yet: its power and length.
    power: f32,
    count: usize,
    /// The levels of the last stretches, and the quietest that held still.
    levels: [f32; STILL],
    stretches: usize,
    noise_db: Option<f32>,
    tracker: Tracker,
    look: usize,
    /// The pitch that is being held, in semitones, for so many looks.
    held: f32,
    looks: usize,
    /// Whether the last pick has yet to be judged.
    is_picked: bool,
    /// How far the last held notes were off, in cents, and when each was.
    offs: [(f32, f64); NOTES],
    notes: usize,
}

impl Reporter {
    pub fn new(rate: f32) -> Self {
        Self {
            rate,
            is_recording: false,
            seconds: 0.0,
            findings: Findings::default(),
            last_clip: f64::NEG_INFINITY,
            full: 0,
            peak: 0.0,
            onsets: Onsets::new(rate),
            power: 0.0,
            count: 0,
            levels: [0.0; STILL],
            stretches: 0,
            noise_db: None,
            tracker: Tracker::new(rate),
            look: 0,
            held: 0.0,
            looks: 0,
            is_picked: false,
            offs: [(0.0, 0.0); NOTES],
            notes: 0,
        }
    }

    /// Forgets the take before, without setting any memory aside.
    fn start(&mut self) {
        self.is_recording = true;
        (self.seconds, self.findings) = (0.0, Findings::default());
        (self.last_clip, self.full, self.peak) = (f64::NEG_INFINITY, 0, 0.0);
        self.onsets.reset();
        (self.power, self.count, self.stretches, self.noise_db) = (0.0, 0, 0, None);
        self.tracker.reset();
        (self.look, self.looks, self.notes, self.is_picked) = (0, 0, 0, false);
    }

    /// Takes in the guitar as it comes in, before any gain, with its place in the song in seconds
    /// while the host records.
    pub fn hear(
        &mut self,
        control: &ReportControl,
        recording: Option<f64>,
        left: &[f32],
        right: &[f32],
    ) {
        let Some(song) = recording else {
            if self.is_recording {
                self.is_recording = false;
                self.finish(control);
            }
            return;
        };
        if !self.is_recording {
            self.start();
        }
        let reference = control.reference.load(Ordering::Relaxed);
        for (index, (left, right)) in left.iter().zip(right).enumerate() {
            let at = song + index as f64 / f64::from(self.rate);
            let size = left.abs().max(right.abs());
            self.peak = self.peak.max(size);
            self.full = if size >= FULL { self.full + 1 } else { 0 };
            if self.full == FULL_SAMPLES {
                self.clip(at);
            }
            let mono = 0.5 * (left + right);
            self.power += mono * mono;
            self.count += 1;
            if self.count as f32 >= STRETCH_SECONDS * self.rate {
                self.end_stretch();
            }
            if self.onsets.hear(size, db_to_gain(NOTHING_DB)) {
                (self.looks, self.is_picked) = (0, true);
            }
            self.tracker.push(mono);
            self.look += 1;
            if self.look as f32 >= LOOK_SECONDS * self.rate {
                self.look = 0;
                self.follow_pitch(at, reference);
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

    fn follow_pitch(&mut self, at: f64, reference: f32) {
        let is_note = self.is_picked && self.onsets.level() > db_to_gain(NOTE_DB) * self.peak;
        let Some(period) = self.tracker.period().filter(|_| is_note) else {
            self.looks = 0;
            return;
        };
        let pitch = 12.0 * (self.rate / period / reference).log2();
        if self.looks == 0 || 100.0 * (pitch - self.held).abs() > HELD_CENTS {
            (self.held, self.looks) = (pitch, 1);
            return;
        }
        self.looks += 1;
        // Slow, so that it ends up in the middle of what was held.
        self.held += (pitch - self.held) / self.looks as f32;
        // Once for each note.
        if self.looks == HELD_LOOKS {
            self.is_picked = false;
            self.offs[self.notes % NOTES] = (100.0 * (self.held - self.held.round()), at);
            self.notes += 1;
            self.judge_tuning();
        }
    }

    /// By the median of the last held notes, so that no bend and no wrong note counts.
    fn judge_tuning(&mut self) {
        if self.notes < NOTES {
            return;
        }
        let mut cents = self.offs.map(|(cents, _)| cents);
        cents.sort_unstable_by(f32::total_cmp);
        let middle = cents[NOTES / 2];
        // Notes that are off to both sides are fingers, not strings.
        let agree = cents.iter().filter(|cents| (*cents - middle).abs() < TUNED_CENTS).count();
        let is_off = middle.abs() > TUNED_CENTS && 3 * agree >= 2 * NOTES;
        let oldest = self.offs[self.notes % NOTES].1;
        self.findings.off = match (is_off, self.findings.off) {
            (true, Some((_, since))) => Some((middle, since)),
            (true, None) => Some((middle, oldest)),
            // Tuned up since.
            (false, _) => None,
        };
    }

    fn finish(&mut self, control: &ReportControl) {
        let peak_db = gain_to_db(self.peak);
        if self.seconds < SHORTEST_SECONDS || peak_db < NOTHING_DB {
            return;
        }
        let mut findings = self.findings;
        findings.quiet_db = (peak_db < QUIET_DB).then_some(peak_db);
        findings.noise_db =
            self.noise_db.map(|noise| peak_db - noise).filter(|below| *below < CLEAN_DB);
        if let Some(mut found) = control.found.peek() {
            *found = Some(findings);
        }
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
            reporter.hear(control, Some(from + index as f64 * 0.01), block, block);
        }
        reporter.hear(control, None, &[0.0; 64], &[0.0; 64]);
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
            reporter.hear(&control, None, &loud, &loud);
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

    /// Prints what it says about the takes in `EIGHTFOLD_AUDIO`.
    #[test]
    #[ignore = "prints numbers"]
    fn report_report() {
        let paths = std::env::var("EIGHTFOLD_AUDIO").expect("EIGHTFOLD_AUDIO lists WAV files");
        for path in paths.split(';') {
            let file = crate::wav::read(&std::fs::read(path).unwrap()).unwrap();
            let control = ReportControl::default();
            let mut reporter = Reporter::new(file.sample_rate);
            let started = Instant::now();
            for (index, block) in file.frames.chunks(480).enumerate() {
                let (left, right): (Vec<f32>, Vec<f32>) =
                    block.iter().map(|x| (x[0], x[1])).unzip();
                let at = index as f64 * 480.0 / f64::from(file.sample_rate);
                reporter.hear(&control, Some(at), &left, &right);
            }
            let load =
                started.elapsed().as_secs_f32() * file.sample_rate / file.frames.len() as f32;
            reporter.hear(&control, None, &[0.0], &[0.0]);
            let said = control.news();
            println!("{path}: {:.2}% load, {} held notes: {said:?}", 100.0 * load, reporter.notes);
        }
    }
}
