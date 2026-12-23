/// `tanh`, averaged over the straight line from the previous input to the current one. That
/// average holds down the tones above half the sample rate that the curve would otherwise create.
#[derive(Clone, Copy, Default)]
pub struct Curve {
    previous: f64,
    previous_integral: f64,
}

impl Curve {
    pub fn process(&mut self, input: f32) -> f32 {
        let input = f64::from(input);
        let integral = input.abs() + (-2.0 * input.abs()).exp().ln_1p() - std::f64::consts::LN_2;
        let step = input - self.previous;
        let output = if step.abs() < 1e-6 {
            (0.5 * (input + self.previous)).tanh()
        } else {
            (integral - self.previous_integral) / step
        };
        (self.previous, self.previous_integral) = (input, integral);
        output as f32
    }
}
