use super::layer::Heard;
use super::slot::Effect;
use super::{BLOCK, Frame, db_to_gain, gain_to_db, keep};

/// How quickly the level detector lets go between the peaks of a waveform.
const DETECTOR_MS: f32 = 10.0;

#[derive(Clone)]
pub struct GateSettings {
    pub threshold_db: f32,
    /// How steeply sound below the threshold is turned down. 2 is a gentle expander, 20 a gate.
    pub ratio: f32,
    /// The furthest the sound is turned down.
    pub range_db: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    /// Once open, the gate only closes this far below the threshold, so that it can be high
    /// enough for noise and still let notes ring out.
    pub close_db: f32,
    /// How long it stays open after the sound drops, so a decaying note doesn't make it chatter.
    pub hold_ms: f32,
    /// Listens to the guitar as played instead of the sound that reaches the gate. Behind an amp
    /// noise is nearly as loud as notes, but in the guitar it isn't.
    pub as_played: bool,
}

/// Turns down noise and bleed below the threshold. Both channels share one gain.
pub struct Gate {
    sample_rate: f32,
    detector: f32,
    detector_keep: f32,
    reduction_db: f32,
    hold: usize,
    is_open: bool,
    /// The sound as played, for the frames about to be processed.
    played: [f32; BLOCK],
    /// Deepest gain reduction in the last run of frames, for the meter.
    pub peak_reduction_db: f32,
    /// The loudest it heard in them, to set the threshold by.
    pub heard: f32,
}

impl Gate {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            detector: 0.0,
            detector_keep: keep(sample_rate, DETECTOR_MS),
            reduction_db: 0.0,
            hold: 0,
            is_open: false,
            played: [0.0; BLOCK],
            peak_reduction_db: 0.0,
            heard: 0.0,
        }
    }
}

impl Effect for Gate {
    type Settings = GateSettings;

    fn process(&mut self, settings: &GateSettings, frames: &mut [Frame]) {
        let attack = keep(self.sample_rate, settings.attack_ms);
        let release = keep(self.sample_rate, settings.release_ms);
        let hold = (settings.hold_ms * self.sample_rate / 1_000.0) as usize;
        self.peak_reduction_db = 0.0;
        self.heard = 0.0;

        for (frame, played) in frames.iter_mut().zip(self.played) {
            let peak =
                if settings.as_played { played.abs() } else { frame[0].abs().max(frame[1].abs()) };
            self.detector = peak.max(self.detector * self.detector_keep);
            self.heard = self.heard.max(self.detector);
            let under = settings.threshold_db - gain_to_db(self.detector);
            self.is_open = under <= if self.is_open { settings.close_db } else { 0.0 };
            let wanted = if self.is_open {
                0.0
            } else {
                (under * (settings.ratio - 1.0)).clamp(0.0, settings.range_db)
            };
            if wanted <= self.reduction_db {
                self.hold = hold;
                self.reduction_db = wanted + (self.reduction_db - wanted) * attack;
            } else if self.hold > 0 {
                self.hold -= 1;
            } else {
                self.reduction_db = wanted + (self.reduction_db - wanted) * release;
            }
            self.peak_reduction_db = self.peak_reduction_db.max(self.reduction_db);

            let gain = db_to_gain(-self.reduction_db);
            for sample in frame {
                *sample *= gain;
            }
        }
    }

    fn reset(&mut self) {
        self.detector = 0.0;
        self.reduction_db = 0.0;
        self.hold = 0;
        self.is_open = false;
        self.peak_reduction_db = 0.0;
        self.heard = 0.0;
    }

    fn listen(&mut self, heard: &Heard, late: usize, count: usize) {
        self.played = heard.played.latest(late, count);
    }
}
