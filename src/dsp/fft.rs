use std::f32::consts::TAU;
use std::ops::{Add, AddAssign, Mul, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Complex {
    pub re: f32,
    pub im: f32,
}

impl Complex {
    pub const ZERO: Self = Self { re: 0.0, im: 0.0 };

    pub const fn new(re: f32, im: f32) -> Self {
        Self { re, im }
    }

    pub fn from_angle(angle: f32) -> Self {
        let (im, re) = angle.sin_cos();
        Self { re, im }
    }

    pub fn conj(self) -> Self {
        Self::new(self.re, -self.im)
    }

    pub fn norm(self) -> f32 {
        self.re.hypot(self.im)
    }

    pub fn arg(self) -> f32 {
        self.im.atan2(self.re)
    }

    /// One divided by it.
    pub fn recip(self) -> Self {
        self.conj().scale(1.0 / (self.re * self.re + self.im * self.im))
    }

    pub fn scale(self, factor: f32) -> Self {
        Self::new(self.re * factor, self.im * factor)
    }
}

impl Add for Complex {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self::new(self.re + other.re, self.im + other.im)
    }
}

impl AddAssign for Complex {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl Sub for Complex {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self::new(self.re - other.re, self.im - other.im)
    }
}

impl Mul for Complex {
    type Output = Self;
    fn mul(self, other: Self) -> Self {
        Self::new(self.re * other.re - self.im * other.im, self.re * other.im + self.im * other.re)
    }
}

/// An in-place radix-2 transform of one power-of-two size. Only construction allocates.
pub struct Fft {
    /// e^(-i 2pi k / size) for the first half of the circle.
    twiddles: Vec<Complex>,
    reversed: Vec<usize>,
}

impl Fft {
    pub fn new(size: usize) -> Self {
        assert!(size.is_power_of_two() && size >= 2);
        let bits = size.trailing_zeros();
        Self {
            twiddles: (0..size / 2)
                .map(|k| Complex::from_angle(-TAU * k as f32 / size as f32))
                .collect(),
            reversed: (0..size).map(|i| i.reverse_bits() >> (usize::BITS - bits)).collect(),
        }
    }

    pub fn forward(&self, data: &mut [Complex]) {
        self.transform(data, false);
    }

    /// Not scaled: the result is `size` times the original.
    pub fn inverse(&self, data: &mut [Complex]) {
        self.transform(data, true);
    }

    fn transform(&self, data: &mut [Complex], inverse: bool) {
        let size = self.reversed.len();
        assert_eq!(data.len(), size);
        for (i, &j) in self.reversed.iter().enumerate() {
            if j > i {
                data.swap(i, j);
            }
        }
        let mut half = 1;
        while half < size {
            let step = size / (2 * half);
            for start in (0..size).step_by(2 * half) {
                for k in 0..half {
                    let twiddle = self.twiddles[k * step];
                    let twiddle = if inverse { twiddle.conj() } else { twiddle };
                    let a = data[start + k];
                    let b = data[start + k + half] * twiddle;
                    data[start + k] = a + b;
                    data[start + k + half] = a - b;
                }
            }
            half *= 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_definition_and_inverts() {
        let size = 16;
        let input: Vec<Complex> = (0..size)
            .map(|i| Complex::new((i as f32 * 0.7).sin(), (i as f32 * 0.3).cos()))
            .collect();
        let mut data = input.clone();
        let fft = Fft::new(size);
        fft.forward(&mut data);
        for (k, value) in data.iter().enumerate() {
            let expected = input.iter().enumerate().fold(Complex::ZERO, |sum, (n, x)| {
                sum + *x * Complex::from_angle(-TAU * (k * n) as f32 / size as f32)
            });
            assert!((*value - expected).norm() < 1e-4, "bin {k}");
        }
        fft.inverse(&mut data);
        for (value, original) in data.iter().zip(&input) {
            assert!((value.scale(1.0 / size as f32) - *original).norm() < 1e-5);
        }
    }
}
