//! Plays an octave above chords as well as single notes, without delaying the sound. It is taken
//! apart into narrow bands, each of which holds little more than one harmonic, and turning a band's
//! wave twice as fast plays it an octave up. Nothing has to find a pitch or splice anything.

use std::f32::consts::TAU;

use super::fft::Complex;
use super::lerp;

const BANDS: usize = 96;
const LOWEST_HZ: f32 = 30.0;
/// Bands lie this far apart, in widths of the ear's own (ERB).
const SPACING: f32 = 0.25;
/// How wide each is, in the same. Narrower ones keep chords cleaner but answer later.
const WIDTH: f32 = 0.2;
/// The low four pairs of a twelve-string are an octave apart and the high two in unison. Which
/// string plays can't be told, but low sound comes from low strings: from the first frequency to
/// the second, the octaves get quieter, down to this share.
const OCTAVES_BELOW_HZ: f32 = 220.0;
const UNISONS_ABOVE_HZ: f32 = 700.0;
const LEAST_OCTAVE: f32 = 0.35;
/// A band between two notes holds some of both and would play a note between their octaves, so it
/// yields to a stronger one this many bands away.
const NEIGHBOUR: usize = 2;
/// A note counts as played while its power is at least this share of the loudest band's (-25 dB).
/// The low notes of a chord can be that much quieter than the high ones.
const PLAYED: f32 = 0.003;
/// Quieter than this (-70 dB) no note can be told from noise.
const HEARD: f32 = 1e-7;
/// Smaller than this is silence.
const SILENCE: f32 = 1e-12;

/// Numbers with a real and an imaginary part for every band, apart so that they are worked on
/// several at a time.
#[derive(Clone, Copy)]
struct Bands {
    re: [f32; BANDS],
    im: [f32; BANDS],
}

impl Bands {
    const ZERO: Self = Self { re: [0.0; BANDS], im: [0.0; BANDS] };
}

pub struct Doubler {
    /// Each band's filter turns by this every sample, and lets in this much.
    poles: Bands,
    inputs: [f32; BANDS],
    /// Two filters in a row.
    stages: [Bands; 2],
    levels: [f32; BANDS],
}

/// The middle of a band, by the ear's own scale.
fn centre(band: usize) -> f32 {
    let lowest = 21.4 * (1.0 + 0.004_37 * LOWEST_HZ).log10();
    (10f32.powf((lowest + SPACING * band as f32) / 21.4) - 1.0) / 0.004_37
}

fn width(hz: f32) -> f32 {
    WIDTH * 24.7 * (1.0 + 0.004_37 * hz)
}

/// How much of each band is heard beside its neighbours, given the squares of their sizes.
fn shares(squares: &[f32; BANDS]) -> [f32; BANDS] {
    let mut shares = [1.0; BANDS];
    for band in NEIGHBOUR..BANDS - NEIGHBOUR {
        let strongest = squares[band - NEIGHBOUR].max(squares[band + NEIGHBOUR]);
        shares[band] = squares[band] / strongest.max(squares[band]).max(SILENCE * SILENCE);
    }
    shares
}

impl Doubler {
    pub fn new(sample_rate: f32) -> Self {
        let keeps: [f32; BANDS] =
            std::array::from_fn(|band| (-TAU * width(centre(band)) / sample_rate).exp());
        // What all bands together make of a tone, which the levels undo. A band holds half of it,
        // as the other half turns the other way.
        let whole = |tone: f32| {
            let answers: [(f32, f32); BANDS] = std::array::from_fn(|band| {
                let apart = TAU * (centre(band) - tone) / sample_rate;
                let (re, im) = (1.0 - keeps[band] * apart.cos(), -keeps[band] * apart.sin());
                (0.5 * ((1.0 - keeps[band]) / re.hypot(im)).powi(2), -2.0 * im.atan2(re))
            });
            let shares = shares(&answers.map(|(size, _)| size * size));
            let sum =
                answers.iter().zip(shares).fold(Complex::ZERO, |sum, ((size, angle), share)| {
                    sum + Complex::from_angle(2.0 * angle).scale(share * size)
                });
            sum.norm()
        };
        let range = (UNISONS_ABOVE_HZ / OCTAVES_BELOW_HZ).log2();
        let poles: [Complex; BANDS] = std::array::from_fn(|band| {
            Complex::from_angle(TAU * centre(band) / sample_rate).scale(keeps[band])
        });
        Self {
            poles: Bands { re: poles.map(|x| x.re), im: poles.map(|x| x.im) },
            inputs: keeps.map(|keep| 1.0 - keep),
            stages: [Bands::ZERO; 2],
            levels: std::array::from_fn(|band| {
                let high = ((centre(band) / OCTAVES_BELOW_HZ).log2() / range).clamp(0.0, 1.0);
                let tones = [centre(band), 0.5 * (centre(band) + centre(band + 1))];
                lerp(1.0, LEAST_OCTAVE, high) / (0.5 * tones.map(whole).iter().sum::<f32>())
            }),
        }
    }

    pub fn process(&mut self, input: f32) -> f32 {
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
        let shares = shares(&squares);
        let mut octaves = [0.0; BANDS];
        for (band, octave) in octaves.iter_mut().enumerate() {
            // Squaring doubles the angle, and the size, which is taken out again.
            let doubled = second.re[band].powi(2) - second.im[band].powi(2);
            let size = squares[band].sqrt().max(SILENCE);
            *octave = self.levels[band] * shares[band] * doubled / size;
        }
        octaves.iter().sum()
    }

    /// The lowest note, or an overtone of it if that is much louder. Nothing while it is quiet.
    pub fn lowest(&self) -> Option<f32> {
        let last = &self.stages[1];
        // A band holds half of a wave's size, so a quarter of its square.
        let power = |band: usize| 4.0 * (last.re[band].powi(2) + last.im[band].powi(2));
        let powers: [f32; BANDS] = std::array::from_fn(power);
        let loudest = powers.iter().copied().fold(0.0, f32::max);
        if loudest < HEARD {
            return None;
        }
        // The bands around a note hear it too, so only the tops count.
        let top = (1..BANDS - 1).find(|&band| {
            let [below, here, above] = [band - 1, band, band + 1].map(|band| powers[band]);
            here >= PLAYED * loudest && here >= below && here > above
        })?;
        // Between bands, where the note is shows in how loud they are beside each other.
        let around = top - 1..=top + 1;
        let whole: f32 = around.clone().map(|band| powers[band]).sum();
        Some(around.map(|band| centre(band) * powers[band]).sum::<f32>() / whole)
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

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    /// The octaves of these tones once they have settled.
    fn play(tones: &[f32]) -> Vec<f32> {
        let mut doubler = Doubler::new(RATE);
        let sound = (0..RATE as usize * 3 / 2).map(|i| {
            if i % 32 == 0 {
                doubler.tidy();
            }
            let turns = tones.iter().map(|hz| (TAU * (hz * i as f32 / RATE).fract()).sin());
            doubler.process(turns.sum())
        });
        sound.skip(RATE as usize / 2).collect()
    }

    fn level(sound: &[f32], hz: f32) -> f32 {
        let sum = sound.iter().enumerate().fold(Complex::ZERO, |sum, (i, x)| {
            let turns = (f64::from(hz) * i as f64 / f64::from(RATE)).fract() as f32;
            let window = (0.5 * TAU * i as f32 / sound.len() as f32).sin().powi(2);
            sum + Complex::from_angle(-TAU * turns).scale(window * x)
        });
        20.0 * (4.0 * sum.norm() / sound.len() as f32).max(1e-9).log10()
    }

    #[test]
    fn low_notes_get_a_louder_octave_than_high_ones() {
        for hz in [82.0, 98.0, 147.0, 196.0] {
            let octave = level(&play(&[hz]), 2.0 * hz);
            assert!(octave.abs() < 3.0, "{hz} Hz: octave at {octave} dB");
        }
        for hz in [740.0, 988.0, 1_319.0] {
            let octave = level(&play(&[hz]), 2.0 * hz);
            assert!((-12.0..-6.0).contains(&octave), "{hz} Hz: octave at {octave} dB");
        }
    }

    #[test]
    fn the_lowest_note_is_found() {
        let lowest = |tones: &[(f32, f32)]| {
            let mut doubler = Doubler::new(RATE);
            for i in 0..RATE as usize / 2 {
                let turns = |hz: f32| (TAU * (hz * i as f32 / RATE).fract()).sin();
                doubler.process(tones.iter().map(|(hz, level)| level * turns(*hz)).sum());
            }
            doubler.lowest()
        };
        for hz in [82.4, 110.0, 146.8, 196.0, 246.9, 329.6, 659.3] {
            let found = lowest(&[(hz, 0.1), (2.0 * hz, 0.1), (3.0 * hz, 0.05)]).unwrap();
            assert!((found / hz - 1.0).abs() < 0.03, "{found} Hz for {hz} Hz");
        }
        let chord = lowest(&[(98.0, 0.05), (246.9, 0.1), (392.0, 0.1)]).unwrap();
        assert!((chord - 98.0).abs() < 3.0, "{chord} Hz");
        let faded = lowest(&[(98.0, 0.002), (329.6, 0.1)]).unwrap();
        assert!(faded > 300.0, "{faded} Hz while a low note has almost faded");
        assert_eq!(lowest(&[(196.0, 1e-5)]), None);
    }

    #[test]
    fn chords_keep_their_notes_apart() {
        // A G major chord, whose notes would make others between their octaves if they mixed.
        let chord = [98.0, 146.8, 196.0, 247.0];
        let octaves = play(&chord);
        let quietest = chord.map(|hz| level(&octaves, 2.0 * hz)).into_iter().fold(0.0, f32::min);
        for pair in chord.windows(2) {
            let between = level(&octaves, pair[0] + pair[1]);
            assert!(between < quietest - 12.0, "{between} dB between {pair:?}, {quietest} dB");
        }
    }
}
