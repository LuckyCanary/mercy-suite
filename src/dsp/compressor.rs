use super::slot::Effect;
use super::smooth::Smooth;
use super::{Frame, db_to_gain, gain_to_db};

const KNEE_DB: f32 = 6.0;

pub struct CompressorSettings {
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub makeup_db: f32,
}

/// Both channels share one gain, so the stereo image stays put.
pub struct Compressor {
    sample_rate: f32,
    reduction_db: f32,
    makeup: Smooth,
    /// Deepest gain reduction in the last run of frames, for the meter.
    pub peak_reduction_db: f32,
}

impl Compressor {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            reduction_db: 0.0,
            makeup: Smooth::new(sample_rate, 20.0),
            peak_reduction_db: 0.0,
        }
    }

    fn keep(&self, milliseconds: f32) -> f32 {
        (-1000.0 / (milliseconds * self.sample_rate)).exp()
    }
}

/// How far a level is turned down once the attack has passed.
fn wanted_reduction(settings: &CompressorSettings, level_db: f32) -> f32 {
    let slope = 1.0 - 1.0 / settings.ratio;
    let over = level_db - settings.threshold_db;
    if over <= -KNEE_DB / 2.0 {
        0.0
    } else if over < KNEE_DB / 2.0 {
        slope * (over + KNEE_DB / 2.0).powi(2) / (2.0 * KNEE_DB)
    } else {
        slope * over
    }
}

impl Effect for Compressor {
    type Settings = CompressorSettings;

    fn process(&mut self, settings: &CompressorSettings, frames: &mut [Frame]) {
        self.makeup.set(db_to_gain(settings.makeup_db));
        let attack = self.keep(settings.attack_ms);
        let release = self.keep(settings.release_ms);
        self.peak_reduction_db = 0.0;

        for frame in frames {
            let level = gain_to_db(frame[0].abs().max(frame[1].abs()));
            let wanted = wanted_reduction(settings, level);
            let keep = if wanted > self.reduction_db { attack } else { release };
            self.reduction_db = wanted + (self.reduction_db - wanted) * keep;
            self.peak_reduction_db = self.peak_reduction_db.max(self.reduction_db);

            let gain = db_to_gain(-self.reduction_db) * self.makeup.next();
            for sample in frame {
                *sample *= gain;
            }
        }
    }

    fn reset(&mut self) {
        self.reduction_db = 0.0;
        self.peak_reduction_db = 0.0;
        self.makeup.reset();
    }
}
