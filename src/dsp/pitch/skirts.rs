use std::f32::consts::TAU;

use super::super::fft::{Complex, Fft};

/// How many places between two bins the shape is worked out for. Between them it is a line, which
/// is off by less than -65 dB.
const BETWEEN: usize = 32;

/// What a steady wave of size 1 looks like in the spectrum of a windowed frame: a peak whose
/// skirts reach into the bins around it.
pub struct Skirts {
    /// How many bins it is known for on either side.
    reach: usize,
    /// A row for each place between two bins, from one to the next. Each has the bins from `reach`
    /// below to one more above.
    rows: Vec<Complex>,
}

impl Skirts {
    /// `centre` is the moment in the frame at which phases are measured.
    pub fn new(fft: &Fft, window: &[f32], centre: usize, reach: usize) -> Self {
        let size = window.len();
        let mut rows = Vec::with_capacity((BETWEEN + 1) * (2 * reach + 2));
        let mut frame = vec![Complex::ZERO; size];
        for row in 0..=BETWEEN {
            let step = TAU * row as f32 / (BETWEEN * size) as f32;
            for (i, gain) in window.iter().enumerate() {
                let angle = -step * (i as f32 - centre as f32);
                frame[(i + size - centre) % size] = Complex::from_angle(angle).scale(*gain);
            }
            fft.forward(&mut frame);
            rows.extend((0..2 * reach + 2).map(|bin| frame[(size + bin - reach) % size]));
        }
        Self { reach, rows }
    }

    pub fn reach(&self) -> usize {
        self.reach
    }

    /// The two rows around a place between two bins, and how far it is from the first to the
    /// second.
    fn around(&self, place: f32) -> (&[Complex], &[Complex], f32) {
        let width = 2 * self.reach + 2;
        let row = (place * BETWEEN as f32) as usize;
        let row = row.min(BETWEEN - 1);
        let (first, second) = self.rows[row * width..(row + 2) * width].split_at(width);
        (first, second, place * BETWEEN as f32 - row as f32)
    }

    /// The shape at a bin so many bins above the wave, no further than `reach`.
    pub fn at(&self, above: f32) -> Complex {
        let whole = above.floor();
        let (first, second, t) = self.around(above - whole);
        let bin = (whole as isize + self.reach as isize) as usize;
        first[bin].scale(1.0 - t) + second[bin].scale(t)
    }

    /// Adds a wave of this frequency, in bins, to a spectrum that goes up to half the frame size.
    /// The skirts of a low one that reach below zero come back mirrored, as in any real sound.
    pub fn add(&self, spectrum: &mut [Complex], frequency: f32, size: Complex) {
        let above = frequency.ceil();
        let (first, second, t) = self.around(above - frequency);
        let lowest = above as isize - self.reach as isize;
        let shape = first.iter().zip(second).map(|(a, b)| (a.scale(1.0 - t) + b.scale(t)) * size);
        // The lowest and the highest bin have no phase and stay as they are.
        let end = spectrum.len() as isize - 1;
        for (bin, value) in (lowest..).zip(shape) {
            if (1..end).contains(&bin) {
                spectrum[bin as usize] += value;
            } else if (1..end).contains(&-bin) {
                spectrum[-bin as usize] += value.conj();
            }
        }
    }
}
