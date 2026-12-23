use super::chorus::{Chorus, ChorusSettings};
use super::compressor::{Compressor, CompressorSettings};
use super::delay::{Delay, DelaySettings};
use super::delay_line::DelayLine;
use super::eq::{Eq, EqSettings};
use super::filter::{Filter, FilterSettings};
use super::limiter::{Limiter, LimiterSettings};
use super::reverb::{Reverb, ReverbSettings};
use super::saturation::{Saturation, SaturationSettings};
use super::slot::{Fader, Slot};
use super::{BLOCK, Frame, lerp};

/// Louder input than this (+60 dB) is a fault upstream, and would overflow in the feedback loops.
const LOUDEST_INPUT: f32 = 1000.0;

/// Each effect's switch and settings.
pub struct Settings {
    pub bypass: bool,
    pub filter: (bool, FilterSettings),
    pub eq: (bool, EqSettings),
    pub compressor: (bool, CompressorSettings),
    pub saturation: (bool, SaturationSettings),
    pub chorus: (bool, ChorusSettings),
    pub delay: (bool, DelaySettings),
    pub reverb: (bool, ReverbSettings),
    pub limiter: (bool, LimiterSettings),
}

/// All effects in their fixed order.
pub struct Chain {
    filter: Slot<Filter>,
    eq: Slot<Eq>,
    compressor: Slot<Compressor>,
    saturation: Slot<Saturation>,
    chorus: Slot<Chorus>,
    delay: Slot<Delay>,
    reverb: Slot<Reverb>,
    limiter: Limiter,
    bypass: Fader,
    /// The untouched input, delayed by the plugin's latency so that bypassing causes no jump.
    dry: [DelayLine; 2],
}

/// What the meters show for one stretch of audio.
#[derive(Default)]
pub struct Levels {
    pub output_peak: Frame,
    pub compressor_db: f32,
    pub limiter_db: f32,
}

impl Chain {
    pub fn new(sample_rate: f32) -> Self {
        let limiter = Limiter::new(sample_rate);
        Self {
            filter: Slot::new(sample_rate, Filter::new(sample_rate)),
            eq: Slot::new(sample_rate, Eq::new(sample_rate)),
            compressor: Slot::new(sample_rate, Compressor::new(sample_rate)),
            saturation: Slot::new(sample_rate, Saturation::new(sample_rate)),
            chorus: Slot::new(sample_rate, Chorus::new(sample_rate)),
            delay: Slot::new(sample_rate, Delay::new(sample_rate)),
            reverb: Slot::new(sample_rate, Reverb::new(sample_rate)),
            bypass: Fader::new(sample_rate),
            dry: std::array::from_fn(|_| DelayLine::new(limiter.latency())),
            limiter,
        }
    }

    pub fn latency(&self) -> usize {
        self.limiter.latency()
    }

    /// Takes any number of samples, the same for both channels.
    pub fn process(&mut self, settings: &Settings, left: &mut [f32], right: &mut [f32]) -> Levels {
        let mut levels = Levels::default();
        for (left, right) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)) {
            let mut frames = [[0.0; 2]; BLOCK];
            let frames = &mut frames[..left.len()];
            for ((frame, left), right) in frames.iter_mut().zip(left.iter()).zip(right.iter()) {
                *frame = [*left, *right];
            }
            self.process_block(settings, frames);
            for ((frame, left), right) in frames.iter().zip(left).zip(right) {
                [*left, *right] = *frame;
                for (peak, sample) in levels.output_peak.iter_mut().zip(frame) {
                    *peak = peak.max(sample.abs());
                }
            }
            if !self.compressor.is_off() {
                let reduction = self.compressor.effect.peak_reduction_db;
                levels.compressor_db = levels.compressor_db.max(reduction);
            }
            levels.limiter_db = levels.limiter_db.max(self.limiter.peak_reduction_db);
        }
        levels
    }

    fn process_block(&mut self, settings: &Settings, frames: &mut [Frame]) {
        let mut dry = [[0.0; 2]; BLOCK];
        let dry = &mut dry[..frames.len()];
        for (delayed, frame) in dry.iter_mut().zip(frames.iter_mut()) {
            for ((delayed, sample), line) in delayed.iter_mut().zip(frame).zip(&mut self.dry) {
                *sample = if sample.is_finite() {
                    sample.clamp(-LOUDEST_INPUT, LOUDEST_INPUT)
                } else {
                    0.0
                };
                line.push(*sample);
                *delayed = line.read(self.limiter.latency());
            }
        }

        self.bypass.set(settings.bypass);
        if self.bypass.is_fully_on() {
            // The limiter keeps its delayed sound current, and the rest starts over with a fade.
            self.limiter.process(false, &settings.limiter.1, frames);
            self.filter.switch_off();
            self.eq.switch_off();
            self.compressor.switch_off();
            self.saturation.switch_off();
            self.chorus.switch_off();
            self.delay.switch_off();
            self.reverb.switch_off();
            frames.copy_from_slice(dry);
            return;
        }

        self.filter.process(settings.filter.0, &settings.filter.1, frames);
        self.eq.process(settings.eq.0, &settings.eq.1, frames);
        self.compressor.process(settings.compressor.0, &settings.compressor.1, frames);
        self.saturation.process(settings.saturation.0, &settings.saturation.1, frames);
        self.chorus.process(settings.chorus.0, &settings.chorus.1, frames);
        self.delay.process(settings.delay.0, &settings.delay.1, frames);
        self.reverb.process(settings.reverb.0, &settings.reverb.1, frames);
        self.limiter.process(settings.limiter.0, &settings.limiter.1, frames);

        for (frame, dry) in frames.iter_mut().zip(dry) {
            let amount = self.bypass.next();
            for (sample, dry) in frame.iter_mut().zip(dry) {
                *sample = lerp(*sample, *dry, amount);
            }
        }
    }

    pub fn reset(&mut self) {
        self.filter.reset();
        self.eq.reset();
        self.compressor.reset();
        self.saturation.reset();
        self.chorus.reset();
        self.delay.reset();
        self.reverb.reset();
        self.limiter.reset();
        self.bypass.reset();
        for line in &mut self.dry {
            line.clear();
        }
    }
}
