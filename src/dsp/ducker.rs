//! Turns an effect's sound down while something is played, so it doesn't cover the notes, and
//! brings it back in the gaps.

use super::{Frame, db_to_gain, gain_to_db, keep, lerp};

/// How far the sound steps back at full amount.
const DEPTH_DB: f32 = 24.0;
/// It steps back all the way while the playing is at most this far below its loudest of late, and
/// not at all this far below. Going by the loudest lets it work the same for quiet instruments.
const PLAYING_DB: f32 = 10.0;
const RESTING_DB: f32 = 30.0;
/// How fast the loudest is forgotten, and the lowest it gets, or hiss would pass for playing.
const FORGET_DB_PER_SECOND: f32 = 3.0;
const QUIETEST_DB: f32 = -60.0;
/// Longer than the lowest notes' waves, so the level holds steady between their peaks.
const LEVEL_MS: f32 = 60.0;
const ATTACK_MS: f32 = 10.0;
const RELEASE_MS: f32 = 250.0;

pub struct Ducker {
    sample_rate: f32,
    level: f32,
    loudest_db: f32,
    reduction_db: f32,
}

impl Ducker {
    pub fn new(sample_rate: f32) -> Self {
        Self { sample_rate, level: 0.0, loudest_db: QUIETEST_DB, reduction_db: 0.0 }
    }

    /// Turns `wet` down by what is played in `dry`. An amount of 0 costs nothing and leaves it
    /// exactly as it is.
    pub fn process(&mut self, amount: f32, dry: &[Frame], wet: &mut [Frame]) {
        if amount == 0.0 && self.reduction_db < 0.01 {
            self.reset();
            return;
        }
        let frames = dry.len() as f32;
        let over_run = |milliseconds: f32| keep(self.sample_rate, milliseconds).powf(frames);
        let peak = dry.iter().flatten().fold(0.0f32, |most, sample| most.max(sample.abs()));
        self.level = peak.max(self.level * over_run(LEVEL_MS));
        let level_db = gain_to_db(self.level);
        let forgotten = FORGET_DB_PER_SECOND * frames / self.sample_rate;
        self.loudest_db = level_db.max(self.loudest_db - forgotten).max(QUIETEST_DB);

        let below = self.loudest_db - level_db;
        let playing = ((RESTING_DB - below) / (RESTING_DB - PLAYING_DB)).clamp(0.0, 1.0);
        let wanted = amount * DEPTH_DB * playing;
        let keep = over_run(if wanted > self.reduction_db { ATTACK_MS } else { RELEASE_MS });
        let before = db_to_gain(-self.reduction_db);
        self.reduction_db = wanted + (self.reduction_db - wanted) * keep;
        let after = db_to_gain(-self.reduction_db);
        for (index, frame) in wet.iter_mut().enumerate() {
            let gain = lerp(before, after, (index + 1) as f32 / frames);
            *frame = frame.map(|sample| sample * gain);
        }
    }

    pub fn reset(&mut self) {
        (self.level, self.loudest_db, self.reduction_db) = (0.0, QUIETEST_DB, 0.0);
    }
}
