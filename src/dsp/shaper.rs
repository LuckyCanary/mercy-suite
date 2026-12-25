/// How a stage bends the wave. All of them pass small signals unchanged.
#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    /// `tanh`, rounding off gradually.
    Soft,
    /// Bends sooner than `tanh` and flattens later, as tape does.
    Slow,
    /// Straight up to 1, then flat.
    Hard,
    /// A sine, which turns back down past its peak instead of staying there.
    Fold,
}

impl Shape {
    pub fn at(self, x: f64) -> f64 {
        match self {
            Self::Soft => x.tanh(),
            Self::Slow => x / (1.0 + x * x).sqrt(),
            Self::Hard => x.clamp(-1.0, 1.0),
            Self::Fold => x.sin(),
        }
    }

    fn integral(self, x: f64) -> f64 {
        match self {
            Self::Soft => log_cosh(x),
            Self::Slow => (1.0 + x * x).sqrt() - 1.0,
            Self::Hard if x.abs() <= 1.0 => 0.5 * x * x,
            Self::Hard => x.abs() - 0.5,
            Self::Fold => 1.0 - x.cos(),
        }
    }
}

/// A [`Shape`], averaged over the straight line from the previous input to the current one. That
/// average holds down the tones above half the sample rate that the curve would otherwise create.
#[derive(Clone, Copy, Default)]
pub struct Curve {
    previous: f64,
    previous_integral: f64,
}

impl Curve {
    pub fn process(&mut self, input: f32) -> f32 {
        self.process_lopsided(Shape::Soft, input, 1.0)
    }

    /// Only what the curve adds to the sound. Averaging dulls the highs, and this way the sound
    /// itself is spared that.
    pub fn added(&mut self, shape: Shape, input: f32) -> f32 {
        let middle = 0.5 * (f64::from(input) + self.previous);
        self.process_lopsided(shape, input, 1.0) - middle as f32
    }

    /// Below zero the curve is squeezed to clip at `-lopsided` instead of -1, keeping its slope
    /// at zero, so small signals pass the same on both sides.
    pub fn process_lopsided(&mut self, shape: Shape, input: f32, lopsided: f32) -> f32 {
        let (input, lopsided) = (f64::from(input), f64::from(lopsided));
        let integral = if input >= 0.0 {
            shape.integral(input)
        } else {
            lopsided * lopsided * shape.integral(input / lopsided)
        };
        let step = input - self.previous;
        let output = if step.abs() < 1e-6 {
            let middle = 0.5 * (input + self.previous);
            if middle >= 0.0 { shape.at(middle) } else { lopsided * shape.at(middle / lopsided) }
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
