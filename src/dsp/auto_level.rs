//! Keeps the guitar and the sound at a good level by itself, without evening out the playing.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use nice_plug::prelude::AtomicF32;

use super::loudness::{Ear, ear_weights};
use super::onsets::Onsets;
use super::svf::Coefficients;
use super::{Frame, db_to_gain, gain_to_db};

/// Quieter than this nobody plays.
const QUIETEST_DB: f32 = -70.0;
/// Hum has no picks in it, so only so long after one it counts as playing.
const PLAYING_SECONDS: f32 = 1.5;
/// Nothing is raised before this much was played, as the first notes may be soft ones.
const LEARN_SECONDS: f32 = 2.0;
/// The hardest picking is remembered for this long, or a soft verse would be raised. After that it
/// fades, in dB per second.
const MEMORY_SECONDS: f32 = 20.0;
const FORGET_DB: f32 = 0.5;
/// Picking this close below the hardest keeps it in mind.
const AS_HARD_DB: f32 = 3.0;
/// How fast the gains go down and up, in dB per second. Too loud is worse than too quiet.
const INPUT_DB: [f32; 2] = [40.0, 8.0];
const OUTPUT_DB: [f32; 2] = [24.0, 12.0];
const INPUT_RANGE_DB: [f32; 2] = [-24.0, 48.0];
const OUTPUT_RANGE_DB: [f32; 2] = [-18.0, 18.0];
/// A sound comes out about as loud as the guitar went in. This much either way isn't worth moving.
const CLOSE_DB: f32 = 1.0;
/// A sound is judged by the last few seconds, but not before it played for a moment.
const SPAN_SECONDS: f32 = 3.0;
const LEAST_SECONDS: f32 = 0.5;
/// Less than this isn't a quiet sound but one that is faded out or muted.
const MUTED_DB: f32 = -40.0;
/// Below this input there is only noise to compare.
const PAUSE_DB: f32 = -50.0;

/// The gains found so far, which projects keep.
#[derive(Default)]
pub struct Found {
    pub input_db: AtomicF32,
    pub output_db: AtomicF32,
}

#[derive(Clone)]
pub struct AutoLevelSettings {
    /// Between which levels the hardest picking peaks.
    pub lowest_db: f32,
    pub highest_db: f32,
    /// Leaves the gains where they are.
    pub is_held: bool,
    pub found: Arc<Found>,
}

/// Moves a gain on for some time, faster down than up.
fn approach(from: f32, to: f32, [down, up]: [f32; 2], seconds: f32) -> f32 {
    from + (to - from).clamp(-down * seconds, up * seconds)
}

pub struct AutoLevel {
    sample_rate: f32,
    onsets: Onsets,
    /// Since the last pick.
    since: f32,
    played: f32,
    /// How the hardest picking peaks, in dB, and since when nothing was as hard.
    hardest_db: f32,
    softer_for: f32,
    weights: [Coefficients; 2],
    ears: [Ear; 2],
    /// The mean squares of what goes in and comes out, over so many seconds.
    heard: [f32; 2],
    seconds: f32,
    input: f32,
}

impl AutoLevel {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            onsets: Onsets::new(sample_rate),
            since: PLAYING_SECONDS,
            played: 0.0,
            hardest_db: QUIETEST_DB,
            softer_for: 0.0,
            weights: ear_weights(sample_rate),
            ears: Default::default(),
            heard: [0.0; 2],
            seconds: 0.0,
            input: 0.0,
        }
    }

    /// Listens to the guitar with the gain set by hand, `gain`, and returns how many dB to add.
    pub fn hear_input(&mut self, settings: &AutoLevelSettings, gain: f32, frames: &[Frame]) -> f32 {
        let found = &settings.found.input_db;
        let now = found.load(Ordering::Relaxed);
        if settings.is_held {
            return now;
        }
        let seconds = frames.len() as f32 / self.sample_rate;
        self.since += seconds;
        let mut peak = 0.0f32;
        for frame in frames {
            let size = gain * frame[0].abs().max(frame[1].abs());
            peak = peak.max(size);
            if self.onsets.hear(size, db_to_gain(QUIETEST_DB)) {
                self.since = 0.0;
            }
        }
        if !peak.is_finite() || self.since >= PLAYING_SECONDS {
            return now;
        }
        self.played += seconds;
        let peak_db = gain_to_db(peak);
        self.softer_for += seconds;
        if peak_db > self.hardest_db - AS_HARD_DB {
            self.softer_for = 0.0;
        }
        if self.softer_for > MEMORY_SECONDS {
            self.hardest_db -= FORGET_DB * seconds;
        }
        self.hardest_db = self.hardest_db.max(peak_db);
        let lowest = settings.lowest_db - self.hardest_db;
        let highest = settings.highest_db.max(settings.lowest_db) - self.hardest_db;
        let mut wanted = now.clamp(lowest, highest);
        if self.played < LEARN_SECONDS {
            wanted = wanted.min(now);
        }
        let [least, most] = INPUT_RANGE_DB;
        let next = approach(now, wanted.clamp(least, most), INPUT_DB, seconds);
        found.store(next, Ordering::Relaxed);
        next
    }

    /// Belongs before the effects, with what they get.
    pub fn before(&mut self, frames: &[Frame]) {
        self.input = self.ears[0].hear_frames(&self.weights, frames);
    }

    /// Belongs behind the effects. Returns how many dB to add to what comes out.
    pub fn hear_output(&mut self, settings: &AutoLevelSettings, frames: &[Frame]) -> f32 {
        let found = &settings.found.output_db;
        let now = found.load(Ordering::Relaxed);
        let output = self.ears[1].hear_frames(&self.weights, frames);
        let power_db = |power: f32| 0.5 * gain_to_db(power);
        let is_played = power_db(self.input) > PAUSE_DB && self.since < PLAYING_SECONDS;
        if settings.is_held || !is_played || !output.is_finite() {
            return now;
        }
        let seconds = frames.len() as f32 / self.sample_rate;
        self.seconds = (self.seconds + seconds).min(SPAN_SECONDS);
        let share = (seconds / self.seconds).min(1.0);
        for (heard, power) in self.heard.iter_mut().zip([self.input, output]) {
            *heard += share * (power - *heard);
        }
        let louder = power_db(self.heard[1]) - power_db(self.heard[0]);
        if self.seconds < LEAST_SECONDS || louder < MUTED_DB {
            return now;
        }
        let [least, most] = OUTPUT_RANGE_DB;
        let wanted = now.clamp(-louder - CLOSE_DB, -louder + CLOSE_DB).clamp(least, most);
        let next = approach(now, wanted, OUTPUT_DB, seconds);
        found.store(next, Ordering::Relaxed);
        next
    }

    /// The next sound is judged by itself.
    pub fn change_sound(&mut self) {
        self.seconds = 0.0;
        self.heard = [0.0; 2];
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.sample_rate);
    }
}
