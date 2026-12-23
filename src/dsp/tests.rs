//! Measures what each effect does to sound against what its knobs promise.

use std::f32::consts::TAU;

use nice_plug::prelude::Params;

use super::chain::{Chain, Levels, Settings};
use super::*;
use crate::params::EightfoldParams;

const RATE: f32 = 48_000.0;

/// The plugin's defaults with every effect off.
fn all_off() -> Settings {
    let mut settings = EightfoldParams::default().settings(120.0);
    settings.delay.0 = false;
    settings.reverb.0 = false;
    settings
}

fn run_stereo(settings: &Settings, mut left: Vec<f32>, mut right: Vec<f32>) -> [Vec<f32>; 2] {
    Chain::new(RATE).process(settings, &mut left, &mut right);
    [left, right]
}

fn run(settings: &Settings, input: Vec<f32>) -> Vec<f32> {
    let [left, _] = run_stereo(settings, input.clone(), input);
    left
}

fn latency() -> usize {
    Chain::new(RATE).latency()
}

fn impulse(seconds: f32) -> Vec<f32> {
    let mut samples = vec![0.0; (seconds * RATE) as usize];
    samples[0] = 1.0;
    samples
}

fn sine(hz: f32, seconds: f32) -> Vec<f32> {
    let phase = |i: usize| (i as f64 * f64::from(hz) / f64::from(RATE)).fract() as f32;
    (0..(seconds * RATE) as usize).map(|i| (phase(i) * TAU).sin()).collect()
}

/// Repeatable white noise between -1 and 1.
fn noise(seed: u32, samples: usize) -> Vec<f32> {
    let mut state = seed;
    let next = |_| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    (0..samples).map(next).collect()
}

fn power_db(samples: &[f32]) -> f32 {
    10.0 * (samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32).max(1e-20).log10()
}

/// Level of one frequency in the last half second, where a full-scale sine is 0 dB.
fn tone_db(samples: &[f32], hz: f32) -> f32 {
    let tail = &samples[samples.len() - RATE as usize / 2..];
    let (mut re, mut im, mut total) = (0.0f64, 0.0f64, 0.0f64);
    for (i, sample) in tail.iter().enumerate() {
        let share = i as f64 / tail.len() as f64;
        let window = 0.5 - 0.5 * (share * std::f64::consts::TAU).cos();
        let angle = std::f64::consts::TAU * f64::from(hz) * i as f64 / f64::from(RATE);
        re += f64::from(*sample) * window * angle.cos();
        im += f64::from(*sample) * window * angle.sin();
        total += window;
    }
    (20.0 * (2.0 * re.hypot(im) / total).max(1e-9).log10()) as f32
}

fn assert_near(actual: f32, expected: f32, tolerance: f32, what: &str) {
    assert!((actual - expected).abs() <= tolerance, "{what}: {actual}, expected {expected}");
}

#[test]
fn off_and_bypassed_only_delay_the_sound() {
    let input = noise(1, 10_000);
    let mut bypassed = EightfoldParams::default().settings(120.0);
    bypassed.bypass = true;
    for settings in [all_off(), bypassed] {
        let output = run(&settings, input.clone());
        assert_eq!(output[latency()..], input[..input.len() - latency()]);
    }
}

#[test]
fn filter_and_eq_change_the_promised_frequencies() {
    let mut settings = all_off();
    settings.filter =
        (true, FilterSettings { low_cut: 200.0, high_cut: 5_000.0, resonance: svf::BUTTERWORTH_Q });
    assert_near(tone_db(&run(&settings, sine(200.0, 1.0)), 200.0), -3.0, 0.2, "low cut");
    assert_near(tone_db(&run(&settings, sine(5_000.0, 1.0)), 5_000.0), -3.0, 0.2, "high cut");
    assert_near(tone_db(&run(&settings, sine(1_000.0, 1.0)), 1_000.0), 0.0, 0.1, "between");

    let mut settings = all_off();
    settings.eq = (true, EqSettings { low_db: 6.0, mid_db: -9.0, mid_hz: 1_000.0, high_db: 4.0 });
    assert_near(tone_db(&run(&settings, sine(25.0, 1.0)), 25.0), 6.0, 0.3, "low");
    assert_near(tone_db(&run(&settings, sine(1_000.0, 1.0)), 1_000.0), -9.0, 0.3, "mid");
    assert_near(tone_db(&run(&settings, sine(18_000.0, 1.0)), 18_000.0), 4.0, 0.3, "high");
}

#[test]
fn compressor_reaches_its_ratio() {
    let mut settings = all_off();
    settings.compressor = (
        true,
        CompressorSettings {
            threshold_db: -20.0,
            ratio: 4.0,
            attack_ms: 1.0,
            release_ms: 500.0,
            makeup_db: 5.0,
        },
    );
    let output = run(&settings, sine(1_000.0, 2.0));
    // 20 dB over at 4:1 leaves 5 dB over, plus the makeup gain.
    assert_near(tone_db(&output, 1_000.0), -10.0, 0.7, "compressed level");
}

#[test]
fn saturation_adds_harmonics_but_no_aliasing() {
    let mut settings = all_off();
    settings.saturation =
        (true, SaturationSettings { drive_db: 30.0, tone_hz: 20_000.0, mix: 1.0 });
    let output = run(&settings, sine(7_000.0, 1.0));
    let fundamental = tone_db(&output, 7_000.0);
    // The fifth harmonic, 35 kHz, would fold back to 13 kHz. The seventh, 49 kHz, to 1 kHz.
    for folded in [13_000.0, 1_000.0] {
        let level = tone_db(&output, folded) - fundamental;
        assert!(level < -70.0, "{folded} Hz is at {level} dB");
    }
    let low = run(&settings, sine(500.0, 1.0));
    assert!(tone_db(&low, 1_500.0) - tone_db(&low, 500.0) > -15.0, "no third harmonic");

    settings.saturation.1.mix = 0.0;
    for hz in [50.0, 1_000.0, 19_500.0] {
        assert_near(tone_db(&run(&settings, sine(hz, 1.0)), hz), 0.0, 0.1, "dry path");
    }
}

#[test]
fn echoes_arrive_on_time_and_swap_sides() {
    let mut settings = all_off();
    settings.delay = (
        true,
        DelaySettings {
            seconds: 0.25,
            feedback: 0.5,
            tone_hz: 20_000.0,
            mix: 1.0,
            ping_pong: false,
        },
    );
    let peak_at = |samples: &[f32], seconds: f32| {
        let expected = (seconds * RATE) as usize + latency();
        let near = &samples[expected - 100..expected + 100];
        let loudest = near.iter().map(|x| x.abs()).fold(0.0, f32::max);
        let place = near.iter().position(|x| x.abs() == loudest).unwrap();
        (loudest, place as f32 - 100.0)
    };
    let output = run(&settings, impulse(1.0));
    let ((first, first_place), (second, _)) = (peak_at(&output, 0.25), peak_at(&output, 0.5));
    assert_near(first_place, 0.0, 1.0, "first echo's place");
    assert!(first > 0.5 && second > 0.15 && second < 0.55 * first, "{first}, {second}");

    settings.delay.1.ping_pong = true;
    let [left, right] = run_stereo(&settings, impulse(1.0), impulse(1.0));
    assert!(peak_at(&left, 0.25).0 > 0.5 && peak_at(&right, 0.25).0 < 1e-3);
    assert!(peak_at(&right, 0.5).0 > 0.15 && peak_at(&left, 0.5).0 < 1e-3);
}

fn reverb(decay_seconds: f32, damping: f32) -> Settings {
    let mut settings = all_off();
    settings.reverb = (
        true,
        ReverbSettings { pre_delay_seconds: 0.0, size: 0.5, decay_seconds, damping, mix: 1.0 },
    );
    settings
}

#[test]
fn reverb_decays_in_the_time_its_knob_shows() {
    // From the slope between two moments of the tail.
    let measured = |samples: &[f32], decay: f32| {
        let level = |at: f32| {
            let start = (at * decay * RATE) as usize;
            power_db(&samples[start..start + (0.1 * decay * RATE) as usize])
        };
        60.0 * 0.5 * decay / (level(0.2) - level(0.7))
    };
    for decay in [0.6, 2.0, 8.0] {
        let output = run(&reverb(decay, 0.0), impulse(decay));
        assert_near(measured(&output, decay) / decay, 1.0, 0.1, "decay");
    }

    // Damping of 70% leaves the treble 37% of the decay time, and the bass all of it.
    let output = run(&reverb(2.0, 0.7), impulse(2.0));
    let band = |filter: svf::Coefficients| {
        let mut filters = [svf::Svf::default(); 3];
        let filter_all = |x: &f32| filters.iter_mut().fold(*x, |x, svf| svf.process(&filter, x));
        measured(&output.iter().map(filter_all).collect::<Vec<_>>(), 2.0)
    };
    let treble = band(svf::Coefficients::high_pass(RATE, 9_000.0, 0.7));
    assert_near(treble, 0.74, 0.25, "treble decay");
    let bass = band(svf::Coefficients::low_pass(RATE, 300.0, 0.7));
    assert_near(bass, 2.0, 0.3, "bass decay");
}

#[test]
fn reverb_is_wide_smooth_and_keeps_its_loudness() {
    for decay in [0.5, 2.0, 8.0] {
        let samples = (2.5 * decay * RATE) as usize;
        let [left, right] = run_stereo(&reverb(decay, 0.3), noise(1, samples), noise(1, samples));
        let tail = samples / 2;
        let level = power_db(&left[tail..]) - power_db(&noise(1, samples));
        assert_near(level, 0.0, 6.0, "wet level");
        assert_near(power_db(&left[tail..]) - power_db(&right[tail..]), 0.0, 1.5, "balance");
        let shared: f32 = left[tail..].iter().zip(&right[tail..]).map(|(l, r)| l * r).sum();
        let total: f32 = left[tail..].iter().map(|x| x * x).sum();
        assert!((shared / total).abs() < 0.3, "sides correlate by {}", shared / total);
    }

    // Noise-like tails have a kurtosis near 3. Separate audible echoes push it far up.
    let output = run(&reverb(2.0, 0.0), impulse(1.0));
    let tail = &output[(0.25 * RATE) as usize..(0.35 * RATE) as usize];
    let second = tail.iter().map(|x| x.powi(2)).sum::<f32>() / tail.len() as f32;
    let fourth = tail.iter().map(|x| x.powi(4)).sum::<f32>() / tail.len() as f32;
    assert!(fourth / second.powi(2) < 4.5, "kurtosis {}", fourth / second.powi(2));
}

#[test]
fn limiter_never_passes_its_ceiling() {
    let mut settings = all_off();
    settings.limiter =
        (true, LimiterSettings { gain_db: 24.0, ceiling_db: -1.0, release_ms: 50.0 });
    let output = run(&settings, noise(5, 96_000));
    let peak = output.iter().map(|x| x.abs()).fold(0.0, f32::max);
    assert!(peak <= db_to_gain(-1.0) * 1.0001, "peak {}", gain_to_db(peak));
    assert!(peak > db_to_gain(-1.5), "turned down too far: {}", gain_to_db(peak));

    // Quiet sound passes untouched.
    settings.limiter.1.gain_db = 0.0;
    let quiet: Vec<f32> = noise(6, 4_800).iter().map(|x| x * 0.5).collect();
    let output = run(&settings, quiet.clone());
    for (output, input) in output[latency()..].iter().zip(&quiet) {
        assert_near(*output, *input, 1e-5, "quiet sample");
    }
}

/// A low tone has no treble, so whatever treble appears while effects switch and knobs jump is a
/// click.
#[test]
fn switching_effects_does_not_click() {
    let mut chain = Chain::new(RATE);
    let mut input = sine(100.0, 4.0);
    input.iter_mut().for_each(|x| *x *= 0.25);
    let mut output = Vec::new();
    for (step, block) in input.chunks(4_800).enumerate() {
        let mut settings = all_off();
        settings.filter.0 = step % 2 == 1;
        settings.eq.0 = step % 3 == 1;
        settings.eq.1.low_db = if step % 2 == 0 { 6.0 } else { -6.0 };
        settings.compressor.0 = step % 4 == 1;
        settings.chorus.0 = step % 5 == 1;
        settings.delay.0 = step % 7 > 2;
        settings.delay.1.seconds = 0.05 + 0.03 * (step % 3) as f32;
        settings.reverb.0 = step % 6 > 2;
        settings.reverb.1.size = (step % 4) as f32 / 3.0;
        settings.limiter.0 = step % 5 > 2;
        settings.limiter.1.ceiling_db = -12.0 * (step % 2) as f32;
        settings.bypass = step % 11 == 10;
        let (mut left, mut right) = (block.to_vec(), block.to_vec());
        chain.process(&settings, &mut left, &mut right);
        output.extend(left);
    }
    let high_pass = svf::Coefficients::high_pass(RATE, 5_000.0, svf::BUTTERWORTH_Q);
    let mut filters = [svf::Svf::default(); 2];
    let treble =
        output.iter().map(|x| filters.iter_mut().fold(*x, |x, f| f.process(&high_pass, x)));
    // The tone itself starts with a small click, which is not the effects' doing.
    let (at, click) = treble
        .map(f32::abs)
        .enumerate()
        .skip(1_000)
        .fold((0, 0.0), |loudest, (i, x)| if x > loudest.1 { (i, x) } else { loudest });
    assert!(
        gain_to_db(click) < -60.0,
        "{} dB, {} samples into step {}",
        gain_to_db(click),
        at % 4_800,
        at / 4_800
    );
}

/// Every knob at random places, broken input and every usual sample rate.
#[test]
fn nothing_blows_up() {
    for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        let params = EightfoldParams::default();
        let map = params.param_map();
        let mut chain = Chain::new(rate);
        let mut random = noise(rate as u32, 100_000).into_iter().map(|x| 0.5 * x + 0.5);
        for round in 0..300 {
            let mut settings = params.settings(20.0 + 400.0 * random.next().unwrap());
            for (_, param, _) in &map {
                let roll = random.next().unwrap();
                // Push some knobs all the way.
                let value = ((roll - 0.5) * 1.3 + 0.5).clamp(0.0, 1.0);
                // SAFETY: `params` is still alive and nothing else uses it.
                unsafe { param._internal_set_normalized_value(value) };
            }
            settings.bypass &= round % 10 == 0;
            let samples = 1 + (random.next().unwrap() * 700.0) as usize;
            let mut left = noise(round + 1, samples);
            let mut right = noise(round + 1000, samples);
            if round % 50 == 0 {
                left[0] = f32::NAN;
                right[0] = f32::INFINITY;
            }
            settings.bypass &= round % 50 != 0;
            let Levels { output_peak, .. } = chain.process(&settings, &mut left, &mut right);
            assert!(left.iter().chain(&right).all(|x| x.is_finite()), "{rate} Hz, round {round}");
            assert!(output_peak.iter().all(|peak| *peak < 2_000.0), "{output_peak:?}");
        }
        // After the sound stops, so does the output.
        let mut settings = all_off();
        settings.reverb = reverb(0.5, 0.5).reverb;
        settings.delay.0 = true;
        let mut left = vec![0.0; 12 * rate as usize];
        let mut right = left.clone();
        chain.process(&settings, &mut left, &mut right);
        assert!(left[11 * rate as usize..].iter().all(|x| x.abs() < 1e-5), "still ringing");
    }
}
