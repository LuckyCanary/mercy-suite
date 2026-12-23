use super::slot::Effect;
use super::{BLOCK, Frame, db_to_gain, keep};

/// A new note is a jump of this much (6 dB) above the recent level.
const ONSET_JUMP: f32 = 2.0;
/// Notes closer together than this count as one, so a pick's scrape doesn't restart the swell.
const HOLD_SECONDS: f32 = 0.05;
/// How quickly the last note fades before the next one swells in.
const DROP_SECONDS: f32 = 0.001;

pub struct SwellSettings {
    pub threshold_db: f32,
    pub attack_ms: f32,
}

/// Fades every new note in from silence, like a volume pedal rolled up after each pick, which
/// takes away the pluck and leaves a bowed or synth-like swell.
pub struct Swell {
    sample_rate: f32,
    fast: f32,
    slow: f32,
    fast_attack: f32,
    fast_release: f32,
    slow_keep: f32,
    /// From 0 to 1 over a note's swell.
    progress: f32,
    dropping: bool,
    hold: usize,
    /// The level of the sound as played, for the frames about to be processed.
    played: [f32; BLOCK],
}

impl Swell {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            fast: 0.0,
            slow: 0.0,
            fast_attack: keep(sample_rate, 0.5),
            fast_release: keep(sample_rate, 15.0),
            slow_keep: keep(sample_rate, 40.0),
            progress: 0.0,
            dropping: false,
            hold: 0,
            played: [0.0; BLOCK],
        }
    }

    /// Notes are found in the sound as played, before other effects even out its level.
    pub fn listen(&mut self, levels: &[f32]) {
        self.played[..levels.len()].copy_from_slice(levels);
    }
}

impl Effect for Swell {
    type Settings = SwellSettings;

    fn process(&mut self, settings: &SwellSettings, frames: &mut [Frame]) {
        let threshold = db_to_gain(settings.threshold_db);
        let rise = 1000.0 / (settings.attack_ms * self.sample_rate);
        let drop = 1.0 / (DROP_SECONDS * self.sample_rate);
        for (frame, &level) in frames.iter_mut().zip(&self.played) {
            let fast_keep = if level > self.fast { self.fast_attack } else { self.fast_release };
            self.fast = level + fast_keep * (self.fast - level);
            self.slow = self.fast + self.slow_keep * (self.slow - self.fast);

            self.hold = self.hold.saturating_sub(1);
            if self.hold == 0 && self.fast > threshold && self.fast > ONSET_JUMP * self.slow {
                self.dropping = true;
                self.hold = (HOLD_SECONDS * self.sample_rate) as usize;
            }
            if self.dropping {
                self.progress -= drop;
                if self.progress <= 0.0 {
                    self.progress = 0.0;
                    self.dropping = false;
                }
            } else {
                self.progress = (self.progress + rise).min(1.0);
            }
            // Squared, the swell starts gently, as a pedal sounds.
            let gain = self.progress * self.progress;
            *frame = frame.map(|sample| sample * gain);
        }
    }

    fn reset(&mut self) {
        self.fast = 0.0;
        self.slow = 0.0;
        self.progress = 0.0;
        self.dropping = false;
        self.hold = 0;
    }
}
