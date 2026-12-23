use super::slot::Effect;
use super::smooth::Smooth;
use super::{Frame, lerp};

pub struct CrusherSettings {
    /// From 1 to 16, in fractions too.
    pub bits: f32,
    /// How many samples each held sample lasts, at least 1.
    pub downsample: f32,
    pub mix: f32,
}

/// Fewer bits and a lower sample rate, for lo-fi grit. The steps and the harsh tones they fold
/// back are the point, so nothing smooths them.
pub struct Crusher {
    /// Progress towards the next held sample.
    phase: f32,
    held: Frame,
    mix: Smooth,
}

impl Crusher {
    pub fn new(sample_rate: f32) -> Self {
        Self { phase: 1.0, held: [0.0; 2], mix: Smooth::new(sample_rate, 20.0) }
    }
}

impl Effect for Crusher {
    type Settings = CrusherSettings;

    fn process(&mut self, settings: &CrusherSettings, frames: &mut [Frame]) {
        self.mix.set(settings.mix);
        let steps = (settings.bits - 1.0).exp2();
        let advance = 1.0 / settings.downsample.max(1.0);

        for frame in frames {
            self.phase += advance;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                self.held = frame.map(|sample| (sample * steps).round() / steps);
            }
            let mix = self.mix.next();
            for (sample, held) in frame.iter_mut().zip(self.held) {
                *sample = lerp(*sample, held, mix);
            }
        }
    }

    fn reset(&mut self) {
        self.phase = 1.0;
        self.held = [0.0; 2];
        self.mix.reset();
    }
}
