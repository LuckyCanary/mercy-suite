use std::f32::consts::TAU;

use super::layer::Heard;
use super::shaper::{Curve, Shape};
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Svf};
use super::{BLOCK, Frame, db_to_gain, gain_to_db, keep, lerp};

/// The level is the loudest sample of the last one to two of these. Longer than half a wave of
/// 42 Hz, so the gain stops following the single waves of bass notes, which distorts them.
const HOLD_SECONDS: f32 = 0.012;
/// Automatic makeup keeps sound that peaks here as loud as it came in. That is where chords ring
/// after the pick, once Set gain by playing has put the hardest picking at -12 dB, and evens out the
/// loudness over real playing.
const EVEN_DB: f32 = -18.0;
/// How long a loud passage has to last until the slow release takes over, and how much slower
/// that one is.
const CHARGE_MS: f32 = 500.0;
const TAIL: f32 = 6.0;
/// The colour bends the wave as far as if its peaks reached this share of where it clips, once
/// the sound is turned down by this much.
const COLOUR: f32 = 0.6;
const COLOURED_DB: f32 = 9.0;
/// How much of the sound the bending takes at that share, given back so the level stays.
const COLOUR_LOSS: f32 = 0.11;
/// Only sound below about here is bent, as overtones of higher sound fold back as noise.
const COLOUR_HZ: f32 = 4_000.0;

#[derive(Clone, Copy, PartialEq)]
pub enum CompressorKind {
    Clean,
    /// Sets in gently, and lets go of long notes slowly, as a lamp and a light-sensitive resistor
    /// do.
    Optical,
    /// Grabs hard at the threshold and adds overtones the more it does.
    Squash,
}

impl CompressorKind {
    /// How many decibels around the threshold it takes to set in.
    fn knee_db(self) -> f32 {
        match self {
            Self::Clean => 6.0,
            Self::Optical => 20.0,
            Self::Squash => 1.0,
        }
    }
}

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
    pub kind: CompressorKind,
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub makeup_db: f32,
    /// Adds what the threshold and the ratio take from hard playing.
    pub auto_makeup: bool,
    /// Lets go slower the longer the sound was loud. The optical type always does.
    pub auto_release: bool,
    /// Below 1 blends in the uncompressed sound, which is parallel compression.
    pub mix: f32,
    /// Goes by the sound on the sidechain instead of its own.
    pub by_sidechain: bool,
    /// Doesn't hear what is below this, which keeps bass from pumping everything else.
    pub low_cut_hz: Option<f32>,
}

/// Both channels share one gain, so the stereo image stays put.
pub struct Compressor {
    sample_rate: f32,
    /// Follows the attack and the release.
    quick_db: f32,
    /// Builds up over long loud passages, and lets go slowly.
    slow_db: f32,
    slow_share: Smooth,
    makeup: Smooth,
    mix: Smooth,
    /// What the filters were last set to. They stay on their last frequency while they are off.
    low_cut_hz: f32,
    low_cut: Coefficients,
    low_cut_filters: [Svf; 2],
    /// The sound on the sidechain, for the frames about to be processed.
    sidechain: [f32; BLOCK],
    peak: PeakHold,
    colour: Smooth,
    curves: [Curve; 2],
    lows: [f32; 2],
    /// The level the colour goes by, as it bends the lows too.
    colour_peak: PeakHold,
    /// Deepest gain reduction in the last run of frames, for the meter.
    pub peak_reduction_db: f32,
}

impl Compressor {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            peak: PeakHold::new((HOLD_SECONDS * sample_rate) as usize),
            colour: Smooth::new(sample_rate, 20.0),
            curves: Default::default(),
            lows: [0.0; 2],
            colour_peak: PeakHold::new((HOLD_SECONDS * sample_rate) as usize),
            quick_db: 0.0,
            slow_db: 0.0,
            slow_share: Smooth::new(sample_rate, 50.0),
            makeup: Smooth::new(sample_rate, 20.0),
            mix: Smooth::new(sample_rate, 20.0),
            low_cut_hz: 0.0,
            low_cut: Coefficients::default(),
            low_cut_filters: Default::default(),
            sidechain: [0.0; BLOCK],
            peak_reduction_db: 0.0,
        }
    }
}

/// How far a level is turned down once the attack has passed.
pub fn wanted_reduction(settings: &CompressorSettings, level_db: f32) -> f32 {
    let slope = 1.0 - 1.0 / settings.ratio;
    let over = level_db - settings.threshold_db;
    let knee = settings.kind.knee_db();
    if over <= -knee / 2.0 {
        0.0
    } else if over < knee / 2.0 {
        slope * (over + knee / 2.0).powi(2) / (2.0 * knee)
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
        // The sidechain says nothing about how loud the sound itself is.
        let by_itself = !settings.by_sidechain;
        let auto = if settings.auto_makeup && by_itself {
            wanted_reduction(settings, EVEN_DB)
        } else {
            0.0
        };
        self.makeup.set(db_to_gain(settings.makeup_db + auto));
        let slow = settings.auto_release || settings.kind == CompressorKind::Optical;
        self.slow_share.set(if slow { 1.0 } else { 0.0 });
        self.colour.set(if settings.kind == CompressorKind::Squash { 1.0 } else { 0.0 });
        self.mix.set(settings.mix);
        let attack = keep(self.sample_rate, settings.attack_ms);
        let release = keep(self.sample_rate, settings.release_ms);
        let lows = 1.0 - (-TAU * COLOUR_HZ / self.sample_rate).exp();
        let charge = keep(self.sample_rate, CHARGE_MS);
        let tail = keep(self.sample_rate, settings.release_ms * TAIL);
        self.peak_reduction_db = 0.0;
        if let Some(hz) = settings.low_cut_hz.filter(|hz| *hz != self.low_cut_hz) {
            self.low_cut = Coefficients::high_pass(self.sample_rate, hz, BUTTERWORTH_Q);
            self.low_cut_hz = hz;
        }

        for (frame, sidechain) in frames.iter_mut().zip(self.sidechain) {
            let source = if settings.by_sidechain { [sidechain; 2] } else { *frame };
            // The filters run either way, so switching them in finds them settled.
            let mut filtered = [0.0; 2];
            for ((filtered, sample), filter) in
                filtered.iter_mut().zip(source).zip(&mut self.low_cut_filters)
            {
                *filtered = filter.process(&self.low_cut, sample);
            }
            let heard = if settings.low_cut_hz.is_some() { filtered } else { source };
            let level = gain_to_db(self.peak.next(heard[0].abs().max(heard[1].abs())));
            let wanted = wanted_reduction(settings, level);
            let keep = if wanted > self.quick_db { attack } else { release };
            self.quick_db = wanted + (self.quick_db - wanted) * keep;
            let keep = if wanted > self.slow_db { charge } else { tail };
            self.slow_db = wanted + (self.slow_db - wanted) * keep;
            let reduction_db = self.quick_db.max(self.slow_db * self.slow_share.next());
            self.peak_reduction_db = self.peak_reduction_db.max(reduction_db);

            let compressed = db_to_gain(-reduction_db) * self.makeup.next();
            let mix = self.mix.next();
            let gain = lerp(1.0, compressed, mix);
            let colour = self.colour.next() * (reduction_db / COLOURED_DB).min(1.0);
            let peak = self.colour_peak.next(frame[0].abs().max(frame[1].abs()));
            if colour == 0.0 {
                *frame = frame.map(|sample| sample * gain);
                continue;
            }
            // Relative to its own level, so soft and hard notes get the same overtones.
            let full = peak.max(1e-6) / COLOUR;
            for ((sample, curve), low) in frame.iter_mut().zip(&mut self.curves).zip(&mut self.lows)
            {
                *low += (*sample - *low) * lows;
                let added = full * curve.added(Shape::Slow, *low / full) + *low * COLOUR_LOSS;
                *sample = *sample * gain + added * colour * compressed * mix;
            }
        }
    }

    fn reset(&mut self) {
        (self.quick_db, self.slow_db) = (0.0, 0.0);
        self.slow_share.reset();
        self.colour.reset();
        self.curves = Default::default();
        self.lows = [0.0; 2];
        self.colour_peak.reset();
        self.peak.reset();
        self.peak_reduction_db = 0.0;
        self.makeup.reset();
        self.mix.reset();
        self.low_cut_filters = Default::default();
    }

    fn listen(&mut self, heard: &Heard, late: usize, count: usize) {
        self.sidechain = heard.voice.latest(late, count);
    }
}
