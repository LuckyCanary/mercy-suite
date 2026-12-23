use super::Frame;
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};

#[derive(Clone)]
pub struct WidthSettings {
    /// 0 is mono, 1 leaves the sound as it is, 2 doubles the difference between the sides.
    pub width: f32,
    /// Below this the sides are made the same, which keeps bass centred and safe in mono.
    pub mono_below_hz: f32,
}

/// Turns the difference between the channels up or down.
pub struct Width {
    sample_rate: f32,
    width: Smooth,
    /// In octaves.
    mono_below: Smooth,
    glide: Glide,
    filter: Svf,
}

impl Width {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            width: Smooth::new(sample_rate, 20.0),
            mono_below: Smooth::new(sample_rate, 20.0),
            glide: Glide::default(),
            filter: Svf::default(),
        }
    }
}

impl Effect for Width {
    type Settings = WidthSettings;

    fn process(&mut self, settings: &WidthSettings, frames: &mut [Frame]) {
        self.width.set(settings.width);
        self.mono_below.set(settings.mono_below_hz.log2());
        let hz = self.mono_below.advance(frames.len()).exp2();
        self.glide.aim(Coefficients::high_pass(self.sample_rate, hz, BUTTERWORTH_Q), frames.len());

        for frame in frames {
            let high_pass = self.glide.next();
            let [left, right] = *frame;
            let mid = 0.5 * (left + right);
            let side = self.width.next() * self.filter.process(&high_pass, 0.5 * (left - right));
            *frame = [mid + side, mid - side];
        }
    }

    fn reset(&mut self) {
        self.width.reset();
        self.mono_below.reset();
        self.glide.reset();
        self.filter = Svf::default();
    }
}
