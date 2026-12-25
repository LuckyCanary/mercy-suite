//! Andrew Simper's trapezoidal state variable filter: it stays stable while its frequency moves.

use super::flush;

pub const BUTTERWORTH_Q: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// The filter's feedback terms, then how much input, band and low signal its output holds.
#[derive(Clone, Copy, Default)]
pub struct Coefficients([f32; 6]);

impl Coefficients {
    fn new(g: f32, k: f32, [input, band, low]: [f32; 3]) -> Self {
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        Self([a1, a2, g * a2, input, band, low])
    }

    pub fn low_pass(sample_rate: f32, frequency: f32, q: f32) -> Self {
        Self::new(warp(sample_rate, frequency), 1.0 / q, [0.0, 0.0, 1.0])
    }

    pub fn high_pass(sample_rate: f32, frequency: f32, q: f32) -> Self {
        let k = 1.0 / q;
        Self::new(warp(sample_rate, frequency), k, [1.0, -k, -1.0])
    }

    /// Passes its own frequency at full level, and less the further away.
    pub fn band_pass(sample_rate: f32, frequency: f32, q: f32) -> Self {
        let k = 1.0 / q;
        Self::new(warp(sample_rate, frequency), k, [0.0, k, 0.0])
    }

    /// Passes everything at its level, turned in phase around its frequency.
    pub fn all_pass(sample_rate: f32, frequency: f32, q: f32) -> Self {
        let k = 1.0 / q;
        Self::new(warp(sample_rate, frequency), k, [1.0, -2.0 * k, 0.0])
    }

    /// A [`band_pass`](Self::band_pass) that also lets this share of what is below through.
    pub fn band_and_lows(sample_rate: f32, frequency: f32, q: f32, lows: f32) -> Self {
        let k = 1.0 / q;
        Self::new(warp(sample_rate, frequency), k, [0.0, k, lows])
    }

    pub fn bell(sample_rate: f32, frequency: f32, q: f32, db: f32) -> Self {
        let a = 10f32.powf(db / 40.0);
        let k = 1.0 / (q * a);
        Self::new(warp(sample_rate, frequency), k, [1.0, k * (a * a - 1.0), 0.0])
    }

    pub fn low_shelf(sample_rate: f32, frequency: f32, q: f32, db: f32) -> Self {
        let a = 10f32.powf(db / 40.0);
        let k = 1.0 / q;
        let g = warp(sample_rate, frequency) / a.sqrt();
        Self::new(g, k, [1.0, k * (a - 1.0), a * a - 1.0])
    }

    pub fn high_shelf(sample_rate: f32, frequency: f32, q: f32, db: f32) -> Self {
        let a = 10f32.powf(db / 40.0);
        let k = 1.0 / q;
        let g = warp(sample_rate, frequency) * a.sqrt();
        Self::new(g, k, [a * a, k * (1.0 - a) * a, 1.0 - a * a])
    }

    /// How many dB louder or softer it makes a tone.
    pub fn response_db(&self, sample_rate: f32, hz: f32) -> f32 {
        let [a1, a2, _, input, band, low] = self.0;
        let g = a2 / a1;
        let k = (1.0 / a1 - 1.0 - g * g) / g;
        let w = warp(sample_rate, hz) / g;
        let (re, im) = (1.0 - w * w, k * w);
        let passed = (input * re + low).hypot(input * im + band * w);
        super::gain_to_db(passed / re.hypot(im))
    }
}

fn warp(sample_rate: f32, frequency: f32) -> f32 {
    let frequency = frequency.min(0.49 * sample_rate);
    (std::f32::consts::PI * frequency / sample_rate).tan()
}

/// Moves coefficients in a straight line across each run of frames, since steps would be heard.
#[derive(Default)]
pub struct Glide {
    now: Coefficients,
    step: Coefficients,
    target: Option<Coefficients>,
}

impl Glide {
    pub fn aim(&mut self, target: Coefficients, frames: usize) {
        self.now = self.target.unwrap_or(target);
        self.step =
            Coefficients(std::array::from_fn(|i| (target.0[i] - self.now.0[i]) / frames as f32));
        self.target = Some(target);
    }

    pub fn next(&mut self) -> Coefficients {
        for (now, step) in self.now.0.iter_mut().zip(self.step.0) {
            *now += step;
        }
        self.now
    }

    pub fn reset(&mut self) {
        self.target = None;
    }
}

#[derive(Clone, Copy, Default)]
pub struct Svf {
    state: [f32; 2],
}

impl Svf {
    pub fn process(&mut self, c: &Coefficients, input: f32) -> f32 {
        let [a1, a2, a3, input_share, band_share, low_share] = c.0;
        let [s1, s2] = self.state;
        let v3 = input - s2;
        let band = a1 * s1 + a2 * v3;
        let low = s2 + a2 * s1 + a3 * v3;
        self.state = [flush(2.0 * band - s1), flush(2.0 * low - s2)];
        input_share * input + band_share * band + low_share * low
    }
}
