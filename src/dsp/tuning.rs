//! Tells whether the strings are in tune, from notes that are played anyway.

use super::onsets::Onsets;
use super::pitch::tracker::Tracker;
use super::{db_to_gain, gain_to_db};

/// How far off the strings may be, in cents, and over how many held notes that is judged.
const TUNED_CENTS: f32 = 12.0;
const NOTES: usize = 9;
/// A note is held once its pitch stays within so many cents for so many looks, 5 ms apart.
const HELD_CENTS: f32 = 6.0;
const HELD_LOOKS: usize = 40;
const LOOK_SECONDS: f32 = 0.005;
/// Quieter than this below the peaks is hum rather than a note, and hum is never in tune.
const NOTE_DB: f32 = -36.0;
/// Picks quieter than this are none.
const PICK_DB: f32 = -70.0;

/// How far the strings are off, in cents, and since when.
pub type Drift = Option<(f32, f64)>;

pub struct Tuning {
    rate: f32,
    peak: f32,
    onsets: Onsets,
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
    drift: Drift,
}

impl Tuning {
    pub fn new(rate: f32) -> Self {
        Self {
            rate,
            peak: 0.0,
            onsets: Onsets::new(rate),
            tracker: Tracker::new(rate),
            look: 0,
            held: 0.0,
            looks: 0,
            is_picked: false,
            offs: [(0.0, 0.0); NOTES],
            notes: 0,
            drift: None,
        }
    }

    /// Forgets what was played, without setting any memory aside.
    pub fn reset(&mut self) {
        self.onsets.reset();
        self.tracker.reset();
        (self.peak, self.look, self.looks) = (0.0, 0, 0);
        (self.is_picked, self.notes, self.drift) = (false, 0, None);
    }

    /// The highest peak so far.
    pub fn peak_db(&self) -> f32 {
        gain_to_db(self.peak)
    }

    pub fn drift(&self) -> Drift {
        self.drift
    }

    /// Takes in one sample, at a time in seconds, with A4 tuned to `reference` hertz.
    pub fn hear(&mut self, left: f32, right: f32, at: f64, reference: f32) {
        let size = left.abs().max(right.abs());
        self.peak = self.peak.max(size);
        if self.onsets.hear(size, db_to_gain(PICK_DB)) {
            (self.looks, self.is_picked) = (0, true);
        }
        self.tracker.push(0.5 * (left + right));
        self.look += 1;
        if self.look as f32 >= LOOK_SECONDS * self.rate {
            self.look = 0;
            self.follow_pitch(at, reference);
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
            self.judge();
        }
    }

    /// By the median of the last held notes, so that no bend and no wrong note counts.
    fn judge(&mut self) {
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
        // Without any, it was tuned up since.
        self.drift = is_off.then(|| (middle, self.drift.map_or(oldest, |(_, since)| since)));
    }
}
