//! Makes recorded speaker responses fit to be played: at the right rate, starting at once and all
//! about as loud as the built-in cabinets.

use super::Frame;
use super::convolver::Convolver;
use super::fft::{Complex, Fft};
use super::resample::resample_response;

/// Sound from a file.
pub struct Audio {
    pub sample_rate: f32,
    pub frames: Vec<Frame>,
}

/// More is the sound of a room rather than a speaker, and costs more to play.
const LONGEST_SECONDS: f32 = 0.5;
/// Of a response that is cut off there.
const FADE_SECONDS: f32 = 0.05;
/// Below this share of the peak, what comes before the sound counts as silence, and what comes
/// after it isn't worth playing.
const SILENCE_BEFORE: f32 = 0.01;
const SILENCE_AFTER: f32 = 0.000_1;
/// Where the loudness is measured, with every octave counting alike, as in most playing.
const BAND: std::ops::Range<f32> = 80.0..5_000.0;
/// The loudness of the default built-in cabinet measured the same way.
const LOUDNESS: f32 = 1.162;
/// No frequency gets louder than this, however little a response has in that band.
const MOST_GAIN: f32 = 16.0;

pub fn convolver(audio: &Audio, sample_rate: f32) -> Result<Convolver, String> {
    prepare(audio, sample_rate)
        .map(|response| Convolver::new(&response))
        .ok_or_else(|| "a silent recording".to_owned())
}

/// None for silence.
fn prepare(audio: &Audio, sample_rate: f32) -> Option<Vec<Frame>> {
    let size = |frame: &Frame| frame[0].abs().max(frame[1].abs());
    let peak = audio.frames.iter().map(size).fold(0.0, f32::max);
    if peak < 1e-9 {
        return None;
    }
    // Both sides together, since the time between them belongs to the sound.
    let start = audio.frames.iter().position(|frame| size(frame) >= SILENCE_BEFORE * peak)?;
    let end = audio.frames.iter().rposition(|frame| size(frame) >= SILENCE_AFTER * peak)? + 1;
    let longest = (LONGEST_SECONDS * audio.sample_rate) as usize;
    let mut response: Vec<Frame> = audio.frames[start..end.min(start + longest)]
        .iter()
        .map(|frame| frame.map(|sample| sample / peak))
        .collect();
    if end > start + longest {
        let fade = (FADE_SECONDS * audio.sample_rate) as usize;
        for (left, frame) in response.iter_mut().rev().take(fade).enumerate() {
            *frame = frame.map(|sample| sample * left as f32 / fade as f32);
        }
    }
    if audio.sample_rate != sample_rate {
        response =
            resample_response(&response, f64::from(audio.sample_rate), f64::from(sample_rate));
    }
    let (loudness, loudest) = measure(&response, sample_rate);
    let gain = (LOUDNESS / loudness).min(MOST_GAIN / loudest);
    for sample in response.iter_mut().flatten() {
        *sample *= gain;
    }
    Some(response)
}

/// The average gain in [`BAND`] over both sides, and the most either has at any frequency.
fn measure(response: &[Frame], sample_rate: f32) -> (f32, f32) {
    let size = response.len().next_power_of_two().max((0.2 * sample_rate) as usize);
    let size = size.next_power_of_two();
    let mut spectrum: Vec<Complex> =
        response.iter().map(|[left, right]| Complex::new(*left, *right)).collect();
    spectrum.resize(size, Complex::ZERO);
    Fft::new(size).forward(&mut spectrum);
    let (mut power, mut total, mut most) = (0.0, 0.0, 0.0f32);
    for bin in 1..size / 2 {
        let (up, down) = (spectrum[bin], spectrum[size - bin].conj());
        let [left, right] = [up + down, up - down].map(|side| 0.5 * side.norm());
        most = most.max(left).max(right);
        if BAND.contains(&(bin as f32 * sample_rate / size as f32)) {
            power += 0.5 * (left * left + right * right) / bin as f32;
            total += 1.0 / bin as f32;
        }
    }
    ((power / total).sqrt(), most.max(1e-9))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::BLOCK;
    use crate::dsp::cabinet::{Cabinet, CabinetKind, Mic, MicKind};

    /// A decaying tone that sets in within a few samples, the way a speaker rings.
    fn ring(rate: f32, hz: f32, silence: usize) -> Audio {
        let mut frames = vec![[0.0; 2]; silence];
        frames.extend((0..(0.1 * rate) as usize).map(|i| {
            let t = i as f32 / rate;
            let swing = (-200.0 * t).exp() * (std::f32::consts::TAU * hz * t).cos();
            [swing * (1.0 - (-t / 0.000_04).exp()).powi(3); 2]
        }));
        Audio { sample_rate: rate, frames }
    }

    fn gain_at(response: &[Frame], rate: f32, hz: f32) -> f32 {
        let sum = response.iter().enumerate().fold(Complex::ZERO, |sum, (i, frame)| {
            let turns = (f64::from(hz) * i as f64 / f64::from(rate)).fract() as f32;
            sum + Complex::from_angle(-std::f32::consts::TAU * turns).scale(frame[0])
        });
        20.0 * sum.norm().log10()
    }

    #[test]
    fn a_response_sounds_the_same_at_every_rate() {
        for from in [44_100.0, 48_000.0, 96_000.0] {
            let audio = ring(from, 700.0, 500);
            let plain = prepare(&audio, from).unwrap();
            for to in [44_100.0, 48_000.0, 88_200.0, 192_000.0] {
                let moved = prepare(&audio, to).unwrap();
                assert!((moved.len() as f32 / to - plain.len() as f32 / from).abs() < 1e-3);
                for hz in [100.0, 700.0, 3_000.0, 10_000.0] {
                    let change = gain_at(&moved, to, hz) - gain_at(&plain, from, hz);
                    assert!(change.abs() < 0.5, "{from} to {to}: {change} dB at {hz} Hz");
                }
            }
        }
    }

    #[test]
    fn responses_start_at_once_and_are_as_loud_as_the_built_in_cabinet() {
        for (hz, level) in [(150.0, 1.0), (1_000.0, 0.01), (3_000.0, 30.0)] {
            let mut audio = ring(48_000.0, hz, 3_000);
            for (index, sample) in audio.frames.iter_mut().flatten().enumerate() {
                // With some hiss before it starts.
                *sample = level * (*sample + if index % 3 == 0 { 0.003 } else { -0.002 });
            }
            let response = prepare(&audio, 48_000.0).unwrap();
            let peak = response.iter().map(|frame| frame[0].abs()).fold(0.0, f32::max);
            let start = response.iter().position(|frame| frame[0].abs() > 0.2 * peak);
            assert!(start < Some(5), "{hz} Hz starts at {start:?}");
            let loudness = measure(&response, 48_000.0).0;
            assert!((loudness / LOUDNESS - 1.0).abs() < 0.01, "{loudness} at {hz} Hz");
        }
        use CabinetKind::{American, Bass, British, Combo};
        let play = |cabinet: CabinetKind, kind: MicKind, distance: f32| {
            let mut built_in = vec![[0.0; 2]; 8_192];
            built_in[0] = [1.0; 2];
            let mics = (Mic { kind, place: 0.5, distance }, None);
            let mut playing = Cabinet::new(48_000.0);
            for frames in built_in.chunks_mut(BLOCK) {
                playing.shape_built_in(cabinet, 0.0, mics, 0.0, frames);
            }
            measure(&built_in, 48_000.0).0 / LOUDNESS
        };
        let mics = [MicKind::Dynamic, MicKind::Ribbon, MicKind::Condenser, MicKind::Room]
            .map(|kind| [0.0, 0.5, 1.0].map(|distance| play(British, kind, distance)));
        println!("{mics:?}");
        assert!(mics.iter().flatten().all(|share| (share - 1.0).abs() < 0.06), "{mics:?}");
        let loudness =
            [Combo, British, American, Bass].map(|kind| play(kind, MicKind::Dynamic, 0.0));
        assert!(loudness.iter().all(|share| (share - 1.0).abs() < 0.02), "{loudness:?}");
    }

    #[test]
    fn odd_responses_stay_within_bounds() {
        let audio = |frames| Audio { sample_rate: 48_000.0, frames };
        assert!(prepare(&audio(Vec::new()), 48_000.0).is_none());
        assert!(prepare(&audio(vec![[0.0; 2]; 100]), 48_000.0).is_none());
        // One sample, nothing but highs, nothing but a constant, and far too long.
        let highs = (0..64).map(|i| [if i % 2 == 0 { 1.0 } else { -1.0 }; 2]).collect();
        for frames in [vec![[1e30, 0.0]], highs, vec![[1.0; 2]; 48], vec![[0.1; 2]; 500_000]] {
            let response = prepare(&audio(frames), 44_100.0).unwrap();
            assert!(response.len() <= 22_050 && response.iter().flatten().all(|x| x.is_finite()));
            assert!(measure(&response, 44_100.0).1 <= 1.01 * MOST_GAIN);
        }
    }
}
