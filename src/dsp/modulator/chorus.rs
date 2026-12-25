use std::f32::consts::TAU;

use crate::dsp::delay_line::DelayLine;
use crate::dsp::shaper::Curve;
use crate::dsp::slot::Effect;
use crate::dsp::smooth::Smooth;
use crate::dsp::svf::{BUTTERWORTH_Q, Coefficients, Svf};
use crate::dsp::{Frame, mix_gains};

const CENTRE_SECONDS: f32 = 0.012;
const MAX_SWING_SECONDS: f32 = 0.005;
/// Fast rates get a smaller swing, so full Depth never detunes by more than about a third of a
/// semitone.
const MAX_DETUNE: f32 = 0.02;

/// How much of a triangle the vintage sweep is. The rest rounds its corners.
const TRIANGLE: f32 = 0.98;
/// What the filters around a chain of capacitors leave, and the level its sound clips at.
const VINTAGE_HZ: f32 = 6_000.0;
const VINTAGE_CLIP: f32 = 0.5;

/// The quick sweep on top of each voice of an ensemble, and what is left of the slow one's detune.
const QUICK_HZ: f32 = 6.0;
const QUICK_DETUNE: f32 = 0.008;
const SLOW_DETUNE: f32 = 0.014;

#[derive(Clone, Copy, PartialEq)]
pub enum ChorusKind {
    /// Two voices a side on a sine, at full bandwidth.
    Clean,
    /// One voice a side on a triangle, dark and slightly clipped, as in pedals that pass the sound
    /// along a chain of capacitors.
    Vintage,
    /// Three voices a side, each with a slow and a quick sweep, as in string machines.
    Ensemble,
}

impl ChorusKind {
    /// Where the voices of both sides are in the cycle, spread so that none move together.
    fn phases(self) -> [&'static [f32]; 2] {
        match self {
            Self::Clean => [&[0.0, 0.5], &[0.25, 0.75]],
            Self::Vintage => [&[0.0], &[0.5]],
            Self::Ensemble => [&[0.0, 1.0 / 3.0, 2.0 / 3.0], &[1.0 / 6.0, 0.5, 5.0 / 6.0]],
        }
    }

    /// How far the delay swings at full depth.
    fn swing_seconds(self, rate_hz: f32) -> f32 {
        MAX_SWING_SECONDS.min(match self {
            Self::Clean => MAX_DETUNE / (TAU * rate_hz),
            // A triangle goes there and back at the same speed all the way.
            Self::Vintage => MAX_DETUNE / (4.0 * rate_hz),
            Self::Ensemble => SLOW_DETUNE / (TAU * rate_hz),
        })
    }
}

#[derive(Clone)]
pub struct ChorusSettings {
    pub kind: ChorusKind,
    pub rate_hz: f32,
    pub depth: f32,
    /// What the voices lose at both ends, if anything.
    pub low_cut_hz: Option<f32>,
    pub high_cut_hz: Option<f32>,
    pub mix: f32,
}

#[derive(Default)]
struct Filters {
    vintage: Svf,
    low_cut: Svf,
    high_cut: Svf,
}

pub struct Chorus {
    sample_rate: f32,
    phase: f32,
    quick: f32,
    /// In samples at full depth.
    swing: Smooth,
    depth: Smooth,
    mix: Smooth,
    lines: [DelayLine; 2],
    clip: [Curve; 2],
    filters: [Filters; 2],
    vintage: Coefficients,
}

impl Chorus {
    pub fn new(sample_rate: f32) -> Self {
        let quick = QUICK_DETUNE / (TAU * QUICK_HZ);
        let longest = ((CENTRE_SECONDS + MAX_SWING_SECONDS + quick) * sample_rate) as usize + 1;
        Self {
            sample_rate,
            phase: 0.0,
            quick: 0.0,
            swing: Smooth::new(sample_rate, 50.0),
            depth: Smooth::new(sample_rate, 50.0),
            mix: Smooth::new(sample_rate, 20.0),
            lines: std::array::from_fn(|_| DelayLine::new(longest)),
            clip: Default::default(),
            filters: Default::default(),
            vintage: Coefficients::low_pass(sample_rate, VINTAGE_HZ, BUTTERWORTH_Q),
        }
    }
}

impl Effect for Chorus {
    type Settings = ChorusSettings;

    fn process(&mut self, settings: &ChorusSettings, frames: &mut [Frame]) {
        let kind = settings.kind;
        let rate = self.sample_rate;
        self.swing.set(settings.depth * kind.swing_seconds(settings.rate_hz) * rate);
        self.depth.set(settings.depth);
        self.mix.set(settings.mix);
        let phases = kind.phases();
        let level = 1.0 / (phases[0].len() as f32).sqrt();
        let quick_swing = QUICK_DETUNE / (TAU * QUICK_HZ) * rate;
        let low_cut =
            settings.low_cut_hz.map(|hz| Coefficients::high_pass(rate, hz, BUTTERWORTH_Q));
        let high_cut =
            settings.high_cut_hz.map(|hz| Coefficients::low_pass(rate, hz, BUTTERWORTH_Q));

        // One that is switched on later starts without the sound it heard last.
        for filters in &mut self.filters {
            if low_cut.is_none() {
                filters.low_cut = Svf::default();
            }
            if high_cut.is_none() {
                filters.high_cut = Svf::default();
            }
        }

        for frame in frames {
            self.phase = (self.phase + settings.rate_hz / rate).fract();
            self.quick = (self.quick + QUICK_HZ / rate).fract();
            let swing = self.swing.next();
            let quick_swing = quick_swing * self.depth.next();
            let (dry, wet) = mix_gains(self.mix.next());
            for (side, sample) in frame.iter_mut().enumerate() {
                let line = &mut self.lines[side];
                line.push(match kind {
                    ChorusKind::Vintage => {
                        VINTAGE_CLIP * self.clip[side].process(*sample / VINTAGE_CLIP)
                    }
                    _ => *sample,
                });
                let voices = phases[side].iter().map(|offset| {
                    let sine = ((self.phase + offset) * TAU).sin();
                    let sway = match kind {
                        ChorusKind::Clean => swing * sine,
                        ChorusKind::Vintage => swing * (TRIANGLE * sine).asin() / TRIANGLE.asin(),
                        ChorusKind::Ensemble => {
                            swing * sine + quick_swing * ((self.quick + offset) * TAU).sin()
                        }
                    };
                    line.read_between(CENTRE_SECONDS * rate + sway)
                });
                let mut voices = level * voices.sum::<f32>();
                let filters = &mut self.filters[side];
                if kind == ChorusKind::Vintage {
                    voices = filters.vintage.process(&self.vintage, voices);
                }
                if let Some(cut) = &low_cut {
                    voices = filters.low_cut.process(cut, voices);
                }
                if let Some(cut) = &high_cut {
                    voices = filters.high_cut.process(cut, voices);
                }
                *sample = dry * *sample + wet * voices;
            }
        }
    }

    fn reset(&mut self) {
        self.swing.reset();
        self.depth.reset();
        self.mix.reset();
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.clip = Default::default();
        self.filters = Default::default();
    }

    fn align(&mut self, phase: f32) {
        self.phase = phase;
    }
}
