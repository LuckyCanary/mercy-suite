//! Plays the octaves of a twelve-string's second strings above chords as well as single notes,
//! without delaying the sound: see [`bands`](super::bands).

use super::bands::{BANDS, Filterbank, SILENCE, centre, shares};
use super::lerp;

/// The low four pairs of a twelve-string are an octave apart and the high two in unison. Which
/// string plays can't be told, but low sound comes from low strings: from the first frequency to
/// the second, the octaves get quieter, down to this share.
const OCTAVES_BELOW_HZ: f32 = 220.0;
const UNISONS_ABOVE_HZ: f32 = 700.0;
const LEAST_OCTAVE: f32 = 0.35;
/// A note counts as played while its power is at least this share of the loudest band's (-25 dB).
/// The low notes of a chord can be that much quieter than the high ones.
const PLAYED: f32 = 0.003;
/// Quieter than this (-70 dB) no note can be told from noise.
const HEARD: f32 = 1e-7;
pub struct Doubler {
    bank: Filterbank,
    levels: [f32; BANDS],
}

impl Doubler {
    pub fn new(sample_rate: f32) -> Self {
        let bank = Filterbank::new(sample_rate, 0.0);
        let mut levels = bank.levels(2.0);
        let range = (UNISONS_ABOVE_HZ / OCTAVES_BELOW_HZ).log2();
        for (band, level) in levels.iter_mut().enumerate() {
            let high = ((centre(band) / OCTAVES_BELOW_HZ).log2() / range).clamp(0.0, 1.0);
            *level *= lerp(1.0, LEAST_OCTAVE, high);
        }
        Self { bank, levels }
    }

    pub fn process(&mut self, input: f32) -> f32 {
        let squares = self.bank.hear(input);
        let bands = self.bank.bands();
        let shares = shares(&squares);
        let mut octaves = [0.0; BANDS];
        for (band, octave) in octaves.iter_mut().enumerate() {
            // Squaring doubles the angle, and the size, which is taken out again.
            let doubled = bands.re[band].powi(2) - bands.im[band].powi(2);
            let size = squares[band].sqrt().max(SILENCE);
            *octave = self.levels[band] * shares[band] * doubled / size;
        }
        octaves.iter().sum()
    }

    /// The lowest note, or an overtone of it if that is much louder. Nothing while it is quiet.
    pub fn lowest(&self) -> Option<f32> {
        let last = self.bank.bands();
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

    /// Between blocks: see [`Filterbank::tidy`].
    pub fn tidy(&mut self) {
        self.bank.tidy();
    }

    pub fn reset(&mut self) {
        self.bank.reset();
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::super::fft::Complex;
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
