use super::Frame;
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};

#[derive(Clone)]
pub struct EqSettings {
    pub low_db: f32,
    pub low_hz: f32,
    pub mid_db: f32,
    pub mid_hz: f32,
    pub mid_q: f32,
    pub high_db: f32,
    pub high_hz: f32,
}

pub struct Eq {
    sample_rate: f32,
    low: Smooth,
    mid: Smooth,
    high: Smooth,
    mid_q: Smooth,
    /// The frequencies, in octaves.
    low_frequency: Smooth,
    mid_frequency: Smooth,
    high_frequency: Smooth,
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
            high: smooth(),
            mid_q: smooth(),
            low_frequency: smooth(),
            mid_frequency: smooth(),
            high_frequency: smooth(),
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
        self.high.set(settings.high_db);
        self.mid_q.set(settings.mid_q);
        self.low_frequency.set(settings.low_hz.log2());
        self.mid_frequency.set(settings.mid_hz.log2());
        self.high_frequency.set(settings.high_hz.log2());
        let rate = self.sample_rate;
        let count = frames.len();
        let low_hz = self.low_frequency.advance(count).exp2();
        let mid_hz = self.mid_frequency.advance(count).exp2();
        let high_hz = self.high_frequency.advance(count).exp2();
        let targets = [
            Coefficients::low_shelf(rate, low_hz, BUTTERWORTH_Q, self.low.advance(count)),
            Coefficients::bell(rate, mid_hz, self.mid_q.advance(count), self.mid.advance(count)),
            Coefficients::high_shelf(rate, high_hz, BUTTERWORTH_Q, self.high.advance(count)),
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
        for smooth in [
            &mut self.low,
            &mut self.mid,
            &mut self.high,
            &mut self.mid_q,
            &mut self.low_frequency,
            &mut self.mid_frequency,
            &mut self.high_frequency,
        ] {
            smooth.reset();
        }
        self.bands.iter_mut().for_each(Glide::reset);
        self.filters = Default::default();
    }
}
