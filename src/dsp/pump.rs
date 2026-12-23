use super::Frame;
use super::slot::Effect;
use super::smooth::Smooth;

#[derive(Clone)]
pub struct PumpSettings {
    /// Dips per second.
    pub rate_hz: f32,
    pub depth: f32,
    /// How much of each cycle the sound takes to come back up, from 0 to 1.
    pub release: f32,
    /// 0 comes back up evenly, 1 stays down longest and then rises quickly.
    pub curve: f32,
}

/// Dips the volume on every beat and lets it swell back, like a compressor keyed by a kick drum.
pub struct Pump {
    sample_rate: f32,
    phase: f32,
    depth: Smooth,
    /// Rounds off the drop at the start of each cycle, which would otherwise click.
    gain: Smooth,
}

impl Pump {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            phase: 0.0,
            depth: Smooth::new(sample_rate, 20.0),
            gain: Smooth::new(sample_rate, 1.0),
        }
    }
}

impl Effect for Pump {
    type Settings = PumpSettings;

    fn process(&mut self, settings: &PumpSettings, frames: &mut [Frame]) {
        self.depth.set(settings.depth);
        let steepness = 1.0 + 3.0 * settings.curve;
        for frame in frames {
            self.phase = (self.phase + settings.rate_hz / self.sample_rate).fract();
            let rise = (self.phase / settings.release.max(0.01)).min(1.0).powf(steepness);
            self.gain.set(1.0 - self.depth.next() * (1.0 - rise));
            let gain = self.gain.next();
            *frame = frame.map(|sample| sample * gain);
        }
    }

    fn reset(&mut self) {
        self.depth.reset();
        self.gain.reset();
    }

    fn align(&mut self, phase: f32) {
        self.phase = phase;
    }
}
