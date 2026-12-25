use std::sync::LazyLock;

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
fn exact_log_cosh(x: f64) -> f64 {
    x.abs() + (-2.0 * x.abs()).exp().ln_1p() - std::f64::consts::LN_2
}

/// Points of the table for each whole number, and the number it goes up to. Past that the curve is
/// as good as straight.
const DENSITY: usize = 64;
const REACH: usize = 16;

/// [`exact_log_cosh`] and its slope at each point. Working these out for every sample took about a seventh
/// of an amp's time.
static TABLE: LazyLock<Box<[[f64; 2]]>> = LazyLock::new(|| {
    let points = (0..=DENSITY * REACH).map(|index| index as f64 / DENSITY as f64);
    points.map(|x| [exact_log_cosh(x), x.tanh()]).collect()
});

/// Has the table ready, so that the audio thread doesn't have to make it.
pub fn prepare() {
    LazyLock::force(&TABLE);
}

/// Between two points by a cubic that has the right value and slope at both, as [`Curve`] divides by
/// tiny steps, which would make any jump loud.
fn log_cosh(x: f64) -> f64 {
    let x = x.abs();
    let place = x * DENSITY as f64;
    if place.is_nan() || place >= (DENSITY * REACH) as f64 {
        return x - std::f64::consts::LN_2;
    }
    let index = place as usize;
    let t = place - index as f64;
    let [[from, slope], [to, next_slope]] = [TABLE[index], TABLE[index + 1]];
    let (slope, next_slope) = (slope / DENSITY as f64, next_slope / DENSITY as f64);
    let rise = to - from;
    let bend = 3.0 * rise - 2.0 * slope - next_slope;
    let twist = slope + next_slope - 2.0 * rise;
    from + t * (slope + t * (bend + t * twist))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As [`Curve`] did it before there was a table.
    #[derive(Default)]
    struct Exact {
        previous: f64,
        previous_integral: f64,
    }

    impl Exact {
        fn process(&mut self, input: f32, lopsided: f32) -> f32 {
            let (input, lopsided) = (f64::from(input), f64::from(lopsided));
            let squeeze = if input >= 0.0 { 1.0 } else { lopsided };
            let integral = squeeze * squeeze * exact_log_cosh(input / squeeze);
            let step = input - self.previous;
            let output = if step.abs() < 1e-6 {
                let middle = 0.5 * (input + self.previous);
                let squeeze = if middle >= 0.0 { 1.0 } else { lopsided };
                squeeze * (middle / squeeze).tanh()
            } else {
                (integral - self.previous_integral) / step
            };
            (self.previous, self.previous_integral) = (input, integral);
            output as f32
        }
    }

    #[test]
    fn the_table_sounds_like_the_curve_it_stands_for() {
        for gain in [1e-4, 0.01, 0.3, 1.0, 5.0, 40.0, 400.0] {
            for hz in [55.0, 440.0, 7_000.0] {
                for lopsided in [1.0, 0.6, 0.25] {
                    let (mut curve, mut exact) = (Curve::default(), Exact::default());
                    let mut most = 0.0f32;
                    for i in 0..40_000 {
                        let t = i as f32 / 192_000.0;
                        let swell = (t * 9.0).sin();
                        let input = gain * swell * (std::f32::consts::TAU * hz * t).sin();
                        let output = curve.process_lopsided(Shape::Soft, input, lopsided);
                        most = most.max((output - exact.process(input, lopsided)).abs());
                    }
                    // -126 dB below full scale, and less than single precision can tell for soft
                    // ones.
                    assert!(most < 5e-7, "{most} at {gain}, {hz} Hz, {lopsided}");
                }
            }
        }
    }

    #[test]
    fn numbers_that_are_none_stay_so_and_huge_ones_work() {
        assert!(log_cosh(f64::NAN).is_nan());
        assert_eq!(log_cosh(f64::INFINITY), f64::INFINITY);
        for x in [15.999_999, 16.0, 1e6] {
            assert!((log_cosh(x) - exact_log_cosh(x)).abs() < 1e-9 * x, "{x}");
        }
    }
}
