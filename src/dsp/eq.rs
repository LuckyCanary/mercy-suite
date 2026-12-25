use std::f32::consts::PI;

use super::Frame;
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};

/// The most 12 dB stages a cut has.
pub const MOST_STAGES: usize = 4;

/// Removes what is beyond a frequency.
#[derive(Clone, Copy)]
pub struct Cut {
    pub on: bool,
    pub hz: f32,
    /// Each cuts 12 dB an octave.
    pub stages: usize,
}

#[derive(Clone, Copy)]
pub struct Bell {
    pub db: f32,
    pub hz: f32,
    pub q: f32,
}

#[derive(Clone)]
pub struct EqSettings {
    pub low_cut: Cut,
    pub low_db: f32,
    pub low_hz: f32,
    pub mids: [Bell; 2],
    pub high_db: f32,
    pub high_hz: f32,
    pub high_cut: Cut,
    /// Of the edge of both cuts, where [`BUTTERWORTH_Q`] is flat.
    pub resonance: f32,
}

impl EqSettings {
    /// How many dB louder or softer it makes a tone.
    pub fn response_db(&self, sample_rate: f32, hz: f32) -> f32 {
        let mut bands = vec![
            Coefficients::low_shelf(sample_rate, self.low_hz, BUTTERWORTH_Q, self.low_db),
            Coefficients::high_shelf(sample_rate, self.high_hz, BUTTERWORTH_Q, self.high_db),
        ];
        bands.extend(self.mids.map(|mid| Coefficients::bell(sample_rate, mid.hz, mid.q, mid.db)));
        for (cut, shape) in [
            (self.low_cut, Coefficients::high_pass as Shape),
            (self.high_cut, Coefficients::low_pass as Shape),
        ] {
            if cut.on {
                let q = |stage| stage_q(stage, cut.stages, self.resonance);
                bands.extend((0..cut.stages).map(|stage| shape(sample_rate, cut.hz, q(stage))));
            }
        }
        bands.iter().map(|band| band.response_db(sample_rate, hz)).sum()
    }
}

type Shape = fn(f32, f32, f32) -> Coefficients;

/// The resonance of one of the stages that together make a Butterworth filter, the flattest there
/// is. The first is the sharpest and takes what is asked for beyond that.
fn stage_q(stage: usize, stages: usize, resonance: f32) -> f32 {
    let q = 0.5 / (PI * (2 * stage + 1) as f32 / (4 * stages) as f32).sin();
    if stage == 0 { q * resonance / BUTTERWORTH_Q } else { q }
}

/// A cut whose stages fade in and out, so that switching or steepening it doesn't click.
struct Slope {
    /// In octaves, so sweeps feel even.
    frequency: Smooth,
    shares: [Smooth; MOST_STAGES],
    qs: [Smooth; MOST_STAGES],
    stages: [Glide; MOST_STAGES],
    filters: [[Svf; 2]; MOST_STAGES],
}

impl Slope {
    fn new(sample_rate: f32) -> Self {
        let smooth = || Smooth::new(sample_rate, 20.0);
        Self {
            frequency: smooth(),
            shares: std::array::from_fn(|_| smooth()),
            qs: std::array::from_fn(|_| smooth()),
            stages: Default::default(),
            filters: Default::default(),
        }
    }

    fn process(
        &mut self,
        cut: Cut,
        shape: Shape,
        sample_rate: f32,
        resonance: f32,
        frames: &mut [Frame],
    ) {
        self.frequency.set(cut.hz.log2());
        let hz = self.frequency.advance(frames.len()).exp2();
        for (index, share) in self.shares.iter_mut().enumerate() {
            let on = cut.on && index < cut.stages;
            share.set(if on { 1.0 } else { 0.0 });
            if !on && share.is_settled() {
                self.qs[index].reset();
                self.stages[index].reset();
                self.filters[index] = Default::default();
                continue;
            }
            // Stages on their way out have no place in the new slope, so they take its last one.
            self.qs[index].set(stage_q(index.min(cut.stages - 1), cut.stages, resonance));
            let q = self.qs[index].advance(frames.len());
            self.stages[index].aim(shape(sample_rate, hz, q), frames.len());
            for frame in frames.iter_mut() {
                let stage = self.stages[index].next();
                let share = share.next();
                for (sample, filter) in frame.iter_mut().zip(&mut self.filters[index]) {
                    *sample += (filter.process(&stage, *sample) - *sample) * share;
                }
            }
        }
    }

    fn reset(&mut self) {
        self.frequency.reset();
        self.shares.iter_mut().chain(&mut self.qs).for_each(Smooth::reset);
        self.stages.iter_mut().for_each(Glide::reset);
        self.filters = Default::default();
    }
}

/// The gain, the frequency in octaves and the Q of a shelf or bell.
struct Band {
    db: Smooth,
    frequency: Smooth,
    q: Smooth,
    glide: Glide,
    filters: [Svf; 2],
}

impl Band {
    fn new(sample_rate: f32) -> Self {
        let smooth = || Smooth::new(sample_rate, 20.0);
        Self {
            db: smooth(),
            frequency: smooth(),
            q: smooth(),
            glide: Glide::default(),
            filters: Default::default(),
        }
    }

    fn process(
        &mut self,
        Bell { db, hz, q }: Bell,
        shape: fn(f32, f32, f32, f32) -> Coefficients,
        sample_rate: f32,
        frames: &mut [Frame],
    ) {
        self.db.set(db);
        self.frequency.set(hz.log2());
        self.q.set(q);
        let count = frames.len();
        let hz = self.frequency.advance(count).exp2();
        let target = shape(sample_rate, hz, self.q.advance(count), self.db.advance(count));
        self.glide.aim(target, count);
        for frame in frames {
            let band = self.glide.next();
            for (sample, filter) in frame.iter_mut().zip(&mut self.filters) {
                *sample = filter.process(&band, *sample);
            }
        }
    }

    fn reset(&mut self) {
        for smooth in [&mut self.db, &mut self.frequency, &mut self.q] {
            smooth.reset();
        }
        self.glide.reset();
        self.filters = Default::default();
    }
}

/// Two shelves and two bells between a low and a high cut.
pub struct Eq {
    sample_rate: f32,
    low_cut: Slope,
    low: Band,
    mids: [Band; 2],
    high: Band,
    high_cut: Slope,
}

impl Eq {
    pub fn new(sample_rate: f32) -> Self {
        let band = || Band::new(sample_rate);
        Self {
            sample_rate,
            low_cut: Slope::new(sample_rate),
            low: band(),
            mids: [band(), band()],
            high: band(),
            high_cut: Slope::new(sample_rate),
        }
    }
}

impl Effect for Eq {
    type Settings = EqSettings;

    fn process(&mut self, settings: &EqSettings, frames: &mut [Frame]) {
        let rate = self.sample_rate;
        let resonance = settings.resonance;
        self.low_cut.process(settings.low_cut, Coefficients::high_pass, rate, resonance, frames);
        let low = Bell { db: settings.low_db, hz: settings.low_hz, q: BUTTERWORTH_Q };
        self.low.process(low, Coefficients::low_shelf, rate, frames);
        for (band, mid) in self.mids.iter_mut().zip(settings.mids) {
            band.process(mid, Coefficients::bell, rate, frames);
        }
        let high = Bell { db: settings.high_db, hz: settings.high_hz, q: BUTTERWORTH_Q };
        self.high.process(high, Coefficients::high_shelf, rate, frames);
        self.high_cut.process(settings.high_cut, Coefficients::low_pass, rate, resonance, frames);
    }

    fn reset(&mut self) {
        self.low_cut.reset();
        self.low.reset();
        self.mids.iter_mut().for_each(Band::reset);
        self.high.reset();
        self.high_cut.reset();
    }
}
