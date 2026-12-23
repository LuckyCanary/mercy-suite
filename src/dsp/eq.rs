use super::Frame;
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};

const LOW_SHELF_HZ: f32 = 120.0;
const HIGH_SHELF_HZ: f32 = 8000.0;
const MID_Q: f32 = 0.9;

pub struct EqSettings {
    pub low_db: f32,
    pub mid_db: f32,
    pub mid_hz: f32,
    pub high_db: f32,
}

pub struct Eq {
    sample_rate: f32,
    low: Smooth,
    mid: Smooth,
    /// In octaves.
    mid_frequency: Smooth,
    high: Smooth,
    bands: [Glide; 3],
    filters: [[Svf; 3]; 2],
}

impl Eq {
    pub fn new(sample_rate: f32) -> Self {
        let smooth = || Smooth::new(sample_rate, 20.0);
        Self {
            sample_rate,
            low: smooth(),
            mid: smooth(),
            mid_frequency: smooth(),
            high: smooth(),
            bands: Default::default(),
            filters: Default::default(),
        }
    }
}

impl Effect for Eq {
    type Settings = EqSettings;

    fn process(&mut self, settings: &EqSettings, frames: &mut [Frame]) {
        self.low.set(settings.low_db);
        self.mid.set(settings.mid_db);
        self.mid_frequency.set(settings.mid_hz.log2());
        self.high.set(settings.high_db);
        let rate = self.sample_rate;
        let count = frames.len();
        let mid_hz = self.mid_frequency.advance(count).exp2();
        let targets = [
            Coefficients::low_shelf(rate, LOW_SHELF_HZ, BUTTERWORTH_Q, self.low.advance(count)),
            Coefficients::bell(rate, mid_hz, MID_Q, self.mid.advance(count)),
            Coefficients::high_shelf(rate, HIGH_SHELF_HZ, BUTTERWORTH_Q, self.high.advance(count)),
        ];

        for (band, target) in self.bands.iter_mut().zip(targets) {
            band.aim(target, count);
        }

        for frame in frames {
            let bands = self.bands.each_mut().map(Glide::next);
            for (sample, filters) in frame.iter_mut().zip(&mut self.filters) {
                for (filter, band) in filters.iter_mut().zip(&bands) {
                    *sample = filter.process(band, *sample);
                }
            }
        }
    }

    fn reset(&mut self) {
        self.low.reset();
        self.mid.reset();
        self.mid_frequency.reset();
        self.high.reset();
        self.bands.iter_mut().for_each(Glide::reset);
        self.filters = Default::default();
    }
}
