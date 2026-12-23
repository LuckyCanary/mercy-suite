use std::f32::consts::TAU;

use super::delay_line::DelayLine;
use super::slot::Effect;
use super::smooth::Smooth;
use super::{Frame, flush, mix_gains};

/// The shortest delay. Mixed with the dry sound, it cancels 1 kHz.
const MIN_SECONDS: f32 = 0.0005;
/// How much further full Depth sweeps the delay.
const SWEEP_SECONDS: f32 = 0.005;
/// The right side sweeps a quarter cycle behind the left.
const PHASES: [f32; 2] = [0.0, 0.25];

#[derive(Clone)]
pub struct FlangerSettings {
    pub rate_hz: f32,
    pub depth: f32,
    /// From -1 to 1. Negative feedback gives a hollower sound.
    pub feedback: f32,
    pub mix: f32,
}

/// A very short swept delay mixed with the dry sound, which sweeps a comb of notches up and down.
pub struct Flanger {
    sample_rate: f32,
    phase: f32,
    depth: Smooth,
    feedback: Smooth,
    mix: Smooth,
    lines: [DelayLine; 2],
}

impl Flanger {
    pub fn new(sample_rate: f32) -> Self {
        let longest = ((MIN_SECONDS + SWEEP_SECONDS) * sample_rate) as usize + 1;
        Self {
            sample_rate,
            phase: 0.0,
            depth: Smooth::new(sample_rate, 50.0),
            feedback: Smooth::new(sample_rate, 20.0),
            mix: Smooth::new(sample_rate, 20.0),
            lines: std::array::from_fn(|_| DelayLine::new(longest)),
        }
    }
}

impl Effect for Flanger {
    type Settings = FlangerSettings;
    const REPEATS: bool = true;
    const EVEN_POWER: bool = true;

    fn mix(settings: &mut FlangerSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &FlangerSettings, frames: &mut [Frame]) {
        self.depth.set(settings.depth);
        self.feedback.set(settings.feedback);
        self.mix.set(settings.mix);

        for frame in frames {
            self.phase = (self.phase + settings.rate_hz / self.sample_rate).fract();
            let depth = self.depth.next();
            let feedback = self.feedback.next();
            let (dry, wet) = mix_gains(self.mix.next());
            for ((sample, line), offset) in frame.iter_mut().zip(&mut self.lines).zip(PHASES) {
                let sway = 0.5 - 0.5 * ((self.phase + offset) * TAU).cos();
                // Reading before writing adds one sample of delay.
                let delay = (MIN_SECONDS + depth * SWEEP_SECONDS * sway) * self.sample_rate - 1.0;
                let echo = line.read_between(delay.max(1.0));
                line.push(flush(*sample + feedback * echo));
                *sample = dry * *sample + wet * echo;
            }
        }
    }

    fn reset(&mut self) {
        self.depth.reset();
        self.feedback.reset();
        self.mix.reset();
        for line in &mut self.lines {
            line.clear();
        }
    }
}
