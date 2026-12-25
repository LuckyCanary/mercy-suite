use std::f32::consts::{PI, TAU};

use crate::dsp::slot::Effect;
use crate::dsp::smooth::Smooth;
use crate::dsp::{Frame, flush, keep, lerp, mix_gains};

const MOST_STAGES: usize = 12;
/// How far full Depth sweeps either side of the centre.
const SWEEP_OCTAVES: f32 = 2.5;
/// The right side sweeps a quarter cycle behind the left.
const PHASES: [f32; 2] = [0.0, 0.25];

/// Where the four stages of the vibe sit around the centre, from the capacitors of the Uni-Vibe:
/// 15 nF, 220 nF, 470 pF and 4.7 nF.
const VIBE_STAGES: [f32; 4] = [0.616, 0.042, 19.66, 1.966];
/// How long its lamp and the light-sensitive resistors around it take to light up and to go dark.
const LIGHT_MS: f32 = 25.0;
const DARK_MS: f32 = 110.0;

#[derive(Clone, Copy, PartialEq)]
pub enum PhaserKind {
    /// Every two of these equal stages cut one notch.
    Stages(usize),
    /// Four unequal stages, which move by a lamp and throb more than they sweep.
    Vibe,
}

#[derive(Clone)]
pub struct PhaserSettings {
    pub kind: PhaserKind,
    pub rate_hz: f32,
    pub depth: f32,
    pub centre_hz: f32,
    /// From -1 to 1. Not for the vibe.
    pub feedback: f32,
    pub mix: f32,
}

#[derive(Clone, Copy, Default)]
struct Channel {
    states: [f32; MOST_STAGES],
    last: f32,
    coefficients: [f32; MOST_STAGES],
    steps: [f32; MOST_STAGES],
    /// How bright the vibe's lamp is, from 0 to 1.
    light: f32,
}

/// A chain of allpass filters swept up and down, mixed with the dry sound.
pub struct Phaser {
    sample_rate: f32,
    phase: f32,
    depth: Smooth,
    /// In octaves.
    centre: Smooth,
    feedback: Smooth,
    mix: Smooth,
    channels: [Channel; 2],
    primed: bool,
}

impl Phaser {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            phase: 0.0,
            depth: Smooth::new(sample_rate, 50.0),
            centre: Smooth::new(sample_rate, 20.0),
            feedback: Smooth::new(sample_rate, 20.0),
            mix: Smooth::new(sample_rate, 20.0),
            channels: Default::default(),
            primed: false,
        }
    }

    /// Of a first-order allpass that turns the phase a quarter turn at `hz`.
    fn coefficient(&self, hz: f32) -> f32 {
        let t = (PI * hz.clamp(20.0, 0.45 * self.sample_rate) / self.sample_rate).tan();
        (t - 1.0) / (t + 1.0)
    }
}

impl Effect for Phaser {
    type Settings = PhaserSettings;

    fn process(&mut self, settings: &PhaserSettings, frames: &mut [Frame]) {
        let count = frames.len();
        let is_vibe = settings.kind == PhaserKind::Vibe;
        let stages = match settings.kind {
            PhaserKind::Stages(stages) => stages.min(MOST_STAGES),
            PhaserKind::Vibe => VIBE_STAGES.len(),
        };
        self.depth.set(settings.depth);
        self.centre.set(settings.centre_hz.log2());
        self.feedback.set(if is_vibe { 0.0 } else { settings.feedback });
        self.mix.set(settings.mix);
        self.phase = (self.phase + settings.rate_hz * count as f32 / self.sample_rate).fract();
        let depth = self.depth.advance(count);
        let centre = self.centre.advance(count);

        for (index, offset) in PHASES.iter().enumerate() {
            let mut sway = ((self.phase + offset) * TAU).sin();
            if is_vibe {
                let target = 0.5 + 0.5 * sway;
                let light = self.channels[index].light;
                let slow = keep(self.sample_rate, if target > light { LIGHT_MS } else { DARK_MS });
                let left = if self.primed { slow.powi(count as i32) } else { 0.0 };
                let light = lerp(target, light, left);
                self.channels[index].light = light;
                sway = 2.0 * light - 1.0;
            }
            let hz = (centre + depth * SWEEP_OCTAVES * sway).exp2();
            let mut targets = [0.0; MOST_STAGES];
            if is_vibe {
                for (target, place) in targets.iter_mut().zip(VIBE_STAGES) {
                    *target = self.coefficient(place * hz);
                }
            } else {
                targets[..stages].fill(self.coefficient(hz));
            }
            let channel = &mut self.channels[index];
            if !self.primed {
                channel.coefficients = targets;
            }
            for (stage, target) in targets.into_iter().enumerate() {
                channel.steps[stage] = (target - channel.coefficients[stage]) / count as f32;
            }
        }
        self.primed = true;

        for frame in frames {
            let feedback = self.feedback.next();
            let (dry, wet) = mix_gains(self.mix.next());
            for (sample, channel) in frame.iter_mut().zip(&mut self.channels) {
                let mut signal = *sample + feedback * channel.last;
                let own = channel.states.iter_mut().zip(&mut channel.coefficients);
                for ((state, a), step) in own.zip(channel.steps).take(stages) {
                    *a += step;
                    let output = *a * signal + *state;
                    *state = flush(signal - *a * output);
                    signal = output;
                }
                channel.last = signal;
                *sample = dry * *sample + wet * signal;
            }
        }
    }

    fn reset(&mut self) {
        for smooth in [&mut self.depth, &mut self.centre, &mut self.feedback, &mut self.mix] {
            smooth.reset();
        }
        self.channels = Default::default();
        self.primed = false;
    }

    fn align(&mut self, phase: f32) {
        self.phase = phase;
    }
}
