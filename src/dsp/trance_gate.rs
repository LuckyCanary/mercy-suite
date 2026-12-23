use super::slot::Effect;
use super::smooth::Smooth;
use super::{Frame, flush, keep};

/// Steps in one pass through a pattern.
pub const STEPS: usize = 16;

#[derive(Clone)]
pub struct TranceGateSettings {
    /// Steps per second.
    pub rate_hz: f32,
    /// Which steps let the sound through, the first step in the highest bit.
    pub pattern: u16,
    pub depth: f32,
    /// How much of each open step the sound stays on, from 0 to 1.
    pub length: f32,
    /// How long the volume takes to follow the steps.
    pub smooth_ms: f32,
}

/// Chops the sound into a rhythm of steps that are on or off.
pub struct TranceGate {
    sample_rate: f32,
    /// Where in the whole pattern the gate is, from 0 to 1.
    phase: f32,
    depth: Smooth,
    gain: f32,
}

impl TranceGate {
    pub fn new(sample_rate: f32) -> Self {
        Self { sample_rate, phase: 0.0, depth: Smooth::new(sample_rate, 20.0), gain: 1.0 }
    }
}

impl Effect for TranceGate {
    type Settings = TranceGateSettings;

    fn process(&mut self, settings: &TranceGateSettings, frames: &mut [Frame]) {
        self.depth.set(settings.depth);
        let keep = keep(self.sample_rate, settings.smooth_ms);
        let advance = settings.rate_hz / STEPS as f32 / self.sample_rate;
        for frame in frames {
            self.phase = (self.phase + advance).fract();
            let position = self.phase * STEPS as f32;
            let step = (position as usize).min(STEPS - 1);
            let on = settings.pattern & (1 << (STEPS - 1 - step)) != 0;
            let open = on && position.fract() < settings.length;
            let depth = self.depth.next();
            let target = if open { 1.0 } else { 1.0 - depth };
            self.gain = target + flush(self.gain - target) * keep;
            let gain = self.gain;
            *frame = frame.map(|sample| sample * gain);
        }
    }

    fn reset(&mut self) {
        self.depth.reset();
        self.gain = 1.0;
    }

    fn align(&mut self, phase: f32) {
        self.phase = phase;
    }
}
