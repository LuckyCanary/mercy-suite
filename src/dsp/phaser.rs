use std::f32::consts::{PI, TAU};

use super::slot::Effect;
use super::smooth::Smooth;
use super::{Frame, flush, mix_gains};

/// Six stages turn the phase half a turn at three frequencies, which mixed with the dry sound
/// gives three notches.
const STAGES: usize = 6;
/// How far full Depth sweeps either side of the centre.
const SWEEP_OCTAVES: f32 = 2.5;
/// The right side sweeps a quarter cycle behind the left.
const PHASES: [f32; 2] = [0.0, 0.25];

#[derive(Clone)]
pub struct PhaserSettings {
    pub rate_hz: f32,
    pub depth: f32,
    pub centre_hz: f32,
    pub feedback: f32,
    pub mix: f32,
}

#[derive(Clone, Copy, Default)]
struct Channel {
    states: [f32; STAGES],
    last: f32,
    coefficient: f32,
    step: f32,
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
    const EVEN_POWER: bool = true;

    fn mix(settings: &mut PhaserSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &PhaserSettings, frames: &mut [Frame]) {
        let count = frames.len();
        self.depth.set(settings.depth);
        self.centre.set(settings.centre_hz.log2());
        self.feedback.set(settings.feedback);
        self.mix.set(settings.mix);
        self.phase = (self.phase + settings.rate_hz * count as f32 / self.sample_rate).fract();
        let depth = self.depth.advance(count);
        let centre = self.centre.advance(count);

        for (index, offset) in PHASES.iter().enumerate() {
            let sway = ((self.phase + offset) * TAU).sin();
            let target = self.coefficient((centre + depth * SWEEP_OCTAVES * sway).exp2());
            let channel = &mut self.channels[index];
            if !self.primed {
                channel.coefficient = target;
            }
            channel.step = (target - channel.coefficient) / count as f32;
        }
        self.primed = true;

        for frame in frames {
            let feedback = self.feedback.next();
            let (dry, wet) = mix_gains(self.mix.next());
            for (sample, channel) in frame.iter_mut().zip(&mut self.channels) {
                channel.coefficient += channel.step;
                let a = channel.coefficient;
                let mut signal = *sample + feedback * channel.last;
                for state in &mut channel.states {
                    let output = a * signal + *state;
                    *state = flush(signal - a * output);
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
}
