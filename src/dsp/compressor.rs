use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Svf};
use super::{Frame, db_to_gain, gain_to_db, keep, lerp};

const KNEE_DB: f32 = 6.0;
/// The sidechain filter keeps bass from pumping the whole mix.
const SIDECHAIN_HZ: f32 = 120.0;
/// The level is the loudest sample of the last one to two of these. Longer than half a wave of
/// 42 Hz, so the gain stops following the single waves of bass notes, which distorts them.
const HOLD_SECONDS: f32 = 0.012;

/// The loudest value of the last one to two stretches of a fixed length. Two running maxima
/// give that without remembering every sample.
struct PeakHold {
    length: usize,
    filled: usize,
    current: f32,
    previous: f32,
}

impl PeakHold {
    fn new(length: usize) -> Self {
        Self { length: length.max(1), filled: 0, current: 0.0, previous: 0.0 }
    }

    fn next(&mut self, value: f32) -> f32 {
        self.current = self.current.max(value);
        let peak = self.current.max(self.previous);
        self.filled += 1;
        if self.filled == self.length {
            self.previous = self.current;
            self.current = 0.0;
            self.filled = 0;
        }
        peak
    }

    fn reset(&mut self) {
        (self.filled, self.current, self.previous) = (0, 0.0, 0.0);
    }
}

#[derive(Clone)]
pub struct CompressorSettings {
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub makeup_db: f32,
    /// Below 1 blends in the uncompressed sound, which is parallel compression.
    pub mix: f32,
    pub sidechain_filter: bool,
}

/// Both channels share one gain, so the stereo image stays put.
pub struct Compressor {
    sample_rate: f32,
    reduction_db: f32,
    makeup: Smooth,
    mix: Smooth,
    sidechain: Coefficients,
    sidechain_filters: [Svf; 2],
    peak: PeakHold,
    /// Deepest gain reduction in the last run of frames, for the meter.
    pub peak_reduction_db: f32,
}

impl Compressor {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            peak: PeakHold::new((HOLD_SECONDS * sample_rate) as usize),
            reduction_db: 0.0,
            makeup: Smooth::new(sample_rate, 20.0),
            mix: Smooth::new(sample_rate, 20.0),
            sidechain: Coefficients::high_pass(sample_rate, SIDECHAIN_HZ, BUTTERWORTH_Q),
            sidechain_filters: Default::default(),
            peak_reduction_db: 0.0,
        }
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

    fn mix(settings: &mut CompressorSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &CompressorSettings, frames: &mut [Frame]) {
        self.makeup.set(db_to_gain(settings.makeup_db));
        self.mix.set(settings.mix);
        let attack = keep(self.sample_rate, settings.attack_ms);
        let release = keep(self.sample_rate, settings.release_ms);
        self.peak_reduction_db = 0.0;

        for frame in frames {
            // The filters run either way, so switching them in finds them settled.
            let mut filtered = [0.0; 2];
            for ((filtered, sample), filter) in
                filtered.iter_mut().zip(*frame).zip(&mut self.sidechain_filters)
            {
                *filtered = filter.process(&self.sidechain, sample);
            }
            let heard = if settings.sidechain_filter { filtered } else { *frame };
            let level = gain_to_db(self.peak.next(heard[0].abs().max(heard[1].abs())));
            let wanted = wanted_reduction(settings, level);
            let keep = if wanted > self.reduction_db { attack } else { release };
            self.reduction_db = wanted + (self.reduction_db - wanted) * keep;
            self.peak_reduction_db = self.peak_reduction_db.max(self.reduction_db);

            let compressed = db_to_gain(-self.reduction_db) * self.makeup.next();
            let gain = lerp(1.0, compressed, self.mix.next());
            for sample in frame {
                *sample *= gain;
            }
        }
    }

    fn reset(&mut self) {
        self.reduction_db = 0.0;
        self.peak.reset();
        self.peak_reduction_db = 0.0;
        self.makeup.reset();
        self.mix.reset();
        self.sidechain_filters = Default::default();
    }
}
