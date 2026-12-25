//! Takes sound apart into narrow bands, each of which holds little more than one harmonic. Turning
//! a band's wave faster or slower moves it by octaves: nothing has to find a pitch or splice
//! anything, so chords work as well as single notes.

use std::f32::consts::TAU;

use super::fft::Complex;

pub const BANDS: usize = 96;
const LOWEST_HZ: f32 = 30.0;
/// Bands lie this far apart, in widths of the ear's own (ERB).
const SPACING: f32 = 0.25;
/// How wide each is, in the same. Narrower ones keep chords cleaner but answer later.
const WIDTH: f32 = 0.2;
/// A band between two notes holds some of both and would play a note between their octaves, so it
/// yields to a stronger one this many bands away.
const NEIGHBOUR: usize = 2;
/// Smaller than this is silence.
pub const SILENCE: f32 = 1e-12;

/// Numbers with a real and an imaginary part for every band, apart so that they are worked on
/// several at a time.
#[derive(Clone, Copy)]
pub struct Bands {
    pub re: [f32; BANDS],
    pub im: [f32; BANDS],
}

impl Bands {
    pub const ZERO: Self = Self { re: [0.0; BANDS], im: [0.0; BANDS] };
}

pub struct Filterbank {
    sample_rate: f32,
    /// Each band's filter turns by this every sample, and lets in this much.
    poles: Bands,
    inputs: [f32; BANDS],
    /// Two filters in a row.
    stages: [Bands; 2],
}

/// The middle of a band, by the ear's own scale.
pub fn centre(band: usize) -> f32 {
    let lowest = 21.4 * (1.0 + 0.004_37 * LOWEST_HZ).log10();
    (10f32.powf((lowest + SPACING * band as f32) / 21.4) - 1.0) / 0.004_37
}

fn width(hz: f32) -> f32 {
    WIDTH * 24.7 * (1.0 + 0.004_37 * hz)
}

/// How much of each band is heard beside its neighbours, given the squares of their sizes.
pub fn shares(squares: &[f32; BANDS]) -> [f32; BANDS] {
    let mut shares = [1.0; BANDS];
    for band in NEIGHBOUR..BANDS - NEIGHBOUR {
        let strongest = squares[band - NEIGHBOUR].max(squares[band + NEIGHBOUR]);
        shares[band] = squares[band] / strongest.max(squares[band]).max(SILENCE * SILENCE);
    }
    shares
}

impl Filterbank {
    /// With bands no narrower than `narrowest_hz`. Wider ones answer sooner.
    pub fn new(sample_rate: f32, narrowest_hz: f32) -> Self {
        let keeps: [f32; BANDS] = std::array::from_fn(|band| {
            (-TAU * width(centre(band)).max(narrowest_hz) / sample_rate).exp()
        });
        let poles: [Complex; BANDS] = std::array::from_fn(|band| {
            Complex::from_angle(TAU * centre(band) / sample_rate).scale(keeps[band])
        });
        Self {
            sample_rate,
            poles: Bands { re: poles.map(|x| x.re), im: poles.map(|x| x.im) },
            inputs: keeps.map(|keep| 1.0 - keep),
            stages: [Bands::ZERO; 2],
        }
    }

    /// The gain that undoes, around each band, how loud all bands together make a tone once their
    /// waves turn `turns` times as fast. A band holds half of the tone, as the other half turns the
    /// other way.
    pub fn levels(&self, turns: f32) -> [f32; BANDS] {
        let whole = |tone: f32| {
            let answers: [(f32, f32); BANDS] = std::array::from_fn(|band| {
                let apart = TAU * (centre(band) - tone) / self.sample_rate;
                let input = self.inputs[band];
                let keep = 1.0 - input;
                let (re, im) = (1.0 - keep * apart.cos(), -keep * apart.sin());
                (0.5 * (input / re.hypot(im)).powi(2), -2.0 * im.atan2(re))
            });
            let shares = shares(&answers.map(|(size, _)| size * size));
            let sum =
                answers.iter().zip(shares).fold(Complex::ZERO, |sum, ((size, angle), share)| {
                    sum + Complex::from_angle(turns * angle).scale(share * size)
                });
            sum.norm()
        };
        std::array::from_fn(|band| {
            let tones = [centre(band), 0.5 * (centre(band) + centre(band + 1))];
            1.0 / (0.5 * tones.map(whole).iter().sum::<f32>())
        })
    }

    /// Takes in a sample. Returns the squares of the sizes of what [`bands`](Self::bands) then holds.
    pub fn hear(&mut self, input: f32) -> [f32; BANDS] {
        let mut squares = [0.0; BANDS];
        let [first, second] = &mut self.stages;
        for (band, square) in squares.iter_mut().enumerate() {
            let (pole_re, pole_im) = (self.poles.re[band], self.poles.im[band]);
            let share = self.inputs[band];
            let advance = |re: &mut f32, im: &mut f32, in_re: f32, in_im: f32| {
                let (old_re, old_im) = (*re, *im);
                *re = share * in_re + pole_re * old_re - pole_im * old_im;
                *im = share * in_im + pole_re * old_im + pole_im * old_re;
            };
            advance(&mut first.re[band], &mut first.im[band], input, 0.0);
            let (re, im) = (first.re[band], first.im[band]);
            advance(&mut second.re[band], &mut second.im[band], re, im);
            *square = second.re[band].powi(2) + second.im[band].powi(2);
        }
        squares
    }

    pub fn bands(&self) -> &Bands {
        &self.stages[1]
    }

    /// Between blocks: keeps what is too small to hear from slowing the processor down.
    pub fn tidy(&mut self) {
        for stage in &mut self.stages {
            for value in stage.re.iter_mut().chain(&mut stage.im) {
                *value = if value.abs() < SILENCE { 0.0 } else { *value };
            }
        }
    }

    pub fn reset(&mut self) {
        self.stages = [Bands::ZERO; 2];
    }
}
