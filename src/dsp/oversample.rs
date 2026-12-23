//! Doubles and halves the sample rate with polyphase allpass filters, after Laurent de Soras's HIIR.

use std::f64::consts::PI;

use super::flush;

/// Coefficients of a half-band filter whose transition is `transition` wide, as a share of the
/// higher sample rate.
fn design<const N: usize>(transition: f64) -> [f32; N] {
    let k = ((1.0 - 2.0 * transition) * PI / 4.0).tan().powi(2);
    let root = (1.0 - k * k).powf(0.25);
    let e = 0.5 * (1.0 - root) / (1.0 + root);
    let e4 = e.powi(4);
    let q = e * (1.0 + e4 * (2.0 + e4 * (15.0 + 150.0 * e4)));
    let order = (2 * N + 1) as f64;

    std::array::from_fn(|index| {
        let c = (index + 1) as f64;
        let sign = |i: i32| if i % 2 == 0 { 1.0 } else { -1.0 };
        let top: f64 = (0..8)
            .map(|i| sign(i) * q.powi(i * (i + 1)) * (f64::from(2 * i + 1) * c * PI / order).sin())
            .sum();
        let bottom: f64 = (1..8)
            .map(|i| sign(i) * q.powi(i * i) * (f64::from(2 * i) * c * PI / order).cos())
            .sum();
        let w = (top * q.powf(0.25) / (bottom + 0.5)).powi(2);
        let x = ((1.0 - w * k) * (1.0 - w / k)).sqrt() / (1.0 + w);
        ((1.0 - x) / (1.0 + x)) as f32
    })
}

/// Two allpass branches that together form the half-band filter.
#[derive(Clone)]
struct Branches<const N: usize> {
    coefficients: [f32; N],
    inputs: [f32; N],
    outputs: [f32; N],
}

impl<const N: usize> Branches<N> {
    fn process(&mut self, mut pair: [f32; 2]) -> [f32; 2] {
        for i in 0..N {
            let input = pair[i % 2];
            let output = (input - self.outputs[i]) * self.coefficients[i] + self.inputs[i];
            self.inputs[i] = input;
            self.outputs[i] = flush(output);
            pair[i % 2] = output;
        }
        pair
    }
}

#[derive(Clone)]
struct Oversampler<const N: usize> {
    up: Branches<N>,
    down: Branches<N>,
}

impl<const N: usize> Oversampler<N> {
    fn new(transition: f64) -> Self {
        let branches =
            Branches { coefficients: design(transition), inputs: [0.0; N], outputs: [0.0; N] };
        Self { up: branches.clone(), down: branches }
    }

    fn up(&mut self, sample: f32) -> [f32; 2] {
        self.up.process([sample; 2])
    }

    fn down(&mut self, [first, second]: [f32; 2]) -> f32 {
        let [a, b] = self.down.process([second, first]);
        0.5 * (a + b)
    }

    fn reset(&mut self) {
        for branches in [&mut self.up, &mut self.down] {
            branches.inputs = [0.0; N];
            branches.outputs = [0.0; N];
        }
    }
}

/// Runs a function at four times the sample rate, in two doublings.
#[derive(Clone)]
pub struct Times4 {
    outer: Oversampler<10>,
    inner: Oversampler<4>,
}

impl Times4 {
    pub fn new(sample_rate: f32) -> Self {
        // Only what lies above 20 kHz may be lost, which leaves the first doubling a narrow gap.
        let transition = f64::from((0.5 * sample_rate - 20_000.0) / (2.0 * sample_rate));
        Self {
            outer: Oversampler::new(transition.clamp(0.01, 0.12)),
            inner: Oversampler::new(0.12),
        }
    }

    pub fn process(&mut self, sample: f32, mut function: impl FnMut(f32) -> f32) -> f32 {
        let doubled = self.outer.up(sample).map(|sample| {
            let quadrupled = self.inner.up(sample).map(&mut function);
            self.inner.down(quadrupled)
        });
        self.outer.down(doubled)
    }

    pub fn reset(&mut self) {
        self.outer.reset();
        self.inner.reset();
    }
}
