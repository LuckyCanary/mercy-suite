use super::Frame;
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{Coefficients, Glide, Svf};

#[derive(Clone)]
pub struct FilterSettings {
    pub low_cut: f32,
    pub high_cut: f32,
    pub resonance: f32,
}

pub struct Filter {
    sample_rate: f32,
    /// In octaves, so sweeps feel even.
    low_cut: Smooth,
    high_cut: Smooth,
    resonance: Smooth,
    high_pass: Glide,
    low_pass: Glide,
    filters: [[Svf; 2]; 2],
}

impl Filter {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            low_cut: Smooth::new(sample_rate, 20.0),
            high_cut: Smooth::new(sample_rate, 20.0),
            resonance: Smooth::new(sample_rate, 20.0),
            high_pass: Glide::default(),
            low_pass: Glide::default(),
            filters: Default::default(),
        }
    }
}

impl Effect for Filter {
    type Settings = FilterSettings;

    fn process(&mut self, settings: &FilterSettings, frames: &mut [Frame]) {
        self.low_cut.set(settings.low_cut.log2());
        self.high_cut.set(settings.high_cut.log2());
        self.resonance.set(settings.resonance);
        let q = self.resonance.advance(frames.len());
        let low_cut = self.low_cut.advance(frames.len()).exp2();
        let high_cut = self.high_cut.advance(frames.len()).exp2();
        self.high_pass.aim(Coefficients::high_pass(self.sample_rate, low_cut, q), frames.len());
        self.low_pass.aim(Coefficients::low_pass(self.sample_rate, high_cut, q), frames.len());

        for frame in frames {
            let high_pass = self.high_pass.next();
            let low_pass = self.low_pass.next();
            for (sample, [first, second]) in frame.iter_mut().zip(&mut self.filters) {
                *sample = second.process(&low_pass, first.process(&high_pass, *sample));
            }
        }
    }

    fn reset(&mut self) {
        self.low_cut.reset();
        self.high_cut.reset();
        self.resonance.reset();
        self.high_pass.reset();
        self.low_pass.reset();
        self.filters = Default::default();
    }
}
