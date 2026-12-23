/// `tanh`, averaged over the straight line from the previous input to the current one. That
/// average holds down the tones above half the sample rate that the curve would otherwise create.
#[derive(Clone, Copy, Default)]
pub struct Curve {
    previous: f64,
    previous_integral: f64,
}

impl Curve {
    pub fn process(&mut self, input: f32) -> f32 {
        self.process_lopsided(input, 1.0)
    }

    /// Below zero the curve is squeezed to clip at `-lopsided` instead of -1, keeping its slope
    /// at zero, so small signals pass the same on both sides.
    pub fn process_lopsided(&mut self, input: f32, lopsided: f32) -> f32 {
        let (input, lopsided) = (f64::from(input), f64::from(lopsided));
        let integral = if input >= 0.0 {
            log_cosh(input)
        } else {
            lopsided * lopsided * log_cosh(input / lopsided)
        };
        let step = input - self.previous;
        let output = if step.abs() < 1e-6 {
            let middle = 0.5 * (input + self.previous);
            if middle >= 0.0 { middle.tanh() } else { lopsided * (middle / lopsided).tanh() }
        } else {
            (integral - self.previous_integral) / step
        };
        (self.previous, self.previous_integral) = (input, integral);
        output as f32
    }
}

/// The integral of `tanh`, written so it doesn't overflow for large inputs.
fn log_cosh(x: f64) -> f64 {
    x.abs() + (-2.0 * x.abs()).exp().ln_1p() - std::f64::consts::LN_2
}
