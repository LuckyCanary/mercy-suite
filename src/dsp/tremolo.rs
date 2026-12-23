use std::f32::consts::{FRAC_PI_2, SQRT_2, TAU};

use super::slot::{Effect, Fader};
use super::smooth::Smooth;
use super::{Frame, lerp};

#[derive(Clone)]
pub struct TremoloSettings {
    pub rate_hz: f32,
    pub depth: f32,
    /// 0 is a sine, 1 nearly a square.
    pub shape: f32,
    /// Moves the sound between the sides instead of turning it up and down.
    pub pan: bool,
}

/// Turns the volume, or the balance, up and down with a wave.
pub struct Tremolo {
    sample_rate: f32,
    phase: f32,
    depth: Smooth,
    shape: Smooth,
    pan: Fader,
}

impl Tremolo {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            phase: 0.0,
            depth: Smooth::new(sample_rate, 20.0),
            shape: Smooth::new(sample_rate, 20.0),
            pan: Fader::new(sample_rate),
        }
    }
}

/// A sine squeezed towards a square. Its edges stay rounded, since a true square would click.
fn wave(phase: f32, shape: f32) -> f32 {
    let steepness = 0.01 + 12.0 * shape;
    (steepness * (phase * TAU).sin()).tanh() / steepness.tanh()
}

impl Effect for Tremolo {
    type Settings = TremoloSettings;

    fn process(&mut self, settings: &TremoloSettings, frames: &mut [Frame]) {
        self.depth.set(settings.depth);
        self.shape.set(settings.shape);
        self.pan.set(settings.pan);

        for frame in frames {
            self.phase = (self.phase + settings.rate_hz / self.sample_rate).fract();
            let depth = self.depth.next();
            let wave = wave(self.phase, self.shape.next());
            let volume = 1.0 - depth * (0.5 - 0.5 * wave);
            // Equal-power panning, scaled so the middle leaves both sides as they are.
            let (right, left) = ((0.5 + 0.5 * depth * wave) * FRAC_PI_2).sin_cos();
            let pan = self.pan.next();
            for (sample, side) in frame.iter_mut().zip([left, right]) {
                *sample *= lerp(volume, SQRT_2 * side, pan);
            }
        }
    }

    fn reset(&mut self) {
        self.depth.reset();
        self.shape.reset();
        self.pan.reset();
    }

    fn align(&mut self, phase: f32) {
        self.phase = phase;
    }
}
