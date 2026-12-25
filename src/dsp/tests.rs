//! Measures what each effect does to sound against what its knobs promise.

use std::f32::consts::TAU;

use nice_plug::prelude::{Param, Params};

use super::chain::{Chain, Levels, Settings};
use super::svf::{BUTTERWORTH_Q, Coefficients, Svf};
use super::*;
use crate::modulation::{Assignment, Target};
use crate::params::{CopyParams, EffectParams, EightfoldParams, Link, Subchain};
use crate::presets::report::read_wav;

const RATE: f32 = 48_000.0;
/// Below any voice in the takes.
const LOWEST_SUNG: f32 = 65.0;

/// The plugin's defaults with every effect off.
fn all_off() -> Settings {
    let mut settings = EightfoldParams::default().settings(120.0);
    settings.layers[0].delay.0 = false;
    settings.layers[0].reverb.0 = false;
    settings
}

fn run_stereo(settings: &Settings, mut left: Vec<f32>, mut right: Vec<f32>) -> [Vec<f32>; 2] {
    Chain::new(RATE).process(settings, &mut left, &mut right, None);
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
    tone_db_over(&samples[samples.len() - RATE as usize / 2..], hz)
}

/// The same over all of `tail`.
fn tone_db_over(tail: &[f32], hz: f32) -> f32 {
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

/// The average frequency of a wave, from where it first and last rises through zero.
fn mean_hz(samples: &[f32]) -> f32 {
    let rising: Vec<f32> = samples
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| pair[0] < 0.0 && pair[1] >= 0.0)
        .map(|(i, pair)| i as f32 + pair[0] / (pair[0] - pair[1]))
        .collect();
    let span = rising[rising.len() - 1] - rising[0];
    (rising.len() - 1) as f32 * RATE / span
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
fn the_eq_changes_the_promised_frequencies() {
    let mut settings = all_off();
    settings.layers[0].eq = (
        true,
        EqSettings {
            low_cut: Cut { on: true, hz: 200.0, stages: 1 },
            high_cut: Cut { on: true, hz: 5_000.0, stages: 1 },
            ..all_off_eq()
        },
    );
    assert_near(tone_db(&run(&settings, sine(200.0, 1.0)), 200.0), -3.0, 0.2, "low cut");
    assert_near(tone_db(&run(&settings, sine(5_000.0, 1.0)), 5_000.0), -3.0, 0.2, "high cut");
    assert_near(tone_db(&run(&settings, sine(1_000.0, 1.0)), 1_000.0), 0.0, 0.1, "between");

    let mut settings = all_off();
    settings.layers[0].eq.0 = true;
    settings.layers[0].eq.1.low_db = 6.0;
    settings.layers[0].eq.1.mids[0].db = -9.0;
    settings.layers[0].eq.1.high_db = 4.0;
    assert_near(tone_db(&run(&settings, sine(25.0, 1.0)), 25.0), 6.0, 0.3, "low");
    assert_near(tone_db(&run(&settings, sine(1_000.0, 1.0)), 1_000.0), -9.0, 0.3, "mid");
    assert_near(tone_db(&run(&settings, sine(18_000.0, 1.0)), 18_000.0), 4.0, 0.3, "high");

    // Moving the shelves moves where their boost begins: half the boost at the shelf frequency.
    settings.layers[0].eq.1 = EqSettings {
        low_db: 12.0,
        low_hz: 400.0,
        mids: [Bell { db: 0.0, hz: 1_000.0, q: 4.0 }; 2],
        ..all_off_eq()
    };
    assert_near(tone_db(&run(&settings, sine(400.0, 1.0)), 400.0), 6.0, 0.5, "moved low shelf");
    assert_near(tone_db(&run(&settings, sine(4_000.0, 1.0)), 4_000.0), 0.0, 0.3, "above it");
    // A narrow bell leaves an octave away nearly alone.
    settings.layers[0].eq.1.low_db = 0.0;
    settings.layers[0].eq.1.mids[0].db = -12.0;
    assert_near(tone_db(&run(&settings, sine(1_000.0, 1.0)), 1_000.0), -12.0, 0.3, "narrow mid");
    assert!(tone_db(&run(&settings, sine(2_000.0, 1.0)), 2_000.0) > -1.5, "too wide");
}

/// Every slope is flat up to its frequency, 3 dB down there and then falls by what it says.
#[test]
fn cuts_are_as_steep_as_they_say() {
    for stages in 1..=4 {
        let mut settings = all_off();
        let eq = EqSettings { low_cut: Cut { on: true, hz: 1_000.0, stages }, ..all_off_eq() };
        settings.layers[0].eq = (true, eq.clone());
        let level = |hz| tone_db(&run(&settings, sine(hz, 1.0)), hz);
        assert_near(level(1_000.0), -3.0, 0.2, "at the edge");
        assert_near(level(4_000.0), 0.0, 0.1, "above it");
        let fall = level(500.0) - level(250.0);
        assert_near(fall, 12.0 * stages as f32, 1.0, "an octave");
    }
}

/// What the window draws is what is heard.
#[test]
fn the_curve_of_the_eq_is_its_sound() {
    let eq = EqSettings {
        low_cut: Cut { on: true, hz: 80.0, stages: 2 },
        low_db: 5.0,
        low_hz: 200.0,
        mids: [Bell { db: -8.0, hz: 500.0, q: 2.0 }, Bell { db: 6.0, hz: 2_500.0, q: 0.8 }],
        high_db: -4.0,
        high_hz: 6_000.0,
        high_cut: Cut { on: true, hz: 9_000.0, stages: 3 },
        resonance: 2.0,
    };
    let mut settings = all_off();
    settings.layers[0].eq = (true, eq.clone());
    for hz in [50.0, 80.0, 200.0, 500.0, 1_200.0, 2_500.0, 6_000.0, 9_000.0, 14_000.0] {
        let heard = tone_db(&run(&settings, sine(hz, 1.0)), hz);
        assert_near(eq.response_db(RATE, hz), heard, 0.2, &format!("at {hz} Hz"));
    }
}

/// Switching a cut or its slope fades. Without that the wave bends over a hundred times as sharply
/// as the tone itself.
#[test]
fn switching_a_slope_does_not_click() {
    let mut settings = all_off();
    settings.layers[0].eq = (true, all_off_eq());
    let input: Vec<f32> = sine(110.0, 3.0).iter().map(|x| 0.5 * x).collect();
    let (mut left, mut right) = (input.clone(), input);
    let mut chain = Chain::new(RATE);
    let step = RATE as usize / 4;
    let cuts = [(false, 1), (true, 1), (true, 4), (true, 2), (false, 2), (true, 4)];
    let blocks = left.chunks_mut(step).zip(right.chunks_mut(step));
    for ((left, right), (on, stages)) in blocks.zip(cuts.into_iter().cycle()) {
        settings.layers[0].eq.1.low_cut = Cut { on, hz: 150.0, stages };
        chain.process(&settings, left, right, None);
    }
    let bend = |samples: &[f32]| {
        samples.windows(3).map(|w| (w[0] - 2.0 * w[1] + w[2]).abs()).fold(0.0, f32::max)
    };
    let steady = bend(&left[step / 2..step]);
    let sharpest = bend(&left[step / 2..]);
    assert!(sharpest < 20.0 * steady, "bends by {sharpest}, steady {steady}");
}

fn clean_compressor() -> CompressorSettings {
    CompressorSettings {
        kind: CompressorKind::Clean,
        threshold_db: -30.0,
        ratio: 4.0,
        attack_ms: 5.0,
        release_ms: 100.0,
        makeup_db: 0.0,
        auto_makeup: false,
        auto_release: false,
        mix: 1.0,
        by_sidechain: false,
        low_cut_hz: None,
    }
}

/// How the level of a tone that drops by 30 dB comes back, a time after it was loud for another.
fn recovery_db(compressor: &CompressorSettings, loud: f32, after: f32) -> f32 {
    let mut settings = all_off();
    settings.layers[0].compressor = (true, compressor.clone());
    let mut input = sine(1_000.0, loud + 2.0);
    let start = (loud * RATE) as usize;
    input[start..].iter_mut().for_each(|sample| *sample *= db_to_gain(-40.0));
    let output = run(&settings, input.clone());
    let place = start + (after * RATE) as usize;
    let level = |sound: &[f32], from: usize| power_db(&sound[from..from + 960]);
    level(&output, place + latency()) - level(&input, place)
}

#[test]
fn automatic_makeup_keeps_hard_playing_as_loud() {
    let input: Vec<f32> = sine(1_000.0, 2.0).iter().map(|x| x * db_to_gain(-18.0)).collect();
    for kind in [CompressorKind::Clean, CompressorKind::Optical, CompressorKind::Squash] {
        for (threshold_db, ratio) in [(-15.0, 2.0), (-30.0, 4.0), (-50.0, 10.0)] {
            let mut settings = all_off();
            let auto = CompressorSettings {
                kind,
                threshold_db,
                ratio,
                auto_makeup: true,
                ..clean_compressor()
            };
            settings.layers[0].compressor = (true, auto);
            let level = tone_db(&run(&settings, input.clone()), 1_000.0);
            assert_near(level, -18.0, 1.0, &format!("{} at {threshold_db} dB", kind as u8));
        }
    }
}

#[test]
fn automatic_release_lets_go_slowly_only_of_long_loud_sound() {
    let clean = clean_compressor();
    let auto = CompressorSettings { auto_release: true, ..clean.clone() };
    let optical = CompressorSettings { kind: CompressorKind::Optical, ..clean.clone() };
    assert!(recovery_db(&clean, 2.0, 0.5) > -1.0, "clean is back after a passage");
    for slow in [auto, optical] {
        let (peak, passage) = (recovery_db(&slow, 0.03, 0.5), recovery_db(&slow, 2.0, 0.5));
        assert!(peak > -1.5, "{peak} dB after a peak");
        assert!(passage < -6.0, "{passage} dB after a passage");
    }
}

#[test]
fn squash_colours_what_it_holds_back() {
    let third = |kind, db: f32, hz: f32| {
        let mut settings = all_off();
        settings.layers[0].compressor = (true, CompressorSettings { kind, ..clean_compressor() });
        let input = sine(hz, 2.0).iter().map(|x| x * db_to_gain(db)).collect();
        let output = run(&settings, input);
        // What folds back from an odd harmonic of 9 kHz lands here: the third is at 27 kHz.
        let overtone = if hz == 9_000.0 { 21_000.0 } else { 3.0 * hz };
        tone_db(&output, overtone) - tone_db(&output, hz)
    };
    assert!(third(CompressorKind::Clean, 0.0, 200.0) < -60.0);
    assert!((-45.0..-25.0).contains(&third(CompressorKind::Squash, 0.0, 200.0)));
    assert!(third(CompressorKind::Squash, -40.0, 200.0) < -80.0, "below the threshold");
    let folded = third(CompressorKind::Squash, 0.0, 9_000.0);
    assert!(folded < -45.0, "folds back at {folded} dB");
}

/// Hits of 50 ms on the sidechain, half a second apart.
fn kicks(seconds: f32) -> Vec<f32> {
    let hit = |i: usize| if i % 24_000 < 2_400 { 0.7 } else { 0.0 };
    sine(60.0, seconds).into_iter().enumerate().map(|(i, x)| hit(i) * x).collect()
}

#[test]
fn compressor_ducks_from_the_sidechain() {
    let mut settings = all_off();
    let ducking = CompressorSettings {
        by_sidechain: true,
        release_ms: 50.0,
        auto_makeup: true,
        ..clean_compressor()
    };
    settings.layers[0].compressor = (true, ducking);
    let guitar: Vec<f32> = sine(1_000.0, 2.0).iter().map(|x| 0.5 * x).collect();
    let output = run_keyed(&settings, guitar.clone(), &kicks(2.0));
    let level = |at: usize| power_db(&output[latency() + at..latency() + at + 960]);
    let (hit, between) = (level(49_440), level(66_000));
    assert_near(between, power_db(&guitar), 0.3, "between the hits");
    assert!(hit < between - 10.0, "{hit} dB on the hit");
    // Without the lows it hardly hears them.
    settings.layers[0].compressor.1.low_cut_hz = Some(500.0);
    let output = run_keyed(&settings, guitar.clone(), &kicks(2.0));
    let hit = power_db(&output[latency() + 49_440..latency() + 50_400]);
    assert!(hit > between - 3.0, "{hit} dB with the lows cut");
}

#[test]
fn tremolo_starts_over_with_each_hit_or_note() {
    let mut settings = all_off();
    // Much slower than the hits, so only they can make it dip again.
    let mut pump = tremolo(TremoloKind::Pump { release: 0.5 }, 2.5);
    pump.restart = Restart::Sidechain;
    settings.layers[0].tremolo = (true, pump);
    let mut hits = kicks(1.2);
    hits.resize(3 * RATE as usize, 0.0);
    let output = run_keyed(&settings, vec![0.5; 3 * RATE as usize], &hits);
    let at = |sample: usize| output[latency() + sample];
    for hit in [0, 24_000, 48_000] {
        // Up again after half a cycle of 0.4 s.
        assert!(at(hit + 1_200) < 0.15, "{} just after a hit", at(hit + 1_200));
        assert_near(at(hit + 12_000), 0.5, 0.01, "before the next");
    }
    let rest = &output[latency() + 72_000..];
    assert!(rest.iter().all(|x| (x - 0.5).abs() < 0.01), "stays up without hits");

    // A pattern starts over with each note, whenever that is played.
    let steps = 0b1100_0000_0000_0000;
    let mut chop =
        tremolo(TremoloKind::Pattern { steps: gates(steps), length: 1.0, smooth_ms: 1.0 }, 10.0);
    chop.restart = Restart::Note;
    settings.layers[0].tremolo = (true, chop);
    let mut input = vec![0.0; 2 * RATE as usize];
    for start in [10_000, 41_234] {
        for (index, x) in sine(440.0, 0.6).into_iter().enumerate() {
            input[start + index] = 0.5 * x;
        }
    }
    let output = run(&settings, input);
    for start in [10_000, 41_234].map(|start| start + latency()) {
        assert!(power_db(&output[start + 3_000..start + 8_000]) > -12.0, "its first steps");
        assert!(power_db(&output[start + 12_000..start + 20_000]) < -60.0, "and then none");
    }
}

#[test]
fn compressor_reaches_its_ratio() {
    let mut settings = all_off();
    settings.layers[0].compressor = (
        true,
        CompressorSettings {
            threshold_db: -20.0,
            ratio: 4.0,
            attack_ms: 1.0,
            release_ms: 500.0,
            makeup_db: 5.0,
            mix: 1.0,
            by_sidechain: false,
            low_cut_hz: None,
            ..clean_compressor()
        },
    );
    let output = run(&settings, sine(1_000.0, 2.0));
    // 20 dB over at 4:1 leaves 5 dB over, plus the makeup gain.
    assert_near(tone_db(&output, 1_000.0), -10.0, 0.7, "compressed level");

    // Half the mix is halfway, in level, between the compressed and the untouched sound.
    settings.layers[0].compressor.1.mix = 0.5;
    settings.layers[0].compressor.1.makeup_db = 0.0;
    let compressed = db_to_gain(-15.0);
    let expected = gain_to_db(0.5 * (compressed + 1.0));
    assert_near(tone_db(&run(&settings, sine(1_000.0, 2.0)), 1_000.0), expected, 0.5, "mix");

    // The sidechain filter stops a deep bass note from pulling everything down.
    settings.layers[0].compressor.1.mix = 1.0;
    let bass = sine(40.0, 2.0);
    let unfiltered = tone_db(&run(&settings, bass.clone()), 40.0);
    settings.layers[0].compressor.1.low_cut_hz = Some(120.0);
    let filtered = tone_db(&run(&settings, bass), 40.0);
    assert!(filtered - unfiltered > 6.0, "{unfiltered} dB, then {filtered} dB");
}

#[test]
fn gate_closes_on_quiet_sound_and_opens_on_loud() {
    let mut settings = all_off();
    settings.layers[0].gate = (
        true,
        GateSettings {
            threshold_db: -30.0,
            ratio: 20.0,
            range_db: 40.0,
            attack_ms: 1.0,
            release_ms: 20.0,
            close_db: 0.0,
            hold_ms: 20.0,
            as_played: false,
        },
    );
    let quiet: Vec<f32> = sine(1_000.0, 1.0).iter().map(|x| x * db_to_gain(-50.0)).collect();
    assert_near(tone_db(&run(&settings, quiet), 1_000.0), -90.0, 1.0, "closed by the range");
    let loud: Vec<f32> = sine(1_000.0, 1.0).iter().map(|x| x * db_to_gain(-10.0)).collect();
    assert_near(tone_db(&run(&settings, loud), 1_000.0), -10.0, 0.1, "open");

    // A gentle ratio only turns down a little: 10 dB under at 2:1 goes 10 dB further.
    settings.layers[0].gate.1.ratio = 2.0;
    let under: Vec<f32> = sine(1_000.0, 1.0).iter().map(|x| x * db_to_gain(-40.0)).collect();
    assert_near(tone_db(&run(&settings, under), 1_000.0), -50.0, 1.0, "expander");
}

#[test]
fn gate_hears_the_guitar_behind_an_amp() {
    // A note, then only its hiss, which the drive makes nearly as loud.
    let mut input: Vec<f32> = sine(220.0, 0.5).iter().map(|x| 0.2 * x).collect();
    input.resize(RATE as usize, 0.0);
    for (x, hiss) in input.iter_mut().zip(noise(5, RATE as usize)) {
        *x += 0.001 * hiss;
    }
    let mut settings = with_drive(drive(DriveKind::Distortion, 40.0));
    let heard = |settings: &Settings| {
        let output = run(settings, input.clone());
        (power_db(&output[12_000..20_000]), power_db(&output[36_000..46_000]))
    };
    let (note, hiss) = heard(&settings);
    // After the drive.
    settings.layers[0].order = {
        let mut order = Stage::ALL.to_vec();
        order.retain(|stage| *stage != Stage::Gate);
        let after = order.iter().position(|stage| *stage == Stage::Drive).unwrap() + 1;
        order.insert(after, Stage::Gate);
        order.try_into().unwrap()
    };
    settings.layers[0].gate = (
        true,
        GateSettings {
            threshold_db: -40.0,
            ratio: 20.0,
            range_db: 60.0,
            attack_ms: 1.0,
            release_ms: 50.0,
            close_db: 0.0,
            hold_ms: 20.0,
            as_played: false,
        },
    );
    let (_, through) = heard(&settings);
    settings.layers[0].gate.1.as_played = true;
    let (kept, shut) = heard(&settings);
    assert!(hiss > note - 35.0 && through > hiss - 3.0, "{note}, {hiss}, {through} dB");
    assert_near(kept, note, 0.2, "the note");
    assert!(shut < hiss - 40.0, "hiss at {shut} dB, {hiss} without the gate");
}

#[test]
fn gate_closes_later_than_it_opens() {
    let mut settings = all_off();
    settings.layers[0].gate.0 = true;
    settings.layers[0].gate.1.threshold_db = -30.0;
    // Loud, 6 dB under the threshold, then silence and the same quiet sound again.
    let level = |i: usize| match i / 24_000 {
        0 => 0.2,
        2 => 0.0,
        _ => db_to_gain(-36.0),
    };
    let tone = sine(1_000.0, 2.0);
    let input: Vec<f32> = tone.iter().enumerate().map(|(i, x)| level(i) * x).collect();
    let quiet = |settings: &Settings| {
        let output = run(settings, input.clone());
        [43_000, 91_000].map(|at| power_db(&output[at..at + 4_800]))
    };
    let [after, alone] = quiet(&settings);
    assert_near(after, alone, 1.0, "one threshold");
    settings.layers[0].gate.1.close_db = 12.0;
    let [after, alone] = quiet(&settings);
    assert!(after > alone + 25.0, "rings on at {after} dB, opens at {alone} dB");
}

#[test]
fn wah_pedal_narrows_on_its_way_up_and_keeps_some_lows() {
    let level = |pedal: bool, mover, hz: f32, gain: f32| {
        let mut settings = all_off();
        settings.layers[0].wah.0 = true;
        let wah = &mut settings.layers[0].wah.1;
        wah.kind = if pedal { WahKind::Pedal } else { WahKind::Band };
        (wah.mover, wah.sensitivity) = (mover, 0.5);
        (wah.low_hz, wah.high_hz, wah.resonance, wah.mix) = (500.0, 2_000.0, 3.0, 1.0);
        tone_db(&run(&settings, sine(hz, 1.0).iter().map(|x| gain * x).collect()), hz)
            - gain_to_db(gain)
    };
    let at = |pedal, position, hz| level(pedal, WahMover::Position(position), hz, 0.1);
    // Position goes from Low to High, half of it halfway in octaves.
    for (position, hz) in [(0.0, 500.0), (0.5, 1_000.0), (1.0, 2_000.0)] {
        let peak = at(false, position, hz);
        assert_near(peak, 10.0 * 3f32.log10(), 0.3, "on the peak");
        assert!(at(false, position, 1.5 * hz) < peak - 5.0, "not at {position}");
    }
    // How far the sound falls half an octave above the peak.
    let sharp = |pedal, position, hz| at(pedal, position, hz) - at(pedal, position, 1.414 * hz);
    let (heel, toe) = (sharp(true, 0.0, 500.0), sharp(true, 1.0, 2_000.0));
    assert!(toe > heel + 3.0, "{heel} dB at the heel, {toe} dB at the toe");
    assert_near(sharp(false, 0.0, 500.0), sharp(false, 1.0, 2_000.0), 0.5, "plain filter");
    let (pedal, plain) = (at(true, 1.0, 100.0), at(false, 1.0, 100.0));
    assert!(pedal > plain + 4.0, "lows at {pedal} dB, {plain} dB without the pedal");

    // Down closes the filter when played hard.
    let down = |gain| level(false, WahMover::Envelope { down: true }, 2_000.0, gain);
    assert!(down(0.002) > down(0.3) + 10.0, "{} soft, {} hard", down(0.002), down(0.3));
}

#[test]
fn wah_passes_its_band_and_follows_the_playing() {
    let mut settings = all_off();
    settings.layers[0].wah = (
        true,
        WahSettings {
            kind: WahKind::Band,
            steep: false,
            wave: 0.0,
            drive_db: 0.0,
            mover: WahMover::Sweep,
            attack_ms: 4.0,
            release_ms: 80.0,
            rate_hz: 1.0,
            sensitivity: 0.5,
            low_hz: 1_000.0,
            high_hz: 1_000.0,
            resonance: 1.0,
            mix: 1.0,
        },
    );
    assert_near(tone_db(&run(&settings, sine(1_000.0, 1.0)), 1_000.0), 0.0, 0.2, "centre");
    assert!(tone_db(&run(&settings, sine(100.0, 1.0)), 100.0) < -18.0, "bass passes");
    assert!(tone_db(&run(&settings, sine(10_000.0, 1.0)), 10_000.0) < -18.0, "treble passes");

    // Following the level, loud playing opens the filter towards High.
    settings.layers[0].wah.1 = WahSettings {
        mover: WahMover::Envelope { down: false },
        low_hz: 300.0,
        high_hz: 3_000.0,
        resonance: 4.0,
        ..settings.layers[0].wah.1
    };
    let level_at_high = |gain: f32| {
        let input: Vec<f32> = sine(3_000.0, 1.0).iter().map(|x| x * gain).collect();
        tone_db(&run(&settings, input), 3_000.0) - gain_to_db(gain)
    };
    assert!(level_at_high(0.5) - level_at_high(0.003) > 12.0, "doesn't open when played harder");
}

/// A filter that stays where it is.
fn still(kind: WahKind, hz: f32, resonance: f32, drive_db: f32) -> Settings {
    let mut settings = all_off();
    settings.layers[0].wah = (
        true,
        WahSettings {
            kind,
            steep: false,
            wave: 0.0,
            drive_db,
            mover: WahMover::Position(0.0),
            attack_ms: 4.0,
            release_ms: 80.0,
            rate_hz: 1.0,
            sensitivity: 0.5,
            low_hz: hz,
            high_hz: hz,
            resonance,
            mix: 1.0,
        },
    );
    settings
}

fn quietly(gain: f32, input: Vec<f32>) -> Vec<f32> {
    input.into_iter().map(|x| gain * x).collect()
}

#[test]
fn the_ladder_is_steep_and_resonates_where_it_is_set() {
    let level = |resonance: f32, hz: f32| {
        let input = quietly(0.01, sine(hz, 1.0));
        tone_db(&run(&still(WahKind::Ladder, 1_000.0, resonance, 0.0), input), hz) + 40.0
    };
    assert_near(level(0.5, 100.0), 0.0, 0.5, "lows");
    // 24 dB per octave well above.
    assert_near(level(0.5, 4_000.0) - level(0.5, 8_000.0), 24.0, 2.0, "slope");
    let around = [700.0, 1_000.0, 1_400.0].map(|hz| level(8.0, hz));
    assert!(around[1] > around[0] + 3.0 && around[1] > around[2] + 3.0, "{around:?}");
    assert!(around[1] > level(8.0, 100.0) + 15.0, "peak");
}

#[test]
fn driving_the_ladder_tames_its_resonance() {
    let peak = |gain: f32| {
        let input = quietly(gain, sine(1_000.0, 1.0));
        tone_db(&run(&still(WahKind::Ladder, 1_000.0, 8.0, 12.0), input), 1_000.0)
            - gain_to_db(gain)
    };
    assert!(peak(0.003) > peak(0.3) + 12.0, "{} and {}", peak(0.003), peak(0.3));
}

#[test]
fn driven_filters_stay_clear_of_aliasing() {
    for kind in [WahKind::Ladder, WahKind::LowPass] {
        let input = quietly(0.3, sine(5_000.0, 1.0));
        let output = run(&still(kind, 12_000.0, 3.0, 15.0), input);
        let loudest = tone_db(&output, 5_000.0);
        for hz in [1_000.0, 2_000.0, 3_000.0, 7_000.0, 8_000.0] {
            let alias = tone_db(&output, hz) - loudest;
            assert!(alias < -30.0, "{}: {alias} dB at {hz} Hz", kind as u8);
        }
    }
}

#[test]
fn the_ladder_stays_bounded_however_it_is_swept() {
    let mut settings = still(WahKind::Ladder, 60.0, 10.0, 24.0);
    let wah = &mut settings.layers[0].wah.1;
    (wah.high_hz, wah.rate_hz, wah.mover) = (16_000.0, 12.0, WahMover::Sweep);
    let output = run(&settings, noise(7, 96_000));
    let peak = output.iter().fold(0.0f32, |most, x| most.max(x.abs()));
    assert!(peak < 6.0, "peaks at {peak}");
    // And it falls silent once the sound ends.
    let mut input = noise(7, 24_000);
    input.resize(96_000, 0.0);
    let output = run(&settings, input);
    assert!(power_db(&output[80_000..]) < -80.0, "sings on");
}

const DRIVES: [DriveKind; 11] = [
    DriveKind::Overdrive,
    DriveKind::Distortion,
    DriveKind::Fuzz,
    DriveKind::Screamer,
    DriveKind::Hard,
    DriveKind::BigFuzz,
    DriveKind::Octave,
    DriveKind::Folder,
    DriveKind::Warm,
    DriveKind::Tape,
    DriveKind::Tube,
];

/// A drive with its other knobs in the middle.
fn drive(kind: DriveKind, drive_db: f32) -> DriveSettings {
    DriveSettings {
        kind,
        drive_db,
        lows_db: 0.0,
        low_cut_octaves: 0.0,
        bias: 0.0,
        mid_db: 0.0,
        tone_hz: 4_000.0,
        level_db: 0.0,
        quiet_db: 0.0,
        mix: 1.0,
    }
}

const CRUSHER: CrusherSettings =
    CrusherSettings { bits: 8.0, downsample: 1.0, follow: 0.0, tone_hz: 20_000.0, mix: 1.0 };

#[test]
fn drive_kinds_add_harmonics_and_keep_the_loudness() {
    for kind in [DriveKind::Overdrive, DriveKind::Distortion, DriveKind::Fuzz] {
        let mut settings = all_off();
        settings.layers[0].drive = (true, DriveSettings { tone_hz: 12_000.0, ..drive(kind, 24.0) });
        let input: Vec<f32> = sine(220.0, 1.0).iter().map(|x| x * 0.35).collect();
        let output = run(&settings, input);
        let fundamental = tone_db(&output, 220.0);
        assert_near(fundamental, gain_to_db(0.35), 6.0, "loudness");
        let third = tone_db(&output, 660.0) - fundamental;
        assert!(third > -20.0, "{} dB third harmonic", third);
        let peak = output.iter().map(|x| x.abs()).fold(0.0, f32::max);
        assert!(peak < 2.0, "peak {peak}");
        // Lopsided clipping adds even harmonics, symmetric clipping hardly any.
        let second = tone_db(&output, 440.0) - fundamental;
        if kind == DriveKind::Distortion {
            assert!(second < -40.0, "distortion has a {second} dB second harmonic");
        } else {
            assert!(second > -30.0, "{second} dB second harmonic");
        }

        settings.layers[0].drive.1.mix = 0.0;
        assert_near(tone_db(&run(&settings, sine(1_000.0, 1.0)), 1_000.0), 0.0, 0.1, "dry path");
    }
}

#[test]
fn crusher_holds_and_rounds_samples() {
    let mut settings = all_off();
    settings.layers[0].crusher = (true, CrusherSettings { bits: 3.0, downsample: 4.0, ..CRUSHER });
    let output = run(&settings, noise(3, 4_800));
    // Past the switch-on fade, which blends in the dry sound.
    let output = &output[latency() + (0.03 * RATE) as usize..];
    // Three bits round to quarters.
    assert!(output.iter().all(|x| (x * 4.0 - (x * 4.0).round()).abs() < 1e-4));
    let changes = output.windows(2).filter(|pair| (pair[0] - pair[1]).abs() > 1e-6).count();
    assert!(changes <= output.len() / 4 + 1, "{changes} changes in {} samples", output.len());
}

/// Voices as (semitones, level), the rest left out.
const SHIFTINGS: [Shifting; 3] = [Shifting::Mono, Shifting::Poly, Shifting::Fast];

fn shifter(shifting: Shifting, voices: &[(f32, f32)], mix: f32) -> PitchSettings {
    let mut all = [Voice::OUT; 3];
    for (voice, (semitones, level)) in all.iter_mut().zip(voices) {
        *voice = Voice { semitones: *semitones, level: *level, pan: 0.0 };
    }
    let (kind, octaves) = (PitchKind::Shift, OctaveSettings::default());
    PitchSettings { kind, octaves, shifting, voices: all, scale: None, loose: 0.0, mix }
}

#[test]
fn harmony_voices_sit_where_they_are_panned() {
    for shifting in SHIFTINGS {
        let mut settings = all_off();
        let mut pitch = shifter(shifting, &[(12.0, 1.0), (7.0, 1.0), (-12.0, 1.0)], 1.0);
        for (voice, pan) in pitch.voices.iter_mut().zip([-1.0, 1.0, 0.0]) {
            voice.pan = pan;
        }
        settings.layers[0].pitch = (true, pitch);
        let input = sine(220.0, 2.0);
        let sides = run_stereo(&settings, input.clone(), input);
        let [up, fifth, down] =
            [440.0, 329.6, 110.0].map(|hz| sides.each_ref().map(|side| tone_db(side, hz)));
        assert_near(up[0], 3.0, 1.0, "the first on its side");
        assert_near(fifth[1], 3.0, 1.0, "the second on its side");
        assert!(up[1] < -30.0 && fifth[0] < -30.0, "{up:?}, {fifth:?}");
        assert_near(down[0], 0.0, 1.0, "the third on the left");
        assert_near(down[0], down[1], 0.01, "the third in the middle");
    }
}

#[test]
fn loose_voices_come_one_after_the_other_and_out_of_tune() {
    // Without Poly a tone fades in with the grain that reads it first, anywhere in its 30 ms.
    for (shifting, tolerance) in
        [(Shifting::Mono, 12.0), (Shifting::Poly, 4.0), (Shifting::Fast, 4.0)]
    {
        // One voice at a time over the start of a tone, against the same voice held tight.
        let start = |voice: usize, loose: f32| {
            let mut settings = all_off();
            let mut pitch = shifter(shifting, &[(0.0, 0.0); 3], 1.0);
            pitch.voices[voice].level = 1.0;
            pitch.loose = loose;
            settings.layers[0].pitch = (true, pitch);
            let mut input = vec![0.0; (0.2 * RATE) as usize];
            input.extend(sine(440.0, 4.0));
            let output = run(&settings, input);
            let start = output.iter().position(|x| x.abs() > 0.3).unwrap();
            (start as f32 * 1_000.0 / RATE, mean_hz(&output[output.len() - 96_000..]))
        };
        let mut late = [0.0; 3];
        for (voice, late) in late.iter_mut().enumerate() {
            let ((tight, exact), (loose, off)) = (start(voice, 0.0), start(voice, 1.0));
            *late = loose - tight;
            let cents = 1_200.0 * (off / exact).log2();
            assert!((2.0..20.0).contains(&cents.abs()), "voice {voice} is off by {cents} cents");
        }
        for (late, expected) in late.into_iter().zip([18.0, 31.0, 24.0]) {
            assert_near(late, expected, tolerance, "milliseconds late");
        }
    }
}

fn octaves(kind: PitchKind, first: f32, second: f32, dry: f32) -> PitchSettings {
    let octaves = OctaveSettings { first, second, dry, tone_hz: 1_000.0 };
    PitchSettings { kind, octaves, ..shifter(Shifting::Mono, &[], 0.5) }
}

/// How much of the last half second's power is not the one tone, in dB, after taking away the
/// sine that fits it best. Warble moves power from the tone into its neighbours.
fn impurity_db(samples: &[f32], hz: f32) -> f32 {
    let tail = &samples[samples.len() - RATE as usize / 2..];
    let (mut cc, mut cs, mut ss, mut xc, mut xs) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for (i, x) in tail.iter().enumerate() {
        let angle = std::f64::consts::TAU * f64::from(hz) * i as f64 / f64::from(RATE);
        let (s, c) = angle.sin_cos();
        let x = f64::from(*x);
        (cc, cs, ss, xc, xs) = (cc + c * c, cs + c * s, ss + s * s, xc + x * c, xs + x * s);
    }
    let determinant = cc * ss - cs * cs;
    let (a, b) = ((xc * ss - xs * cs) / determinant, (xs * cc - xc * cs) / determinant);
    let residual: Vec<f32> = tail
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let angle = std::f64::consts::TAU * f64::from(hz) * i as f64 / f64::from(RATE);
            x - (a * angle.cos() + b * angle.sin()) as f32
        })
        .collect();
    power_db(&residual) - power_db(tail)
}

#[test]
fn pitch_shifter_moves_a_tone_by_its_interval() {
    for shifting in SHIFTINGS {
        let mut settings = all_off();
        for (semitones, hz) in [(12.0, 880.0), (-12.0, 220.0), (7.0, 659.26)] {
            settings.layers[0].pitch = (true, shifter(shifting, &[(semitones, 1.0)], 1.0));
            let output = run(&settings, sine(440.0, 1.5));
            let shifted = tone_db(&output, hz);
            assert!(shifted > -4.0, "{shifting:?} {semitones}: shifted tone at {shifted} dB");
            assert!(
                tone_db(&output, 440.0) - shifted < -20.0,
                "{shifting:?} {semitones}: original stays"
            );
        }
    }
}

/// Splices that don't line up with the wave make low notes warble, which the old shifter did below
/// 100 Hz. All modes must stay smooth down to the lowest bass notes.
#[test]
fn low_notes_shift_without_warble() {
    for shifting in SHIFTINGS {
        let mut settings = all_off();
        let cases = [
            (30.87, 12.0),
            (41.2, 12.0),
            (61.74, -12.0),
            (65.4, -12.0),
            (82.4, -12.0),
            (82.4, 7.0),
        ];
        for (hz, semitones) in cases {
            settings.layers[0].pitch = (true, shifter(shifting, &[(semitones, 1.0)], 1.0));
            let output = run(&settings, sine(hz, 2.0).iter().map(|x| 0.5 * x).collect());
            let target = hz * (semitones / 12.0).exp2();
            let impurity = impurity_db(&output, target);
            // Fast plays less than one wave of a bass at a time.
            let most = match shifting {
                Shifting::Fast if hz < 60.0 => -18.0,
                Shifting::Fast => -30.0,
                _ => -35.0,
            };
            assert!(
                impurity < most,
                "{shifting:?}: {hz} Hz by {semitones}: {impurity} dB beside the tone"
            );
        }
    }
}

#[test]
fn poly_shifts_every_note_of_a_chord() {
    let notes = [110.0, 138.59, 164.81];
    let chord: Vec<f32> = (0..(2.0 * RATE) as usize)
        .map(|i| notes.iter().map(|hz| 0.25 * (TAU * hz * i as f32 / RATE).sin()).sum())
        .collect();
    for (shifting, tolerance) in [(Shifting::Poly, 3.0), (Shifting::Fast, 5.0)] {
        let mut settings = all_off();
        settings.layers[0].pitch = (true, shifter(shifting, &[(12.0, 1.0)], 1.0));
        let output = run(&settings, chord.clone());
        for hz in notes {
            let shifted = tone_db(&output, 2.0 * hz);
            assert_near(shifted, gain_to_db(0.25), tolerance, &format!("{hz} Hz moved up"));
            assert!(tone_db(&output, hz) < shifted - 20.0, "{hz} Hz stays");
        }
    }
}

#[test]
fn wah_low_pass_cuts_steeply_opens_when_played_hard_and_moves_with_its_wave() {
    let mut settings = all_off();
    settings.layers[0].wah.0 = true;
    let wah = &mut settings.layers[0].wah.1;
    (wah.kind, wah.steep, wah.mover) = (WahKind::LowPass, true, WahMover::Position(0.0));
    (wah.low_hz, wah.high_hz, wah.resonance) = (400.0, 6_400.0, 0.7);
    (wah.sensitivity, wah.attack_ms, wah.release_ms) = (0.5, 2.0, 150.0);
    let loud = sawtooth(110.0, 1.5);
    let output = run(&settings, loud.clone());
    // 24 dB an octave: three octaves above the cutoff is down by about 70 dB, less the input's own
    // fall of 1/n.
    let removed = |output: &[f32], hz: f32| {
        (tone_db(&loud, hz) - tone_db(output, hz))
            - (tone_db(&loud, 110.0) - tone_db(output, 110.0))
    };
    assert!(removed(&output, 3_300.0) > 60.0, "highs down {} dB", removed(&output, 3_300.0));

    // A wave of two seconds a turn opens the filter in its first half and closes it in the second.
    let wah = &mut settings.layers[0].wah.1;
    (wah.wave, wah.rate_hz) = (0.5, 0.5);
    let moved = run(&settings, sawtooth(110.0, 2.0));
    let highs = |range: std::ops::Range<usize>| tone_db(&moved[range], 2_200.0);
    let (open, closed) = (highs(12_000..36_000), highs(60_000..84_000));
    assert!(open > closed + 30.0, "{open} dB open, {closed} dB closed");

    // A loud note opens the filter and a quiet one leaves it shut.
    let wah = &mut settings.layers[0].wah.1;
    (wah.wave, wah.mover) = (0.0, WahMover::Envelope { down: false });
    let opened = run(&settings, loud.clone());
    let quiet: Vec<f32> = loud.iter().map(|x| x * 0.01).collect();
    let shut = run(&settings, quiet);
    let bright = |output: &[f32]| tone_db(output, 2_200.0) - tone_db(output, 110.0);
    assert!(bright(&opened) > bright(&shut) + 30.0, "{} vs {}", bright(&opened), bright(&shut));
}

#[test]
fn synth_voice_plays_the_note_played_as_loud_as_played() {
    let mut settings = all_off();
    settings.layers[0].synth_voice.0 = true;
    let input: Vec<f32> = sine(220.0, 1.5).iter().map(|x| 0.3 * x).collect();
    let output = run(&settings, input.clone());
    // A saw on the same note: its second harmonic is 6 dB under the first, where the input has none.
    let first = tone_db(&output, 220.0);
    assert_near(tone_db(&output, 440.0) - first, -6.0, 1.5, "saw's second harmonic");
    // About as loud as the note played.
    let tail = output.len() / 2;
    assert_near(power_db(&output[tail..]), power_db(&input[tail..]), 2.0, "level");

    // An octave down it plays 110 Hz.
    settings.layers[0].synth_voice.1.octave = -1.0;
    let output = run(&settings, input.clone());
    assert!(tone_db(&output, 110.0) > tone_db(&output, 220.0) + 3.0, "an octave down");

    // Silence stays silent.
    let silent = run(&settings, vec![0.0; RATE as usize]);
    assert!(power_db(&silent) < -120.0, "plays with nothing played");
}

#[test]
fn synth_voice_decays_scoops_and_mellows_each_note() {
    let mut settings = all_off();
    settings.layers[0].synth_voice.0 = true;
    settings.layers[0].synth_voice.1.wave = synth_voice::Wave::Sine;
    let input: Vec<f32> = sine(220.0, 2.0).iter().map(|x| 0.3 * x).collect();
    let part = |output: &[f32], from: f32, seconds: f32| {
        output[(from * RATE) as usize..((from + seconds) * RATE) as usize].to_vec()
    };

    // Held, the note stays as loud as played; with a 1 s decay it falls about 60 dB a second.
    let held = run(&settings, input.clone());
    settings.layers[0].synth_voice.1.decay_seconds = 1.0;
    let decayed = run(&settings, input.clone());
    settings.layers[0].synth_voice.1.decay_seconds = f32::INFINITY;
    let fall =
        |output: &[f32]| power_db(&part(output, 0.4, 0.1)) - power_db(&part(output, 1.4, 0.1));
    assert_near(fall(&held), 0.0, 1.5, "held note");
    assert_near(fall(&decayed), 60.0, 8.0, "decayed note");

    // Scooped, the note starts flat and rises to pitch.
    settings.layers[0].synth_voice.1.scoop_cents = 200.0;
    let scooped = run(&settings, input.clone());
    settings.layers[0].synth_voice.1.scoop_cents = 0.0;
    let cents = |output: &[f32], from: f32| {
        1200.0 * (mean_hz(&part(output, from, 0.09)) / mean_hz(&part(&held, from, 0.09))).log2()
    };
    assert!(cents(&scooped, 0.03) < -30.0, "starts flat: {}", cents(&scooped, 0.03));
    assert_near(cents(&scooped, 0.5), 0.0, 3.0, "on pitch once settled");

    // The attack noise is there at the start of the note and gone once it rings.
    settings.layers[0].synth_voice.1.chiff = 1.0;
    let chiffed = run(&settings, input.clone());
    settings.layers[0].synth_voice.1.chiff = 0.0;
    let added: Vec<f32> = chiffed.iter().zip(&held).map(|(a, b)| a - b).collect();
    let start = power_db(&part(&added, 0.0, 0.1));
    assert!(start > -30.0, "attack noise: {start}");
    assert!(power_db(&part(&added, 1.0, 0.1)) < start - 60.0, "noise after the attack");

    // A tine is bright when struck and mellows to nearly a sine.
    settings.layers[0].synth_voice.1.wave = synth_voice::Wave::Tine;
    let tine = run(&settings, input);
    let bright = |from: f32| {
        let part = part(&tine, from, 0.1);
        tone_db_over(&part, 440.0) - tone_db_over(&part, 220.0)
    };
    assert!(bright(0.03) > bright(1.5) + 10.0, "mellows: {} then {}", bright(0.03), bright(1.5));
}

/// The synth voice's saw in the violin's body.
fn violin(dynamics: f32) -> Settings {
    let mut settings = all_off();
    settings.layers[0].synth_voice.0 = true;
    settings.layers[0].synth_voice.1.body = BodyKind::Violin;
    settings.layers[0].synth_voice.1.dynamics = dynamics;
    settings
}

#[test]
fn synth_voice_gets_brighter_when_played_harder() {
    let mut settings = violin(1.0);
    settings.layers[0].synth_voice.1.body = BodyKind::None;
    let bright = |settings: &Settings, level: f32| {
        let output = run(settings, sine(220.0, 1.5).iter().map(|x| level * x).collect());
        tone_db(&output, 1_760.0) - tone_db(&output, 220.0)
    };
    let (hard, soft) = (bright(&settings, 0.25), bright(&settings, 0.02));
    assert!(hard > soft + 15.0, "eighth harmonic at {hard} dB hard, {soft} dB soft");
    // Without Dynamics only the loudness changes.
    settings.layers[0].synth_voice.1.dynamics = 0.0;
    assert_near(bright(&settings, 0.25), bright(&settings, 0.02), 0.5, "fixed brightness");
}

#[test]
fn violin_body_stays_put_and_keeps_the_loudness() {
    let mut bare = violin(0.0);
    bare.layers[0].synth_voice.1.body = BodyKind::None;
    let notes = [196.0, 247.0, 294.0, 370.0, 440.0, 554.0, 659.0];
    let louder = notes.map(|hz| {
        let input: Vec<f32> = sine(hz, 1.0).iter().map(|x| 0.2 * x).collect();
        let [with, without] = [&violin(0.0), &bare].map(|settings| run(settings, input.clone()));
        power_db(&with[with.len() / 2..]) - power_db(&without[without.len() / 2..])
    });
    let mean = louder.iter().sum::<f32>() / louder.len() as f32;
    assert_near(mean, 0.0, 1.0, "loudness over all notes");
    let shape = |hz: f32, harmonic: f32| {
        let input: Vec<f32> = sine(hz, 1.0).iter().map(|x| 0.2 * x).collect();
        let [with, without] = [&violin(0.0), &bare].map(|settings| run(settings, input.clone()));
        tone_db(&with, hz * harmonic) - tone_db(&without, hz * harmonic)
    };
    // 2.5 kHz from two notes sounds alike, and stands out over 1.2 kHz.
    assert_near(shape(500.0, 5.0), shape(625.0, 4.0), 1.0, "the bridge");
    assert!(shape(500.0, 5.0) > shape(300.0, 4.0) + 3.0, "no bridge");
}

#[test]
fn changing_the_body_while_playing_does_not_click() {
    let mut settings = violin(0.5);
    let input: Vec<f32> = sine(220.0, 1.0).iter().map(|x| 0.2 * x).collect();
    let half = input.len() / 2;
    let mut chain = Chain::new(RATE);
    let mut output = vec![];
    settings.layers[0].synth_voice.1.wave = Wave::Sine;
    for (kind, part) in [(BodyKind::None, &input[..half]), (BodyKind::Violin, &input[half..])] {
        settings.layers[0].synth_voice.1.body = kind;
        let (mut left, mut right) = (part.to_vec(), part.to_vec());
        chain.process(&settings, &mut left, &mut right, None);
        output.extend(left);
    }
    let bend = |part: &[f32]| {
        part.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0, f32::max)
    };
    let around = bend(&output[half - 4_800..half + 9_600]);
    let steady =
        bend(&output[half - 9_600..half - 4_800]).max(bend(&output[output.len() - 4_800..]));
    assert!(around < 3.0 * steady, "bends by {around}, steady {steady}");
}

#[test]
fn sustainer_holds_a_note_until_it_is_muted() {
    let mut settings = all_off();
    settings.layers[0].sustainer.0 = true;
    settings.layers[0].sustainer.1.sustain = 1.0;
    // A plucked note dying away 26 dB a second, then damped at 1.2 s.
    let damped = (1.2 * RATE) as usize;
    let input: Vec<f32> = sine(196.0, 1.6)
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let t = i as f32 / RATE;
            let left = if i < damped { 1.0 } else { (-((i - damped) as f32) / 200.0).exp() };
            0.3 * x * (-3.0 * t).exp() * left
        })
        .collect();
    let output = run(&settings, input);
    let level =
        |from: f32, to: f32| power_db(&output[(from * RATE) as usize..(to * RATE) as usize]);
    let early = level(0.1, 0.2);
    assert_near(level(1.0, 1.1), early, 2.0, "held at the level picked");
    assert!(level(1.4, 1.6) < early - 50.0, "still ringing after the mute");
}

#[test]
fn sustainer_blooms_into_the_harmonic_and_freezes_a_chord() {
    let mut settings = all_off();
    settings.layers[0].sustainer = (
        true,
        SustainerSettings {
            sustain: 0.0,
            bloom: 1.0,
            harmonic: Harmonic::Octave,
            bloom_seconds: 0.5,
            freeze: false,
            freeze_level: 1.0,
        },
    );
    let input: Vec<f32> = sine(110.0, 2.0).iter().map(|x| 0.3 * x).collect();
    let output = run(&settings, input);
    assert!(tone_db(&output, 220.0) > tone_db(&output, 110.0) + 6.0, "the octave takes over");

    // Frozen while a note plays, it keeps sounding after the note stops.
    settings.layers[0].sustainer.1.bloom = 0.0;
    let mut chain = Chain::new(RATE);
    let mut left: Vec<f32> = sine(440.0, 0.5).iter().map(|x| 0.3 * x).collect();
    let mut right = left.clone();
    chain.process(&settings, &mut left, &mut right, None);
    settings.layers[0].sustainer.1.freeze = true;
    let mut left = vec![0.0; 2 * RATE as usize];
    let mut right = left.clone();
    chain.process(&settings, &mut left, &mut right, None);
    let held = tone_db(&left, 440.0);
    assert_near(held, tone_db(&sine(440.0, 1.0), 440.0) + 20.0 * 0.3f32.log10(), 4.0, "frozen");
}

#[test]
fn octaves_follow_every_note_of_a_chord_without_delay() {
    let notes = [110.0, 164.81, 220.0, 277.18];
    let chord: Vec<f32> = (0..(2.0 * RATE) as usize)
        .map(|i| notes.iter().map(|hz| 0.2 * (TAU * hz * i as f32 / RATE).sin()).sum())
        .collect();
    let mut settings = all_off();
    let levels = [(0.5, 1.0, 0.0), (0.25, 0.0, 1.0)];
    for (ratio, first, second) in levels {
        settings.layers[0].pitch = (true, octaves(PitchKind::Octaves, first, second, 0.0));
        let output = run(&settings, chord.clone());
        for hz in notes {
            let level = tone_db(&output, ratio * hz);
            assert_near(level, gain_to_db(0.2), 3.5, &format!("{hz} Hz times {ratio}"));
        }
        // Bands that hold two notes would play one between their octaves.
        for pair in notes.windows(2) {
            let between = tone_db(&output, ratio * 0.5 * (pair[0] + pair[1]));
            assert!(between < gain_to_db(0.2) - 20.0, "{between} dB between {pair:?}, {ratio}");
        }
    }
    let mut chain = Chain::new(RATE);
    let (mut left, mut right) = (chord.clone(), chord);
    chain.process(&settings, &mut left, &mut right, None);
    assert_eq!(chain.latency(), latency());

    // The octave of a low E comes up soon after the pick.
    settings.layers[0].pitch.1 = octaves(PitchKind::Octaves, 1.0, 0.0, 0.0);
    let output = run(&settings, sine(82.4, 1.0));
    let power = |from: usize| power_db(&output[from..from + RATE as usize / 41]);
    assert!(power(latency() + RATE as usize / 40) > power(RATE as usize / 2) - 3.0, "comes late");
}

#[test]
fn changing_the_type_of_pitch_does_not_click() {
    let input: Vec<f32> = sine(110.0, 4.0).iter().map(|x| 0.3 * x).collect();
    let kinds = [PitchKind::Shift, PitchKind::Octaves, PitchKind::Analog, PitchKind::Octaves];
    // The steepest slope while the types follow each other, each for this many samples.
    let steepest = |kinds: &[PitchKind]| {
        let mut settings = all_off();
        let mut chain = Chain::new(RATE);
        let mut output = Vec::new();
        for (part, kind) in input.chunks(6_111).zip(kinds.iter().cycle()) {
            settings.layers[0].pitch = (true, octaves(*kind, 0.5, 0.3, 0.7));
            settings.layers[0].pitch.1.octaves.tone_hz = 200.0;
            let (mut left, mut right) = (part.to_vec(), part.to_vec());
            chain.process(&settings, &mut left, &mut right, None);
            output.extend(left);
        }
        output[4_000..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
    };
    let steady = kinds.map(|kind| steepest(&[kind])).into_iter().fold(0.0, f32::max);
    let changing = steepest(&kinds);
    assert!(changing < 1.3 * steady, "a step of {changing}, {steady} without changes");
}

#[test]
fn analog_octaves_divide_the_note_by_two_and_four() {
    let mut settings = all_off();
    settings.layers[0].pitch = (true, octaves(PitchKind::Analog, 1.0, 0.0, 0.0));
    // A bridge pickup on a low E: the second harmonic louder than the note itself, decaying.
    let bridge: Vec<f32> = (0..(1.5 * RATE) as usize)
        .map(|i| {
            let t = i as f32 / RATE;
            let wave: f32 = [0.4, 1.0, 0.7, 0.5, 0.3]
                .iter()
                .enumerate()
                .map(|(h, a)| a * (TAU * 82.4 * (h + 1) as f32 * t).sin())
                .sum();
            0.05 * wave * (-1.5 * t).exp()
        })
        .collect();
    let output = run(&settings, bridge);
    let tail = |output: &[f32], hz: f32| tone_db(&output[..RATE as usize], hz);
    assert!(
        tail(&output, 41.2) > tail(&output, 82.4) + 6.0,
        "an octave under a bridge-pickup E: {} vs {}",
        tail(&output, 41.2),
        tail(&output, 82.4)
    );
    // A low E, with harmonics strong enough to add crossings of their own.
    let low: Vec<f32> = sawtooth(82.4, 1.5).iter().map(|x| 0.1 * x).collect();
    let output = run(&settings, low);
    assert!(tone_db(&output, 41.2) > tone_db(&output, 82.4) + 10.0, "an octave under a low E");
    let subharmonics = [61.8, 103.0].map(|hz| tone_db(&output, hz));
    for level in subharmonics {
        assert!(level < tone_db(&output, 41.2) - 15.0, "the divider stumbles: {subharmonics:?}");
    }
    let input: Vec<f32> = sawtooth(220.0, 1.5);
    let output = run(&settings, input.clone());
    assert!(tone_db(&output, 110.0) > tone_db(&output, 220.0) + 10.0, "an octave down");
    settings.layers[0].pitch.1 = octaves(PitchKind::Analog, 0.0, 1.0, 0.0);
    let output = run(&settings, input);
    assert!(tone_db(&output, 55.0) > tone_db(&output, 110.0) + 10.0, "two octaves down");

    // Noise under the floor doesn't make it buzz.
    let hiss: Vec<f32> = noise(3, RATE as usize).iter().map(|x| 0.0005 * x).collect();
    assert!(power_db(&run(&settings, hiss)) < -90.0, "buzzes on noise");
}

const RING_MOD: RingModSettings =
    RingModSettings { mode: RingMode::Ring, hz: 100.0, interval: None, feedback: 0.0, mix: 1.0 };

#[test]
fn ring_mod_follows_the_note() {
    let mut settings = all_off();
    // Multiplied by its own frequency, a tone becomes the octave above, whatever the note.
    settings.layers[0].ring_mod = (true, RingModSettings { interval: Some(0.0), ..RING_MOD });
    for hz in [110.0, 164.8, 440.0] {
        let input: Vec<f32> = sine(hz, 1.5).iter().map(|x| 0.5 * x).collect();
        let output = run(&settings, input);
        assert_near(tone_db(&output, 2.0 * hz), -12.0, 1.0, &format!("octave of {hz} Hz"));
        assert!(tone_db(&output, hz) < -40.0, "{hz} Hz itself");
    }
    // By an octave more it becomes a hollow sound of the odd harmonics.
    settings.layers[0].ring_mod.1.interval = Some(12.0);
    let input: Vec<f32> = sine(220.0, 1.5).iter().map(|x| 0.5 * x).collect();
    let output = run(&settings, input);
    assert_near(tone_db(&output, 220.0), -12.0, 1.0, "difference");
    assert_near(tone_db(&output, 660.0), -12.0, 1.0, "sum");
}

#[test]
fn shifter_feedback_climbs_and_stays_bounded() {
    let mut settings = all_off();
    settings.layers[0].ring_mod =
        (true, RingModSettings { mode: RingMode::ShiftUp, feedback: 0.95, ..RING_MOD });
    let output = run(&settings, sine(440.0, 3.0).iter().map(|x| 0.3 * x).collect());
    for step in 1..=5 {
        let level = tone_db(&output, 440.0 + 100.0 * step as f32);
        assert!(level > -20.0, "step {step} at {level} dB");
    }
    let peak = output.iter().fold(0.0f32, |most, x| most.max(x.abs()));
    assert!(peak < 6.0, "peaks at {peak}");
}

#[test]
fn ring_mod_makes_sum_and_difference_and_the_shifter_moves_by_hertz() {
    let mut settings = all_off();
    settings.layers[0].ring_mod = (true, RING_MOD);
    let input: Vec<f32> = sine(440.0, 1.5).iter().map(|x| 0.5 * x).collect();
    let output = run(&settings, input.clone());
    assert!(tone_db(&output, 340.0) > tone_db(&output, 440.0) + 30.0, "difference");
    assert!(tone_db(&output, 540.0) > tone_db(&output, 440.0) + 30.0, "sum");

    // Shifted, only one side is left: up 100 Hz is 540 Hz, with 340 Hz far below it.
    settings.layers[0].ring_mod.1.mode = RingMode::ShiftUp;
    let output = run(&settings, input.clone());
    let (up, down) = (tone_db(&output, 540.0), tone_db(&output, 340.0));
    assert!(up > down + 30.0, "shifted up: 540 Hz at {up}, 340 Hz at {down}");
    settings.layers[0].ring_mod.1.mode = RingMode::ShiftDown;
    let output = run(&settings, input);
    assert!(tone_db(&output, 340.0) > tone_db(&output, 540.0) + 30.0, "shifted down");
}

/// Plays `input` in pieces, each with its own settings from the given second on.
fn run_changing(input: &[f32], changes: &[(f32, &Settings)]) -> Vec<f32> {
    let mut chain = Chain::new(RATE);
    let mut output = Vec::new();
    for (index, (from, settings)) in changes.iter().enumerate() {
        let at = |seconds: f32| (seconds * RATE) as usize;
        let to = changes.get(index + 1).map_or(input.len(), |(next, _)| at(*next));
        let mut left = input[at(*from)..to].to_vec();
        let mut right = left.clone();
        chain.process(settings, &mut left, &mut right, None);
        output.extend(left);
    }
    output
}

#[test]
fn echoes_ring_out_when_the_delay_is_switched_off() {
    let mut on = all_off();
    on.layers[0].delay =
        (true, DelaySettings { seconds: 0.5, mix: 0.5, ..echoes(DelayKind::Digital, 0.5) });
    let mut off = on.clone();
    off.layers[0].delay.0 = false;
    // A preset without a delay also has other settings for it.
    off.layers[0].delay.1.seconds = 0.2;
    // One note before the switch and one after it.
    let mut input = vec![0.0; 8 * RATE as usize];
    for start in [0.1, 1.3] {
        for (index, x) in sine(440.0, 0.1).into_iter().enumerate() {
            input[(start * RATE) as usize + index] = 0.5 * x;
        }
    }
    let kept = run_changing(&input, &[(0.0, &on)]);
    let output = run_changing(&input, &[(0.0, &on), (0.9, &off)]);
    let part = |sound: &[f32], from: f32| {
        let start = latency() + (from * RATE) as usize;
        sound[start..start + 4_000].to_vec()
    };
    // The echoes still to come of the first note sound as if nothing had changed.
    for at in [1.1, 1.6, 2.1] {
        let pairs = part(&output, at).into_iter().zip(part(&kept, at));
        let apart = pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(apart < 1e-3, "{apart} apart at {at} s");
    }
    assert!(power_db(&part(&kept, 1.8)) > -30.0);
    assert!(power_db(&part(&output, 1.8)) < -80.0, "the new note has no echo");
    let own = (1.3 * RATE) as usize;
    let loudness = power_db(&input[own..own + 4_000]);
    assert_near(power_db(&part(&output, 1.3)), loudness, 0.1, "the new note itself");
    // Off again, it costs nothing and is quiet.
    assert!(power_db(&output[7 * RATE as usize..]) < -80.0);
}

#[test]
fn echoes_ring_out_when_their_layer_is_switched_off() {
    let mut on = all_off();
    let layer = &mut on.layers[0];
    layer.drive.0 = true;
    layer.delay =
        (true, DelaySettings { seconds: 0.5, mix: 0.5, ..echoes(DelayKind::Digital, 0.5) });
    layer.eq.0 = true;
    (layer.eq.1.low_db, layer.eq.1.high_db) = (6.0, -6.0);
    // The EQ shapes the echoes, too.
    let eq = layer.order.iter().position(|stage| *stage == Stage::Eq).unwrap();
    let delay = layer.order.iter().position(|stage| *stage == Stage::Delay).unwrap();
    layer.order[eq..=delay].rotate_left(1);
    let mut off = on.clone();
    off.layers[0].on = false;
    // One note before the switch, one after it, and one once it is back on.
    let mut input = vec![0.0; 14 * RATE as usize];
    for start in [0.1, 1.3, 12.5] {
        for (index, x) in sine(440.0, 0.1).into_iter().enumerate() {
            input[(start * RATE) as usize + index] = 0.5 * x;
        }
    }
    let kept = run_changing(&input, &[(0.0, &on)]);
    let output = run_changing(&input, &[(0.0, &on), (0.9, &off), (12.0, &on)]);
    let part = |sound: &[f32], from: f32| {
        let start = latency() + (from * RATE) as usize;
        sound[start..start + 4_000].to_vec()
    };
    for at in [1.1, 1.6, 2.1, 12.5, 13.0] {
        assert!(power_db(&part(&kept, at)) > -45.0);
        let pairs = part(&output, at).into_iter().zip(part(&kept, at));
        let apart = pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(apart < 2e-3, "{apart} apart at {at} s");
    }
    for at in [1.3, 1.8, 11.0] {
        assert!(power_db(&part(&output, at)) < -80.0, "nothing of the new note at {at} s");
    }
}

#[test]
fn a_layer_that_was_switched_off_stops_once_its_echoes_have_ended() {
    let mut on = all_off();
    on.layers[1].on = true;
    on.layers[1].delay.0 = false;
    on.layers[1].reverb = (true, ReverbSettings { decay_seconds: 1.0, ..REVERB });
    let mut off = on.clone();
    off.layers[1].on = false;
    let mut chain = Chain::new(RATE);
    let mut play = |settings: &Settings, seconds: f32, sound: f32| {
        let mut left: Vec<f32> = sine(440.0, seconds).iter().map(|x| sound * x).collect();
        let mut right = left.clone();
        chain.process(settings, &mut left, &mut right, None);
        chain.rings(settings)
    };
    assert!(play(&on, 0.5, 0.3));
    assert!(play(&off, 0.3, 0.3), "it still rings");
    assert!(!play(&off, 8.0, 0.3), "and ends though the guitar plays on");
    // One that would never end stops at once.
    on.layers[1].reverb.1.freeze = true;
    off.layers[1].reverb.1.freeze = true;
    assert!(play(&on, 0.5, 0.3));
    assert!(!play(&off, 0.1, 0.3));
}

/// Plays `input`, and from each of the given seconds on a new sound.
fn run_sounds(input: &[f32], sounds: &[(f32, &Settings)]) -> Vec<f32> {
    let mut chain = Chain::new(RATE);
    let mut output = Vec::new();
    for (index, (from, settings)) in sounds.iter().enumerate() {
        let at = |seconds: f32| (seconds * RATE) as usize;
        let to = sounds.get(index + 1).map_or(input.len(), |(next, _)| at(*next));
        chain.change_sound(0);
        let mut left = input[at(*from)..to].to_vec();
        let mut right = left.clone();
        chain.process(settings, &mut left, &mut right, None);
        output.extend(left);
    }
    output
}

#[test]
fn the_echoes_of_the_sound_before_ring_out_beside_the_new_ones() {
    let mut first = all_off();
    first.layers[0].delay =
        (true, DelaySettings { seconds: 0.5, mix: 0.5, ..echoes(DelayKind::Digital, 0.5) });
    let mut second = first.clone();
    second.layers[0].delay.1.seconds = 0.3;
    let note = |start: f32| {
        let mut input = vec![0.0; 6 * RATE as usize];
        for (index, x) in sine(440.0, 0.1).into_iter().enumerate() {
            input[(start * RATE) as usize + index] = 0.5 * x;
        }
        input
    };
    let (early, late) = (note(0.1), note(1.2));
    let both: Vec<f32> = early.iter().zip(&late).map(|(a, b)| a + b).collect();
    let output = run_sounds(&both, &[(0.0, &first), (0.9, &second)]);
    let old = run_sounds(&early, &[(0.0, &first)]);
    let new = run_sounds(&late, &[(0.0, &second)]);
    let apart = output.iter().zip(old.iter().zip(&new)).map(|(both, (a, b))| (both - a - b).abs());
    let apart = apart.fold(0.0, f32::max);
    assert!(apart < 2e-3, "{apart} apart from the two sounds by themselves");
    // The same echo in the next sound just goes on.
    let kept = run_sounds(&early, &[(0.0, &first), (0.9, &first)]);
    assert!(kept == old);
}

#[test]
fn going_through_sounds_quickly_does_not_click() {
    let sounds: Vec<Settings> = [0.5, 0.31, 0.22, 0.4, 0.13]
        .into_iter()
        .map(|seconds| {
            let mut settings = all_off();
            settings.layers[0].delay =
                (true, DelaySettings { seconds, mix: 0.5, ..echoes(DelayKind::Digital, 0.5) });
            settings.layers[0].reverb =
                (true, ReverbSettings { decay_seconds: 4.0 * seconds, ..REVERB });
            settings
        })
        .collect();
    let input: Vec<f32> = sine(220.0, 3.0).iter().map(|x| 0.2 * x).collect();
    // Sooner than an echo takes to fade out, and later.
    let at = [0.0, 1.0, 1.01, 1.5, 1.505];
    let changes: Vec<_> = at.into_iter().zip(&sounds).collect();
    let output = run_sounds(&input, &changes);
    // A click has far more above the note than the note itself does.
    let bends = |sound: &[f32]| {
        sound.windows(3).map(|w| (w[0] - 2.0 * w[1] + w[2]).abs()).fold(0.0, f32::max)
    };
    let steady = bends(&run_sounds(&input, &[(0.0, &sounds[0])])[RATE as usize / 2..]);
    let changing = bends(&output[(0.9 * RATE) as usize..]);
    assert!(changing < 3.0 * steady, "{changing} against {steady}");
}

#[test]
fn a_reverb_rings_out_unless_it_would_never_end() {
    let mut on = all_off();
    on.layers[0].reverb = (true, ReverbSettings { decay_seconds: 2.0, ..REVERB });
    let mut input = sine(440.0, 0.5);
    input.resize(3 * RATE as usize, 0.0);
    let after = |on: &Settings, seconds: f32| {
        let mut off = on.clone();
        off.layers[0].reverb.0 = false;
        let output = run_changing(&input, &[(0.0, on), (0.6, &off)]);
        let start = latency() + ((0.6 + seconds) * RATE) as usize;
        power_db(&output[start..start + 4_800])
    };
    let (soon, late) = (after(&on, 0.1), after(&on, 1.1));
    assert!(soon > -45.0, "{soon} dB soon after");
    // Two seconds take it down by 60 dB.
    assert_near(late, soon - 30.0, 6.0, "a second later");
    on.layers[0].reverb.1.freeze = true;
    assert!(after(&on, 0.1) < -100.0, "a frozen tail stops with the switch");
}

#[test]
fn layers_with_ranges_add_up_to_the_original() {
    let mut settings = all_off();
    for (layer, (lowest, highest)) in settings.layers.iter_mut().zip([
        (None, Some(200.0)),
        (Some(200.0), Some(1_500.0)),
        (Some(1_500.0), None),
    ]) {
        layer.on = true;
        layer.delay.0 = false;
        layer.reverb.0 = false;
        layer.range = Range { lowest, highest };
    }
    for hz in [50.0, 200.0, 550.0, 1_500.0, 6_000.0] {
        let level = tone_db(&run(&settings, sine(hz, 1.0)), hz);
        assert_near(level, 0.0, 0.05, &format!("{hz} Hz in three layers"));
    }
    // Each on its own hears only its part, 24 dB less an octave away and 6 at the edge.
    settings.layers[0].solo = true;
    for (hz, expected) in [(50.0, 0.0), (200.0, -6.0), (800.0, -48.0)] {
        assert_near(tone_db(&run(&settings, sine(hz, 1.0)), hz), expected, 1.0, "the lows alone");
    }
    // A layer that hears everything still fits the others.
    settings.layers[0].solo = false;
    settings.layers[0].range = Range::default();
    settings.layers[1].mute = true;
    settings.layers[2].range = Range { lowest: None, highest: None };
    settings.layers[1].range = Range { lowest: Some(700.0), highest: None };
    let level = tone_db(&run(&settings, sine(700.0, 1.0)), 700.0);
    assert_near(level, 6.0, 0.1, "two whole layers");
}

#[test]
fn reverb_freeze_holds_the_tail_and_shimmer_raises_it_an_octave() {
    let mut settings = all_off();
    settings.layers[0].reverb =
        (true, ReverbSettings { decay_seconds: 3.0, damping: 0.3, ..REVERB });
    let note: Vec<f32> = sine(440.0, 0.3).iter().map(|x| 0.3 * x).collect();
    let tail_after = |settings: &mut Settings, freeze_from: Option<usize>| {
        let mut chain = Chain::new(RATE);
        let mut left = note.clone();
        left.resize(4 * RATE as usize, 0.0);
        let mut right = left.clone();
        let split = freeze_from.unwrap_or(left.len());
        let (first_left, rest_left) = left.split_at_mut(split);
        let (first_right, rest_right) = right.split_at_mut(split);
        chain.process(settings, first_left, first_right, None);
        settings.layers[0].reverb.1.freeze = freeze_from.is_some();
        chain.process(settings, rest_left, rest_right, None);
        settings.layers[0].reverb.1.freeze = false;
        left
    };

    // Frozen half a second in, the tail is as loud three seconds later.
    let frozen = tail_after(&mut settings, Some(RATE as usize / 2));
    let level =
        |from: f32, to: f32| power_db(&frozen[(from * RATE) as usize..(to * RATE) as usize]);
    assert_near(level(3.5, 4.0), level(0.6, 1.1), 3.0, "frozen tail");

    // With shimmer the tail holds the octave above the note.
    let plain = tail_after(&mut settings, None);
    settings.layers[0].reverb.1.shimmer = 1.0;
    let shimmered = tail_after(&mut settings, None);
    let octave = |output: &[f32]| tone_db(&output[..2 * RATE as usize], 880.0);
    assert!(
        octave(&shimmered) > octave(&plain) + 10.0,
        "{} vs {}",
        octave(&shimmered),
        octave(&plain)
    );

    // Frozen with full shimmer, loud noise still can't build up without end.
    settings.layers[0].reverb.1.decay_seconds = 20.0;
    let mut chain = Chain::new(RATE);
    let (mut left, mut right) = (noise(5, RATE as usize), noise(6, RATE as usize));
    chain.process(&settings, &mut left, &mut right, None);
    settings.layers[0].reverb.1.freeze = true;
    let (mut left, mut right) = (vec![0.0; 10 * RATE as usize], vec![0.0; 10 * RATE as usize]);
    chain.process(&settings, &mut left, &mut right, None);
    let loudest = left.iter().fold(0.0f32, |most, x| most.max(x.abs()));
    assert!(loudest.is_finite() && loudest < 4.0, "built up to {loudest}");
}

#[test]
fn glitch_repeats_reverses_or_stops_the_last_slice_while_held() {
    let slice = 4_800; // 0.1 s
    let mut settings = all_off();
    settings.layers[0].glitch = (
        true,
        GlitchSettings {
            mode: GlitchMode::Stutter,
            hold: false,
            slice_seconds: slice as f32 / RATE,
            stop_seconds: 0.4,
        },
    );
    // Held half a second in, while the input goes on to other sound.
    let input = noise(7, RATE as usize);
    let held_from = RATE as usize / 2;
    let play = |settings: &mut Settings| {
        let mut chain = Chain::new(RATE);
        let (mut left, mut right) = (input.clone(), input.clone());
        settings.layers[0].glitch.1.hold = false;
        let (before_left, after_left) = left.split_at_mut(held_from);
        let (before_right, after_right) = right.split_at_mut(held_from);
        chain.process(settings, before_left, before_right, None);
        settings.layers[0].glitch.1.hold = true;
        chain.process(settings, after_left, after_right, None);
        left
    };
    let caught = &input[held_from - slice..held_from];
    let middle = slice / 2;

    // Away from the faded edges, each repeat is the slice, and so is the next one.
    let output = play(&mut settings);
    for repeat in 1..3 {
        let at = latency() + held_from + repeat * slice + middle;
        assert_near(output[at], caught[middle], 1e-4, &format!("stutter repeat {repeat}"));
    }

    settings.layers[0].glitch.1.mode = GlitchMode::Reverse;
    let output = play(&mut settings);
    let at = latency() + held_from + slice + middle;
    assert_near(output[at], caught[slice - 1 - middle], 1e-4, "reversed");

    // A stopped tape goes quiet: its last sample, held, has no sound left in it.
    settings.layers[0].glitch.1.mode = GlitchMode::TapeStop;
    let tone: Vec<f32> = sine(440.0, 1.0).iter().map(|x| 0.5 * x).collect();
    let mut chain = Chain::new(RATE);
    let (mut left, mut right) = (tone.clone(), tone.clone());
    settings.layers[0].glitch.1.hold = true;
    chain.process(&settings, &mut left, &mut right, None);
    let stopped = &left[(0.6 * RATE) as usize..];
    let wobble = stopped.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(wobble < 1e-3, "still moving by {wobble} once stopped");
    // Halfway through stopping it plays about half as fast, so it crosses zero half as often.
    let crossings = |part: &[f32]| part.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
    let halfway = crossings(&left[(0.18 * RATE) as usize..(0.22 * RATE) as usize]) as f32;
    let played = crossings(&tone[..(0.04 * RATE) as usize]) as f32;
    assert_near(halfway / played, 0.5, 0.15, "speed halfway through stopping");
}

#[test]
fn harmony_keeps_to_the_key() {
    // A major third above D is F#, which C major doesn't have: there it becomes F.
    let mut settings = all_off();
    let major = Scale { key: 0, notes: 0b1010_1011_0101 };
    let mut pitch = shifter(Shifting::Mono, &[(4.0, 1.0)], 1.0);
    pitch.scale = Some(major);
    settings.layers[0].pitch = (true, pitch);
    let d = sine(293.66, 1.5);
    let output = run(&settings, d.clone());
    assert!(tone_db(&output, 349.23) > tone_db(&output, 369.99) + 20.0, "F in C major");

    // In D major the F# stays.
    settings.layers[0].pitch.1.scale = Some(Scale { key: 2, ..major });
    let output = run(&settings, d);
    assert!(tone_db(&output, 369.99) > tone_db(&output, 349.23) + 20.0, "F# in D major");
}

fn rotary(speed: RotarySpeed) -> RotarySettings {
    RotarySettings {
        speed,
        ramp_ms: 700.0,
        drive_db: 0.0,
        distance: 0.0,
        spread: 1.0,
        depth: 1.0,
        mix: 1.0,
    }
}

/// The layer with nothing on but this modulation.
fn modulated(settings: ModulatorSettings) -> Settings {
    let mut all = all_off();
    all.layers[0].modulator = (true, settings);
    all
}

/// Loudness in 5 ms steps over the last two seconds.
fn envelope(samples: &[f32]) -> Vec<f32> {
    samples[samples.len() - 2 * RATE as usize..]
        .chunks(240)
        .map(|chunk| (chunk.iter().map(|x| x * x).sum::<f32>() / chunk.len() as f32).sqrt())
        .collect()
}

fn swing(envelope: &[f32]) -> f32 {
    let (low, high) = envelope.iter().fold((f32::MAX, 0.0f32), |(l, h), x| (l.min(*x), h.max(*x)));
    high / low
}

/// How often the loudness rises through its average, a second.
fn turns(envelope: &[f32]) -> f32 {
    let mean = envelope.iter().sum::<f32>() / envelope.len() as f32;
    envelope.windows(2).filter(|w| w[0] < mean && w[1] >= mean).count() as f32 / 2.0
}

#[test]
fn rotary_swirls_the_highs_more_than_the_lows_and_speeds_up() {
    let tone = |settings: RotarySettings, hz: f32| {
        let settings = modulated(ModulatorSettings::Rotary(settings));
        run_stereo(&settings, sine(hz, 3.0), sine(hz, 3.0)).map(|side| envelope(&side))
    };
    let fast = rotary(RotarySpeed::Fast);
    let [left, right] = tone(fast.clone(), 2_000.0);
    assert!(swing(&left) > 2.0, "horn swirl {}", swing(&left));
    // Ripple near the average adds the odd extra crossing.
    assert_near(turns(&left), 6.7, 1.5, "horn turns fast");
    let together: f32 = left.iter().zip(&right).map(|(l, r)| l * r).sum::<f32>();
    let apart: f32 = left.iter().map(|l| l * l).sum::<f32>();
    assert!(together < apart, "the sides swirl against each other");

    let [lows, _] = tone(fast.clone(), 100.0);
    assert!(swing(&lows) < swing(&left), "drum swirls less than horn");

    let [slow, _] = tone(rotary(RotarySpeed::Slow), 2_000.0);
    assert!(turns(&slow) < 1.5, "slow turns {}", turns(&slow));

    let [far, _] = tone(RotarySettings { distance: 1.0, ..fast.clone() }, 2_000.0);
    assert!(swing(&far) < 0.8 * swing(&left), "distance evens it: {}", swing(&far));

    let [left, right] = tone(RotarySettings { spread: 0.0, ..fast }, 2_000.0);
    assert!(left.iter().zip(&right).all(|(l, r)| (l - r).abs() < 1e-6), "both hear the same");
}

#[test]
fn rotary_brakes_and_growls() {
    let mut settings = modulated(ModulatorSettings::Rotary(rotary(RotarySpeed::Fast)));
    let mut chain = Chain::new(RATE);
    let mut play = |settings: &Settings, seconds: f32| {
        let mut left = sine(2_000.0, seconds);
        let mut right = left.clone();
        chain.process(settings, &mut left, &mut right, None);
        left
    };
    play(&settings, 1.0);
    let braked = RotarySettings { ramp_ms: 100.0, ..rotary(RotarySpeed::Brake) };
    settings.layers[0].modulator.1 = ModulatorSettings::Rotary(braked);
    let stopped = swing(&envelope(&play(&settings, 5.0)));
    assert!(stopped < 1.05, "still swings by {stopped}");

    let third = |drive_db| {
        let settings = RotarySettings { drive_db, depth: 0.0, ..rotary(RotarySpeed::Slow) };
        let output = run(&modulated(ModulatorSettings::Rotary(settings)), sine(300.0, 1.0));
        tone_db(&output, 900.0) - tone_db(&output, 300.0)
    };
    assert!(third(0.0) < -60.0, "clean without drive: {}", third(0.0));
    assert!(third(20.0) > -20.0, "drive growls: {}", third(20.0));
}

/// An amp setting with the knobs in the middle.
fn amp(kind: AmpKind, gain_db: f32, master_db: f32) -> (bool, AmpSettings) {
    let settings = AmpSettings {
        kind,
        gain_db,
        low_cut_octaves: 0.0,
        bias: 0.0,
        bass_db: 0.0,
        mid_db: 0.0,
        treble_db: 0.0,
        presence_db: 0.0,
        master_db,
        sag: 1.0,
        bright: 0.0,
        level_db: 0.0,
        mix: 1.0,
        capture: Default::default(),
    };
    (true, settings)
}

#[test]
fn the_bright_switch_matters_less_the_higher_the_gain() {
    // Far too quiet to clip.
    let lifted = |gain_db, hz: f32| {
        let level = |bright| {
            let mut settings = all_off();
            settings.layers[0].amp = amp(AmpKind::Clean, gain_db, 0.0);
            settings.layers[0].amp.1.bright = bright;
            tone_db(&run(&settings, quietly(1e-4, sine(hz, 1.0))), hz)
        };
        level(1.0) - level(0.0)
    };
    assert_near(lifted(0.0, 6_000.0), 12.0, 1.0, "highs at low gain");
    assert_near(lifted(20.0, 6_000.0), 6.0, 1.0, "highs halfway");
    assert_near(lifted(40.0, 6_000.0), 0.0, 0.1, "highs at full gain");
    assert!(lifted(0.0, 200.0) < 1.0, "lows");
}

const AMPS: [AmpKind; 6] = [
    AmpKind::Clean,
    AmpKind::Crunch,
    AmpKind::HighGain,
    AmpKind::Bass,
    AmpKind::Chime,
    AmpKind::Modern,
];

#[test]
fn amp_keeps_its_loudness_and_follows_dying_notes() {
    let input = plucks(3.0);
    for kind in AMPS {
        for gain_db in [0.0, 20.0, 40.0] {
            for master_db in [0.0, 24.0] {
                let what = format!("{} at {gain_db} dB into {master_db} dB", kind as u8);
                let mut settings = all_off();
                settings.layers[0].amp = amp(kind, gain_db, master_db);
                let output = run(&settings, input.clone());
                assert_near(power_db(&output) - power_db(&input), 0.0, 6.0, &what);
                let silenced = output
                    .chunks(480)
                    .zip(input.chunks(480))
                    .skip(10)
                    .filter(|(output, input)| power_db(input) > -40.0 && power_db(output) < -46.0)
                    .count();
                assert_eq!(silenced, 0, "{what}: notes cut off");
            }
        }
    }
}

#[test]
fn amps_break_up_in_order_and_with_the_playing() {
    // How far the harmonics stand below the note, played at this level.
    let dirt = |kind, level: f32| {
        let mut settings = all_off();
        settings.layers[0].amp = amp(kind, 18.0, 6.0);
        let output = run(&settings, sine(220.0, 1.0).iter().map(|x| x * level).collect());
        let harmonics: f32 =
            (2..8).map(|n| 10f32.powf(tone_db(&output, 220.0 * n as f32) / 10.0)).sum();
        10.0 * harmonics.log10() - tone_db(&output, 220.0)
    };
    let [clean, crunch, high_gain, ..] = AMPS.map(|kind| dirt(kind, 0.15));
    assert!(clean < -20.0, "clean at {clean} dB");
    assert!(crunch > clean + 6.0, "crunch at {crunch} dB, clean at {clean} dB");
    assert!(high_gain > crunch, "high gain at {high_gain} dB, crunch at {crunch} dB");
    let soft = dirt(AmpKind::Crunch, 0.015);
    assert!(soft < crunch - 10.0, "crunch at {soft} dB when played softly, {crunch} dB when not");
}

#[test]
fn amp_tone_knobs_move_their_band() {
    // Quiet and clean, so that clipping doesn't hide the change.
    let level = |hz: f32, change: fn(&mut AmpSettings)| {
        let mut settings = all_off();
        settings.layers[0].amp = amp(AmpKind::Clean, 0.0, 0.0);
        change(&mut settings.layers[0].amp.1);
        tone_db(&run(&settings, sine(hz, 1.0).iter().map(|x| x * 0.01).collect()), hz)
    };
    let gained = |hz, change| level(hz, change) - level(hz, |_| ());
    assert_near(gained(50.0, |amp| amp.bass_db = 6.0), 6.0, 1.0, "bass");
    assert_near(gained(500.0, |amp| amp.mid_db = 6.0), 6.0, 0.5, "mid");
    assert_near(gained(8_000.0, |amp| amp.treble_db = 6.0), 6.0, 1.0, "treble");
}

#[test]
fn amp_gives_way_under_a_loud_note() {
    let mut settings = all_off();
    settings.layers[0].amp = amp(AmpKind::Crunch, 30.0, 18.0);
    let mut input = vec![0.0; (0.2 * RATE) as usize];
    input.extend(sine(220.0, 1.0).iter().map(|x| x * 0.3));
    let output = run(&settings, input);
    let level =
        |from: f32, to: f32| power_db(&output[(from * RATE) as usize..(to * RATE) as usize]);
    let dip = level(0.21, 0.23) - level(0.8, 1.0);
    assert!(dip > 1.0 && dip < 4.0, "gives way by {dip} dB");
}

#[test]
fn amp_adds_no_aliasing() {
    let mut settings = all_off();
    settings.layers[0].amp = amp(AmpKind::HighGain, 30.0, 6.0);
    let output = run(&settings, sine(5_000.0, 1.0).iter().map(|x| x * 0.3).collect());
    // The harmonics at 5 kHz steps fold back onto multiples of 1 kHz between them.
    for hz in [1_000.0, 2_000.0, 3_000.0, 4_000.0, 7_000.0, 8_000.0] {
        let alias = tone_db(&output, hz) - tone_db(&output, 5_000.0);
        assert!(alias < -50.0, "{alias} dB at {hz} Hz");
    }
}

#[test]
fn microphone_and_presence_move_the_highs() {
    let level = |hz: f32, settings: &Settings| {
        tone_db(&run(settings, sine(hz, 1.0).iter().map(|x| x * 0.01).collect()), hz)
    };
    // Against the body, how bright the cabinet is with the microphone there.
    let bright = |mic: f32| {
        let mut settings = all_off();
        settings.layers[0].cabinet.0 = true;
        settings.layers[0].cabinet.1.mic.place = mic;
        level(4_000.0, &settings) - level(300.0, &settings)
    };
    let [middle, halfway, edge] = [0.0, 0.5, 1.0].map(bright);
    assert!(middle > halfway + 3.0 && halfway > edge + 3.0, "{middle}, {halfway}, {edge} dB");

    let top = |presence_db: f32| {
        let mut settings = all_off();
        settings.layers[0].amp = amp(AmpKind::Clean, 0.0, 0.0);
        settings.layers[0].amp.1.presence_db = presence_db;
        level(9_000.0, &settings)
    };
    assert_near(top(6.0) - top(0.0), 6.0, 0.5, "presence");
}

#[test]
fn microphones_differ_in_kind_and_distance_and_blend() {
    let level = |hz: f32, change: &dyn Fn(&mut CabinetSettings)| {
        let mut settings = all_off();
        settings.layers[0].cabinet.0 = true;
        change(&mut settings.layers[0].cabinet.1);
        tone_db(&run(&settings, sine(hz, 1.0).iter().map(|x| x * 0.01).collect()), hz)
    };
    let of = |kind: MicKind, distance: f32| {
        [90.0, 800.0, 6_000.0]
            .map(|hz| level(hz, &|cabinet| cabinet.mic = Mic { kind, place: 0.5, distance }))
    };
    let dynamic = of(MicKind::Dynamic, 0.0);
    let ribbon = of(MicKind::Ribbon, 0.0);
    let condenser = of(MicKind::Condenser, 0.0);
    let far = of(MicKind::Dynamic, 1.0);
    assert!(ribbon[0] > dynamic[0] + 1.0 && ribbon[2] < dynamic[2] - 4.0, "{ribbon:?}");
    assert!(condenser[2] > dynamic[2] + 4.0, "{condenser:?} against {dynamic:?}");
    assert!(far[0] - far[1] < dynamic[0] - dynamic[1] - 1.0, "{far:?} against {dynamic:?}");

    // Two microphones on one speaker add up without holes: between the two all the way up.
    for hz in [120.0, 400.0, 1_500.0, 3_000.0] {
        let alone = |kind| level(hz, &|c| c.mic = Mic { kind, place: 0.5, distance: 0.0 });
        let (one, other) = (alone(MicKind::Dynamic), alone(MicKind::Ribbon));
        let both = level(hz, &|cabinet| {
            cabinet.second_mic = Some(Mic { kind: MicKind::Ribbon, place: 0.5, distance: 0.0 });
            cabinet.blend = 0.5;
        });
        let (low, high) = (one.min(other) - 1.0, one.max(other) + 0.5);
        assert!((low..high).contains(&both), "{both} dB of {one} and {other} at {hz} Hz");
    }
}

#[test]
fn cabinet_takes_the_fizz_off_drive() {
    let mut settings = all_off();
    settings.layers[0].drive.0 = true;
    settings.layers[0].drive.1.drive_db = 30.0;
    let raw = run(&settings, sawtooth(110.0, 1.5));
    settings.layers[0].cabinet.0 = true;
    let cabbed = run(&settings, sawtooth(110.0, 1.5));
    // Relative to the body of the note, the top above the speaker's range drops far.
    let top = |output: &[f32]| tone_db(output, 9_900.0) - tone_db(output, 330.0);
    assert!(top(&cabbed) < top(&raw) - 25.0, "{} vs {}", top(&cabbed), top(&raw));
}

#[test]
fn sustainer_holds_quietly_played_notes_too() {
    let mut settings = all_off();
    settings.layers[0].sustainer.0 = true;
    settings.layers[0].sustainer.1.sustain = 1.0;
    // Played at -34 dB, as a guitar into an interface with modest gain, fading 15 dB a second.
    let input: Vec<f32> = sine(196.0, 2.5)
        .iter()
        .enumerate()
        .map(|(i, x)| 0.02 * x * 10f32.powf(-0.75 * i as f32 / RATE))
        .collect();
    let output = run(&settings, input);
    let level =
        |from: f32, to: f32| power_db(&output[(from * RATE) as usize..(to * RATE) as usize]);
    assert_near(level(2.2, 2.4), level(0.1, 0.3), 3.0, "still held after two seconds");
}

#[test]
fn sequencer_steps_the_pitch_in_time() {
    let mut settings = all_off();
    settings.layers[0].sequencer.0 = true;
    // Octaves, half a second a step: up an octave from 0.5 s, back down from 1 s.
    settings.layers[0].sequencer.1.steps = Steps::new(&[0, 12]);
    settings.layers[0].sequencer.1.rate_hz = 2.0;
    let output = run(&settings, sine(220.0, 1.5));
    let second = RATE as usize;
    let up = &output[..second];
    assert!(tone_db(up, 440.0) > tone_db(up, 220.0) + 20.0, "second step an octave up");
    let back = &output[..output.len()];
    assert!(tone_db(back, 220.0) > tone_db(back, 440.0) + 20.0, "back to the played note");
}

#[test]
fn harmony_voices_play_beside_the_original() {
    for shifting in SHIFTINGS {
        let mut settings = all_off();
        settings.layers[0].pitch =
            (true, shifter(shifting, &[(7.0, 1.0), (-12.0, 0.5), (12.0, 0.0)], 0.5));
        let output = run(&settings, sine(220.0, 1.5));
        let original = tone_db(&output, 220.0);
        assert_near(tone_db(&output, 329.63) - original, 0.0, 2.5, "fifth beside the original");
        assert_near(tone_db(&output, 110.0) - original, -6.0, 2.5, "octave down at half level");
        assert!(tone_db(&output, 440.0) - original < -20.0, "a voice at level 0 is silent");
    }
}

/// The host lines the track up by the latency the plugin reports, so it must be exact.
#[test]
fn poly_reports_the_delay_it_adds() {
    for (shifting, least) in [(Shifting::Poly, 4_096), (Shifting::Fast, 1_024)] {
        let mut settings = all_off();
        settings.layers[0].pitch = (true, shifter(shifting, &[(0.0, 1.0)], 1.0));
        let input = noise(6, RATE as usize);
        let mut chain = Chain::new(RATE);
        let (mut left, mut right) = (input.clone(), input.clone());
        chain.process(&settings, &mut left, &mut right, None);
        let latency = chain.latency();
        assert_eq!(latency, latency_off() + least);
        // The vocoder rebuilds unshifted sound almost exactly.
        let settled = RATE as usize / 4;
        let error: Vec<f32> = left[settled..]
            .iter()
            .zip(&input[settled - latency..])
            .map(|(output, input)| output - input)
            .collect();
        let difference = power_db(&error) - power_db(&input);
        assert!(difference < -25.0, "differs from the delayed input by {difference} dB");
    }
}

fn latency_off() -> usize {
    latency()
}

#[test]
fn swell_fades_each_note_in() {
    let mut settings = all_off();
    settings.layers[0].swell = (true, SwellSettings { threshold_db: -50.0, attack_ms: 150.0 });
    let input = plucks(2.0);
    let output = run(&settings, input.clone());
    for note in 1..4 {
        swell_check(&input, &output, note, true);
    }

    // Compression and drive even out the plucks, but the swell listens to them as played.
    settings.layers[0].compressor.0 = true;
    settings.layers[0].compressor.1.threshold_db = -40.0;
    settings.layers[0].compressor.1.ratio = 20.0;
    settings.layers[0].drive.0 = true;
    let output = run(&settings, input.clone());
    for note in 1..4 {
        swell_check(&input, &output, note, false);
    }

    // Noise left when the notes have died away is shut out.
    let mut input = plucks(1.0);
    let noise = 0.0005; // -66 dB
    input.extend((0..RATE as usize).map(|i| if i % 2 == 0 { noise } else { -noise }));
    let output = run(&settings, input.clone());
    let tail = output.len() - (0.2 * RATE) as usize;
    let shut = power_db(&output[tail..]) - power_db(&input[tail..]);
    assert!(shut < -40.0, "noise between notes only {shut} dB quieter");
}

#[test]
fn swell_fades_the_last_note_out_before_the_next_pick() {
    let mut settings = all_off();
    settings.layers[0].swell = (true, SwellSettings { threshold_db: -50.0, attack_ms: 150.0 });
    let input = plucks(1.0);
    let output = run(&settings, input);
    // Just before the second pick arrives the first note is already gone, without a jump.
    let pick = RATE as usize / 2 + latency() + swell::lookahead(RATE);
    let before = &output[pick - 10..pick];
    let loudest = before.iter().fold(0.0f32, |most, x| most.max(x.abs()));
    assert!(loudest < 0.01, "the last note is still at {loudest} as the pick arrives");
    let steps = output[pick - 300..pick].windows(2).map(|w| (w[1] - w[0]).abs());
    let biggest = steps.fold(0.0f32, f32::max);
    assert!(biggest < 0.05, "the fade jumps by {biggest}");
}

/// A rich guitar note with a voice on the sidechain.
fn run_keyed(settings: &Settings, input: Vec<f32>, voice: &[f32]) -> Vec<f32> {
    let (mut left, mut right) = (input.clone(), input);
    Chain::new(RATE).process(settings, &mut left, &mut right, Some([voice, voice]));
    left
}

fn sawtooth(hz: f32, seconds: f32) -> Vec<f32> {
    let phase = |i: usize| (i as f64 * f64::from(hz) / f64::from(RATE)).fract() as f32;
    (0..(seconds * RATE) as usize).map(|i| 0.5 * (2.0 * phase(i) - 1.0)).collect()
}

fn plain_vocoder() -> VocoderSettings {
    VocoderSettings {
        response_ms: 10.0,
        hiss: 0.0,
        gate_db: -60.0,
        fine: false,
        clarity: 0.0,
        formant: 0.0,
        mix: 1.0,
    }
}

#[test]
fn clarity_lets_a_dull_guitar_speak() {
    let mut settings = all_off();
    let level = |settings: &Settings, voice: &[f32], hz: f32| {
        // Hardly any overtones, like a neck pickup with its tone down.
        tone_db(&run_keyed(settings, sine(110.0, 1.5), voice), hz)
    };
    // An i, whose second formant is the 25th harmonic of this note.
    let (low, high) = (sine(330.0, 1.5), sine(2_750.0, 1.5));
    let voice: Vec<f32> = low.iter().zip(high).map(|(low, high)| 0.3 * low + 0.2 * high).collect();
    settings.layers[0].vocoder = (true, plain_vocoder());
    let dull = level(&settings, &voice, 2_750.0);
    settings.layers[0].vocoder.1.clarity = 1.0;
    let clear = level(&settings, &voice, 2_750.0);
    assert!(clear > dull + 40.0 && clear > -45.0, "{dull} dB, clear {clear} dB");

    // An s is noise, as the guitar can't play one.
    let highs = Coefficients::high_pass(RATE, 4_000.0, BUTTERWORTH_Q);
    let mut filter = Svf::default();
    let hiss: Vec<f32> =
        noise(5, 72_000).into_iter().map(|x| 0.2 * filter.process(&highs, x)).collect();
    let output = run_keyed(&settings, sine(110.0, 1.5), &hiss);
    let tail = &output[36_000..];
    // The bands end at 7.5 kHz, which leaves out most of this one.
    assert!(power_db(tail) > power_db(&hiss) - 15.0, "s at {} dB", power_db(tail));
    assert!(tone_db(&output, 4_950.0) < power_db(tail) - 15.0, "a note in the s");
}

#[test]
fn formant_moves_the_vowels_and_not_the_notes() {
    let mut settings = all_off();
    let voice: Vec<f32> = sine(880.0, 1.5).iter().map(|x| 0.3 * x).collect();
    for fine in [false, true] {
        for (formant, loudest) in [(0.0, 880.0), (12.0, 1_760.0), (-12.0, 440.0)] {
            settings.layers[0].vocoder =
                (true, VocoderSettings { fine, formant, ..plain_vocoder() });
            let output = run_keyed(&settings, sawtooth(110.0, 1.5), &voice);
            for other in [440.0, 880.0, 1_760.0].into_iter().filter(|hz| *hz != loudest) {
                let (peak, other) = (tone_db(&output, loudest), tone_db(&output, other));
                assert!(peak > other + 10.0, "{formant} st: {peak} dB, elsewhere {other} dB");
            }
        }
    }
}

#[test]
fn changing_the_bands_does_not_click() {
    let mut chain = Chain::new(RATE);
    let mut settings = all_off();
    let (guitar, voice) = (sine(110.0, 2.0), sine(440.0, 2.0));
    let mut output = Vec::new();
    for (index, (guitar, voice)) in guitar.chunks(9_600).zip(voice.chunks(9_600)).enumerate() {
        let vocoder = VocoderSettings { fine: index % 2 == 1, ..plain_vocoder() };
        settings.layers[0].vocoder = (true, vocoder);
        let mut left: Vec<f32> = guitar.iter().map(|x| 0.5 * x).collect();
        let mut right = left.clone();
        let voice: Vec<f32> = voice.iter().map(|x| 0.3 * x).collect();
        chain.process(&settings, &mut left, &mut right, Some([&voice, &voice]));
        output.extend(left);
    }
    let jump = output.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max);
    assert!(jump < 0.05, "jumps by {jump}");
}

/// How clearly the vocoder says what the voice takes in `EIGHTFOLD_VOICE` say, over the guitar
/// takes in `EIGHTFOLD_AUDIO`: how closely the level of each part of the spectrum follows that of the
/// voice while it talks (1 is exactly), and how much duller than the voice it is.
/// `EIGHTFOLD_RENDER` names a folder for the results.
#[test]
#[ignore]
fn vocoder_report() {
    const PARTS: [f32; 6] = [300.0, 600.0, 1_200.0, 2_400.0, 4_800.0, 7_500.0];
    let takes = |name: &str| -> Vec<(String, Vec<f32>)> {
        let paths = std::env::var(name).unwrap_or_else(|_| panic!("{name} lists WAV files"));
        let read = |path: &str| {
            let file = std::path::Path::new(path).file_stem().unwrap();
            (file.to_string_lossy().into_owned(), read_wav(path))
        };
        paths.split(';').map(read).collect()
    };
    let (guitars, voices) = (takes("EIGHTFOLD_AUDIO"), takes("EIGHTFOLD_VOICE"));
    let renders = std::env::var_os("EIGHTFOLD_RENDER").map(std::path::PathBuf::from);
    let levels = |sound: &[f32], hz: f32| -> Vec<f32> {
        let band = Coefficients::band_pass(RATE, hz, 2.0);
        let mut filters = [Svf::default(); 2];
        let heard: Vec<f32> = sound
            .iter()
            .map(|x| filters.iter_mut().fold(*x, |x, filter| filter.process(&band, x)))
            .collect();
        heard.as_chunks::<960>().0.iter().map(|chunk| power_db(chunk)).collect()
    };
    for (name, fine, clarity) in [
        ("plain", false, 0.0),
        ("half", false, 0.5),
        ("clear", false, 1.0),
        ("fine", true, 0.0),
        ("fine half", true, 0.5),
        ("fine clear", true, 1.0),
    ] {
        let mut settings = all_off();
        settings.layers[0].vocoder =
            (true, VocoderSettings { fine, clarity, hiss: 0.3, gate_db: -45.0, ..plain_vocoder() });
        let mut follows = [0.0; PARTS.len()];
        let mut louder = [0.0; PARTS.len()];
        let mut runs = 0.0;
        for (at, (guitar_name, guitar)) in guitars.iter().enumerate() {
            for (voice_name, voice) in &voices {
                let length = guitar.len().min(voice.len());
                let (guitar, voice) = (guitar[..length].to_vec(), &voice[..length]);
                let output = run_keyed(&settings, guitar, voice);
                if let Some(folder) = &renders {
                    let file = folder.join(format!("{voice_name} {guitar_name} {name}.wav"));
                    std::fs::write(file, crate::wav::tests::mono(RATE as u32, &output)).unwrap();
                }
                let output = &output[latency()..];
                let is_heard = |sound: &[f32]| -> Vec<bool> {
                    sound.as_chunks::<960>().0.iter().map(|chunk| power_db(chunk) > -45.0).collect()
                };
                let (talks, plays) = (is_heard(voice), is_heard(&guitars[at].1));
                for (part, hz) in PARTS.into_iter().enumerate() {
                    let pairs: Vec<(f32, f32)> = levels(voice, hz)
                        .into_iter()
                        .zip(levels(output, hz))
                        .zip(talks.iter().zip(&plays))
                        .filter(|(_, (talks, plays))| **talks && **plays)
                        .map(|((voice, output), _)| (voice.max(-70.0), output.max(-70.0)))
                        .collect();
                    assert!(pairs.len() > 20, "{voice_name} and {guitar_name} hardly overlap");
                    let count = pairs.len() as f32;
                    let mean =
                        |of: &dyn Fn(&(f32, f32)) -> f32| pairs.iter().map(of).sum::<f32>() / count;
                    let (a, b) = (mean(&|pair| pair.0), mean(&|pair| pair.1));
                    let shared = mean(&|pair| (pair.0 - a) * (pair.1 - b));
                    let spread =
                        mean(&|pair| (pair.0 - a).powi(2)) * mean(&|pair| (pair.1 - b).powi(2));
                    follows[part] += shared / spread.sqrt();
                    louder[part] += b - a;
                }
                runs += 1.0;
            }
        }
        let (follows, louder) = (follows.map(|x| x / runs), louder.map(|x| x / runs));
        println!("{name:>10}: follows {follows:5.2?}, louder {louder:5.1?} dB");
    }
}

#[test]
fn vocoder_gives_the_guitar_the_voice_s_shape() {
    let mut settings = all_off();
    settings.layers[0].vocoder = (true, plain_vocoder());
    let guitar = sawtooth(110.0, 1.5);

    // A voice humming around 1 kHz brings out the guitar's harmonics there, at the guitar's
    // pitch, not the voice's.
    let voice: Vec<f32> = sine(1_000.0, 1.5).iter().map(|x| 0.3 * x).collect();
    let output = run_keyed(&settings, guitar.clone(), &voice);
    let near = tone_db(&output, 990.0);
    assert!(near > -35.0, "harmonic near the voice at {near} dB");
    let far = tone_db(&output, 220.0);
    // Sixteen bands overlap a little, so two octaves away is about 20 dB down, not silent.
    assert!(far < near - 20.0, "harmonic far from the voice at {far} dB, near at {near} dB");
    assert!(tone_db(&output, 1_000.0) < near - 20.0, "the voice itself isn't heard");

    // Without a voice it is silent, however loud the guitar.
    let silent = run_keyed(&settings, guitar.clone(), &vec![0.0; guitar.len()]);
    assert!(power_db(&silent[RATE as usize / 2..]) < -80.0, "talks without a voice");

    // Nor with breath under the gate.
    let breath: Vec<f32> = voice.iter().map(|x| x / 0.3 * 0.003).collect(); // -50 dB
    settings.layers[0].vocoder.1.gate_db = -45.0;
    let shut = run_keyed(&settings, guitar.clone(), &breath);
    assert!(power_db(&shut[RATE as usize / 2..]) < -80.0, "talks with breath under the gate");
}

/// The pluck is gone and the note comes back as loud as played, or as the effects before make it.
fn swell_check(input: &[f32], output: &[f32], note: usize, as_played: bool) {
    let delay = latency() + swell::lookahead(RATE);
    let start = note * RATE as usize / 2 + delay;
    let early = start + (0.003 * RATE) as usize..start + (0.02 * RATE) as usize;
    let late = start + (0.2 * RATE) as usize..start + (0.3 * RATE) as usize;
    let shifted = |range: std::ops::Range<usize>| range.start - delay..range.end - delay;
    let pluck = power_db(&output[early.clone()]) - power_db(&input[shifted(early)]);
    assert!(pluck < -20.0, "note {note}: pluck only {pluck} dB quieter");
    let held = power_db(&output[late.clone()]) - power_db(&input[shifted(late)]);
    if as_played {
        assert_near(held, 0.0, 0.5, &format!("note {note} once swelled"));
    } else {
        assert!(held - pluck > 20.0, "note {note} swells only {} dB", held - pluck);
    }
}

fn chorus(kind: ChorusKind) -> ChorusSettings {
    let (rate_hz, depth, mix) = (0.6, 0.5, 0.5);
    ChorusSettings { kind, rate_hz, depth, low_cut_hz: None, high_cut_hz: None, mix }
}

fn flanger(kind: FlangerKind, depth: f32) -> FlangerSettings {
    FlangerSettings { kind, rate_hz: 0.5, depth, centre_hz: 1_000.0, feedback: 0.0, mix: 0.5 }
}

fn phaser(kind: PhaserKind, depth: f32) -> PhaserSettings {
    PhaserSettings { kind, rate_hz: 0.5, depth, centre_hz: 1_000.0, feedback: 0.0, mix: 0.5 }
}

/// One of each type, in the order of the menu.
fn all_modulations() -> [ModulatorSettings; 9] {
    [
        ModulatorSettings::Chorus(chorus(ChorusKind::Clean)),
        ModulatorSettings::Chorus(chorus(ChorusKind::Vintage)),
        ModulatorSettings::Chorus(chorus(ChorusKind::Ensemble)),
        ModulatorSettings::Flanger(flanger(FlangerKind::Pedal, 0.7)),
        ModulatorSettings::Flanger(flanger(FlangerKind::Tape, 1.0)),
        ModulatorSettings::Phaser(phaser(PhaserKind::Stages(6), 0.6)),
        ModulatorSettings::Phaser(phaser(PhaserKind::Stages(12), 0.6)),
        ModulatorSettings::Phaser(phaser(PhaserKind::Vibe, 0.6)),
        ModulatorSettings::Rotary(RotarySettings {
            drive_db: 12.0,
            distance: 0.5,
            ..rotary(RotarySpeed::Fast)
        }),
    ]
}

#[test]
fn flanger_and_phaser_cut_their_notches() {
    let level = |settings: &ModulatorSettings, hz: f32| {
        tone_db(&run(&modulated(settings.clone()), sine(hz, 1.0)), hz)
    };
    // Half and half with a 0.5 ms echo cancels 1 kHz.
    let still = ModulatorSettings::Flanger(flanger(FlangerKind::Pedal, 0.0));
    assert!(level(&still, 1_000.0) < -30.0, "flanger notch");
    assert_near(level(&still, 2_000.0), 3.0, 0.3, "flanger peak");

    // Every two stages turn the phase half a turn once more on the way up. Six do so at the
    // centre, four at an eighth of a turn for each stage.
    let stages = |stages| ModulatorSettings::Phaser(phaser(PhaserKind::Stages(stages), 0.0));
    assert!(level(&stages(6), 1_000.0) < -30.0, "phaser notch");
    assert!(level(&stages(6), 60.0) > 2.0, "phaser below its notches");
    assert!(level(&stages(4), 415.0) < -25.0, "lower of two notches");
    assert!(level(&stages(4), 1_000.0) > 2.0, "between two notches");
}

#[test]
fn tape_flanger_overtakes_the_dry_sound() {
    // Alone, the moving copy comes before the dry sound at the start of the cycle and after it
    // in the middle.
    let mut settings = flanger(FlangerKind::Tape, 1.0);
    settings.mix = 1.0;
    let settings = modulated(ModulatorSettings::Flanger(settings));
    let mut chain = Chain::new(RATE);
    let mut left = vec![0.0; 2 * RATE as usize];
    (left[100], left[RATE as usize]) = (1.0, 1.0);
    let mut right = left.clone();
    chain.process(&settings, &mut left, &mut right, None);
    let late = chain.latency();
    assert_eq!(late, latency() + 48, "the host hears of the delay");
    let loudest = |from: usize| {
        let part = &left[from..from + 1_000];
        (0..1_000).max_by(|a, b| part[*a].abs().total_cmp(&part[*b].abs())).unwrap()
    };
    let (ahead, behind) = (loudest(100), loudest(RATE as usize));
    assert!(ahead + 40 < late, "{ahead} of {late} samples");
    assert!(behind > late + 150, "{behind} of {late} samples");
}

#[test]
fn chorus_voices_are_as_loud_as_the_guitar_and_can_lose_both_ends() {
    let voices = |settings: ChorusSettings, hz: f32| {
        let settings = ChorusSettings { mix: 1.0, rate_hz: 2.0, ..settings };
        let output = run(&modulated(ModulatorSettings::Chorus(settings)), sine(hz, 4.0));
        power_db(&output[RATE as usize..]) - power_db(&sine(hz, 1.0))
    };
    for kind in [ChorusKind::Clean, ChorusKind::Ensemble] {
        assert_near(voices(chorus(kind), 1_500.0), 0.0, 2.0, "loudness");
    }
    let vintage = chorus(ChorusKind::Vintage);
    let quiet = voices(vintage.clone(), 12_000.0) - voices(vintage, 1_000.0);
    assert!(quiet < -8.0, "vintage highs {quiet} dB");

    let cut = ChorusSettings {
        low_cut_hz: Some(400.0),
        high_cut_hz: Some(3_000.0),
        ..chorus(ChorusKind::Ensemble)
    };
    assert!(voices(cut.clone(), 100.0) < -18.0, "lows are cut");
    assert!(voices(cut, 12_000.0) < -18.0, "highs are cut");
}

#[test]
fn vibe_throbs_at_its_rate() {
    let settings = PhaserSettings { rate_hz: 2.0, ..phaser(PhaserKind::Vibe, 0.7) };
    let output = run(&modulated(ModulatorSettings::Phaser(settings)), sine(700.0, 3.0));
    let envelope = envelope(&output);
    assert!(swing(&envelope) > 1.4, "throbs by {}", swing(&envelope));
    let repeats = |period: usize| {
        let pairs = envelope.windows(period + 1);
        pairs.map(|w| (w[period] - w[0]).abs()).sum::<f32>()
    };
    assert!(repeats(100) < 0.1 * repeats(50), "every half second again");
}

#[test]
fn changing_the_type_of_modulation_neither_clicks_nor_allocates() {
    let kinds = all_modulations();
    let input: Vec<f32> = sine(220.0, 6.0).iter().map(|x| 0.3 * x).collect();
    let bend = |part: &[f32]| {
        part.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0f32, f32::max)
    };
    let step = RATE as usize / 6;
    let mut chain = Chain::new(RATE);
    let (mut left, mut right) = (input.clone(), input.clone());
    let all: Vec<Settings> =
        (0..36).map(|round| modulated(kinds[round * 5 % kinds.len()].clone())).collect();
    let settings = all.iter();
    for ((left, right), settings) in left.chunks_mut(step).zip(right.chunks_mut(step)).zip(settings)
    {
        COUNTING.with(|on| on.set(true));
        for (left, right) in left.chunks_mut(100).zip(right.chunks_mut(100)) {
            chain.process(settings, left, right, None);
        }
        COUNTING.with(|on| on.set(false));
    }
    // Drive and quick sweeps bend the wave by themselves, so each type is held against how it
    // sounds once it has settled.
    let parts: Vec<&[f32]> = left.chunks(step).collect();
    for (round, pair) in parts.windows(2).enumerate() {
        let settled = |part: &[f32]| bend(&part[step / 2..]);
        let (changing, steady) =
            (bend(pair[1]), settled(pair[0]).max(settled(pair[1])).max(bend(&input)));
        assert!(changing < 3.0 * steady, "change {round} bends by {changing}, steady {steady}");
    }
}

fn tremolo(kind: TremoloKind, rate_hz: f32) -> TremoloSettings {
    TremoloSettings { kind, rate_hz, depth: 1.0, shape: 0.0, restart: Restart::Never, pan: false }
}

#[test]
fn harmonic_tremolo_moves_lows_against_highs() {
    let mut settings = all_off();
    settings.layers[0].tremolo = (true, tremolo(TremoloKind::Harmonic, 2.0));
    // A quarter into each half-second cycle the lows are up, three quarters in the highs are.
    let levels = |hz: f32| {
        let output = run(&settings, sine(hz, 2.0));
        let around = |place: f32| {
            let middle = latency() + ((1.0 + place) * RATE) as usize;
            power_db(&output[middle - 1_200..middle + 1_200])
        };
        around(0.125) - around(0.375)
    };
    let (low, high) = (levels(80.0), levels(6_000.0));
    assert!(low > 12.0 && high < -12.0, "lows {low} dB, highs {high} dB");
}

#[test]
fn optical_tremolo_dips_faster_than_it_recovers() {
    let mut settings = all_off();
    settings.layers[0].tremolo = (true, tremolo(TremoloKind::Optical, 2.0));
    let output = run(&settings, vec![0.5; 2 * RATE as usize]);
    let cycle = &output[latency() + 24_000..latency() + 48_000];
    let lowest = (0..cycle.len()).min_by(|a, b| cycle[*a].total_cmp(&cycle[*b])).unwrap();
    assert!((5_500..6_500).contains(&lowest), "lowest after {lowest} of 24000 samples");
    assert!(cycle[lowest] < 0.01 && cycle[0] > 0.49 && cycle[23_999] > 0.49);
}

/// The first step is the highest bit.
fn gates(pattern: u16) -> [f32; STEPS] {
    std::array::from_fn(|step| f32::from(pattern >> (STEPS - 1 - step) & 1))
}

#[test]
fn tremolo_steps_can_be_half_open() {
    let mut settings = all_off();
    let mut steps = [1.0; STEPS];
    (steps[1], steps[2]) = (0.5, 0.0);
    let pattern = TremoloKind::Pattern { steps, length: 1.0, smooth_ms: 1.0 };
    settings.layers[0].tremolo = (true, tremolo(pattern, 8.0));
    let output = run(&settings, vec![0.5; RATE as usize]);
    for (step, expected) in [0.5, 0.25, 0.0, 0.5].into_iter().enumerate() {
        assert_near(output[latency() + step * 6_000 + 3_000], expected, 0.01, "step");
    }
}

#[test]
fn changing_the_type_of_tremolo_does_not_click() {
    let pattern = TremoloKind::Pattern { steps: gates(0x00ff), length: 1.0, smooth_ms: 3.0 };
    let kinds = [
        TremoloKind::Wave,
        pattern,
        TremoloKind::Optical,
        TremoloKind::Pump { release: 0.6 },
        TremoloKind::Harmonic,
    ];
    let mut chain = Chain::new(RATE);
    let mut settings = all_off();
    let mut output = Vec::new();
    for round in 0..40 {
        settings.layers[0].tremolo = (true, tremolo(kinds[round * 3 % 5], 0.5));
        let mut left = vec![0.5; 1_111];
        let mut right = left.clone();
        chain.process(&settings, &mut left, &mut right, None);
        output.extend(left);
    }
    let settled = &output[latency() + 480..];
    let jump = settled.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max);
    // The pump's own drop takes a millisecond, which moves at most this far in a sample.
    assert!(jump < 0.5 / 48.0 + 0.001, "jumps by {jump}");
}

#[test]
fn tremolo_moves_the_volume_or_the_balance() {
    let mut settings = all_off();
    settings.layers[0].tremolo = (true, tremolo(TremoloKind::Wave, 4.0));
    let steady = vec![0.5; RATE as usize];
    let output = run(&settings, steady.clone());
    let tail = &output[(0.25 * RATE) as usize..];
    let (low, high) =
        tail.iter().fold((1.0f32, 0.0f32), |(low, high), x| (low.min(*x), high.max(*x)));
    assert!(low < 0.01 && high > 0.49, "{low} to {high}");

    settings.layers[0].tremolo.1.pan = true;
    let [left, right] = run_stereo(&settings, steady.clone(), steady);
    let tail = (0.25 * RATE) as usize;
    let moving_together: f32 = left[tail..]
        .iter()
        .zip(&right[tail..])
        .map(|(left, right)| (left - 0.5) * (right - 0.5))
        .sum();
    assert!(moving_together < 0.0, "the sides should move in opposite directions");
}

#[test]
fn tremolo_pattern_opens_only_on_its_pattern_steps() {
    let mut settings = all_off();
    // One step every 6000 samples, open for the whole step on every other one.
    let pattern = 0b1010_1010_1010_1010;
    let gate = |length| TremoloKind::Pattern { steps: gates(pattern), length, smooth_ms: 1.0 };
    settings.layers[0].tremolo = (true, tremolo(gate(1.0), 8.0));
    let output = run(&settings, vec![0.5; RATE as usize]);
    let middle = |step: usize| output[latency() + step * 6_000 + 3_000];
    for step in 0..8 {
        let expected = if step % 2 == 0 { 0.5 } else { 0.0 };
        assert_near(middle(step), expected, 0.01, &format!("step {step}"));
    }

    settings.layers[0].tremolo.1.depth = 0.5;
    settings.layers[0].tremolo.1.kind = gate(0.25);
    let output = run(&settings, vec![0.5; RATE as usize]);
    assert_near(output[latency() + 12_000 + 750], 0.5, 0.01, "start of an open step");
    assert_near(output[latency() + 12_000 + 3_000], 0.25, 0.01, "past its length");
}

#[test]
fn tremolo_pump_dips_on_every_beat_and_swells_back() {
    let mut settings = all_off();
    // Two beats a second, back up halfway through each.
    settings.layers[0].tremolo = (true, tremolo(TremoloKind::Pump { release: 0.5 }, 2.0));
    let output = run(&settings, vec![0.5; 2 * RATE as usize]);
    for beat in 1..4 {
        let start = latency() + beat * 24_000;
        assert!(output[start + 240] < 0.02, "beat {beat} dips");
        assert_near(output[start + 6_000], 0.25, 0.01, &format!("beat {beat} on its way up"));
        assert_near(output[start + 18_000], 0.5, 0.001, &format!("beat {beat} back up"));
    }
}

#[test]
fn synced_effects_follow_the_song() {
    let mut settings = all_off();
    settings.layers[0].tremolo = (true, tremolo(TremoloKind::Pump { release: 0.5 }, 2.0));
    let mut chain = Chain::new(RATE);
    // Half a beat in, the pump is back up and dips again half a beat (12000 samples) later.
    let mut cycles = [None; Stage::ALL.len()];
    cycles[Stage::Tremolo as usize] = Some(1.0);
    chain.align(&[cycles; LAYERS], 120.0, 10.5);
    let mut left = vec![0.5; RATE as usize];
    let mut right = left.clone();
    chain.process(&settings, &mut left, &mut right, None);
    assert_near(left[latency() + 6_000], 0.5, 0.001, "between beats");
    assert!(left[latency() + 12_240] < 0.02, "on the next beat");
}

fn width(kind: WidthKind, width: f32, mono_below_hz: f32) -> WidthSettings {
    WidthSettings { kind, width, mono_below_hz, double_ms: 14.0 }
}

#[test]
fn width_makes_a_mono_guitar_wide_and_leaves_it_whole_in_mono() {
    // Every frequency alike, as single notes fall more to one side or the other.
    let input: Vec<f32> = noise(4, 4 * RATE as usize).iter().map(|x| 0.2 * x).collect();
    for kind in [WidthKind::Double, WidthKind::Spread] {
        let mut settings = all_off();
        settings.layers[0].width = (true, width(kind, 1.0, 120.0));
        let [left, right] = run_stereo(&settings, input.clone(), input.clone());
        let both = |of: fn(f32, f32) -> f32| -> Vec<f32> {
            left.iter().zip(&right).map(|(left, right)| of(*left, *right)).collect()
        };
        let (mid, side) = (both(|l, r| 0.5 * (l + r)), both(|l, r| 0.5 * (l - r)));
        let apart = power_db(&side) - power_db(&mid);
        assert!((-12.0..0.0).contains(&apart), "{}: sides {apart} dB", kind as u8);
        // Neither side louder than the other, nor the whole than before.
        assert_near(power_db(&left), power_db(&right), 1.5, "balance");
        let whole = 0.5 * (power_db(&left) + power_db(&right));
        assert_near(whole, power_db(&input), 1.5, "loudness");
        assert_near(power_db(&mid), power_db(&input), 3.5, "in mono");
        // The lows stay the same on both sides.
        let low = |sound: &[f32]| tone_db_over(sound, 40.0);
        let tone = sine(40.0, 1.0);
        let [left, right] = run_stereo(&settings, tone.clone(), tone);
        let apart: Vec<f32> = left.iter().zip(&right).map(|(l, r)| l - r).collect();
        assert!(low(&apart[24_000..]) < low(&left[24_000..]) - 12.0, "bass apart");
    }
}

#[test]
fn changing_the_width_type_does_not_click() {
    let mut settings = all_off();
    settings.layers[0].width.0 = true;
    let input: Vec<f32> = sine(220.0, 1.0).iter().map(|x| 0.3 * x).collect();
    let mut chain = Chain::new(RATE);
    let mut output = Vec::new();
    let kinds = [WidthKind::Stereo, WidthKind::Double, WidthKind::Spread, WidthKind::Stereo];
    for (part, kind) in input.chunks(12_000).zip(kinds) {
        settings.layers[0].width.1 = width(kind, 1.0, 120.0);
        let (mut left, mut right) = (part.to_vec(), part.to_vec());
        chain.process(&settings, &mut left, &mut right, None);
        output.extend(left);
    }
    let most = output[1_000..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    let steady = 0.3 * TAU * 220.0 / RATE;
    assert!(most < 2.0 * steady, "{most} of {steady}");
}

#[test]
fn width_narrows_and_widens_but_keeps_the_bass_centred() {
    let mut settings = all_off();
    settings.layers[0].width = (true, width(WidthKind::Stereo, 0.0, 20.0));
    let [left, right] = run_stereo(&settings, noise(1, 9_600), noise(2, 9_600));
    assert!(left.iter().zip(&right).all(|(left, right)| (left - right).abs() < 1e-6), "not mono");

    // Opposite sides: all difference, no middle.
    settings.layers[0].width.1 = width(WidthKind::Stereo, 2.0, 300.0);
    let opposite = |hz: f32| {
        let tone = sine(hz, 1.0);
        let inverted = tone.iter().map(|x| -x).collect();
        tone_db(&run_stereo(&settings, tone, inverted)[0], hz)
    };
    assert_near(opposite(3_000.0), 6.0, 0.3, "doubled difference");
    assert!(opposite(40.0) < -10.0, "bass difference stays");
}

#[test]
fn trims_change_the_level_in_and_out() {
    let mut settings = all_off();
    settings.input_db = 6.0;
    settings.output_db = -3.0;
    assert_near(tone_db(&run(&settings, sine(1_000.0, 1.0)), 1_000.0), 3.0, 0.05, "trimmed");
}

#[test]
fn warm_drive_adds_harmonics_but_no_aliasing() {
    let mut settings =
        with_drive(DriveSettings { tone_hz: 12_000.0, ..drive(DriveKind::Warm, 30.0) });
    let output = run(&settings, sine(7_000.0, 1.0));
    let fundamental = tone_db(&output, 7_000.0);
    // The fifth harmonic, 35 kHz, would fold back to 13 kHz. The seventh, 49 kHz, to 1 kHz.
    for folded in [13_000.0, 1_000.0] {
        let level = tone_db(&output, folded) - fundamental;
        assert!(level < -70.0, "{folded} Hz is at {level} dB");
    }
    let low = run(&settings, sine(500.0, 1.0));
    assert!(tone_db(&low, 1_500.0) - tone_db(&low, 500.0) > -15.0, "no third harmonic");

    settings.layers[0].drive.1.mix = 0.0;
    for hz in [50.0, 1_000.0, 19_500.0] {
        assert_near(tone_db(&run(&settings, sine(hz, 1.0)), hz), 0.0, 0.1, "dry path");
    }
}

/// Only the echoes, every quarter of a second.
fn echoes(kind: DelayKind, feedback: f32) -> DelaySettings {
    DelaySettings {
        kind,
        seconds: 0.25,
        feedback,
        tone_hz: 20_000.0,
        mix: 1.0,
        ping_pong: false,
        modulation: 0.0,
        low_cut_hz: 60.0,
        ducking: 0.0,
        second_head: 0.0,
        second_place: 0.75,
    }
}

#[test]
fn tape_and_analog_echoes_darken_and_thicken() {
    let echo = |kind, hz: f32, level: f32, number: usize| {
        let mut settings = all_off();
        settings.layers[0].delay = (true, echoes(kind, 0.9));
        let mut input: Vec<f32> = sine(hz, 0.2).iter().map(|x| level * x).collect();
        input.resize(RATE as usize * 2, 0.0);
        let start = latency() + number * RATE as usize / 4 + 2_400;
        run(&settings, input)[start..start + 4_800].to_vec()
    };
    let lost = |kind| {
        let level = |hz: f32| tone_db_over(&echo(kind, hz, 0.02, 3), hz);
        level(500.0) - level(4_000.0)
    };
    let [digital, tape, analog] =
        [DelayKind::Digital, DelayKind::Tape, DelayKind::Analog].map(lost);
    assert!(
        digital < 1.0 && tape > digital + 3.0 && analog > tape + 10.0,
        "{digital} {tape} {analog}"
    );

    let third = |kind, number| {
        let echo = echo(kind, 500.0, 0.5, number);
        tone_db_over(&echo, 1_500.0) - tone_db_over(&echo, 500.0)
    };
    assert!(third(DelayKind::Digital, 5) < -60.0, "digital bends");
    assert!(third(DelayKind::Tape, 1) > -40.0, "{}", third(DelayKind::Tape, 1));
    assert!(third(DelayKind::Tape, 5) > third(DelayKind::Tape, 1) + 3.0, "doesn't thicken");
}

#[test]
fn echoes_duck_and_the_second_head_falls_in_between() {
    let mut settings = all_off();
    settings.layers[0].delay = (true, echoes(DelayKind::Digital, 0.0));
    let mut click = impulse(1.0);
    settings.layers[0].delay.1.second_head = 0.5;
    let at = |output: &[f32], seconds: f32| {
        let place = latency() + (seconds * RATE) as usize;
        output[place - 5..place + 5].iter().fold(0.0f32, |most, x| most.max(x.abs()))
    };
    let output = run(&settings, click.clone());
    let peak = click.iter().fold(0.0f32, |most, x| most.max(x.abs()));
    assert!(at(&output, 0.1875) > 0.3 * peak, "{} at the second head", at(&output, 0.1875));
    assert!(at(&output, 0.4375) < 0.01 * peak, "the second head repeats");
    click.clear();

    // While the note lasts its echo steps back; what comes after it is over doesn't.
    settings.layers[0].delay.1.second_head = 0.0;
    let mut input: Vec<f32> = sine(500.0, 1.0).iter().map(|x| 0.2 * x).collect();
    input.resize(RATE as usize * 2, 0.0);
    let echo = |settings: &Settings| {
        let output = run(settings, input.clone());
        power_db(&output[latency() + 24_000..latency() + 40_000])
    };
    let open = echo(&settings);
    settings.layers[0].delay.1.ducking = 0.5;
    assert_near(echo(&settings), open - 12.0, 1.0, "ducked by half of 24 dB");
}

#[test]
fn changing_the_delay_type_does_not_click() {
    let mut settings = all_off();
    let input: Vec<f32> = sine(220.0, 1.5).iter().map(|x| 0.3 * x).collect();
    let mut chain = Chain::new(RATE);
    let mut output = Vec::new();
    let kinds = [DelayKind::Digital, DelayKind::Tape, DelayKind::Analog];
    for (part, kind) in input.chunks(24_000).zip(kinds) {
        settings.layers[0].delay = (true, echoes(kind, 0.0));
        let (mut left, mut right) = (part.to_vec(), part.to_vec());
        chain.process(&settings, &mut left, &mut right, None);
        output.extend(left);
    }
    let most = output[16_000..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    assert!(most < 1.5 * 0.3 * TAU * 220.0 / RATE, "jumps by {most}");
}

#[test]
fn echoes_arrive_on_time_and_swap_sides() {
    let mut settings = all_off();
    settings.layers[0].delay = (true, echoes(DelayKind::Digital, 0.5));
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

    settings.layers[0].delay.1.ping_pong = true;
    let [left, right] = run_stereo(&settings, impulse(1.0), impulse(1.0));
    assert!(peak_at(&left, 0.25).0 > 0.5 && peak_at(&right, 0.25).0 < 1e-3);
    assert!(peak_at(&right, 0.5).0 > 0.15 && peak_at(&left, 0.5).0 < 1e-3);

    // Modulation sways the echo by a few milliseconds at most.
    settings.layers[0].delay.1.ping_pong = false;
    settings.layers[0].delay.1.modulation = 1.0;
    let output = run(&settings, impulse(1.0));
    let (first, place) = peak_at(&output, 0.25);
    assert!(first > 0.3 && (0.0..=0.003 * RATE).contains(&place), "{first} at {place}");
}

/// Only the tail, of medium size, with the knobs that shape it out of the way.
const REVERB: ReverbSettings = ReverbSettings {
    kind: ReverbKind::Natural,
    pre_delay_seconds: 0.0,
    size: 0.5,
    decay_seconds: 2.0,
    damping: 0.0,
    low_cut_hz: 100.0,
    high_cut_hz: HIGHEST_CUT_HZ,
    modulation: 0.0,
    shimmer: 0.0,
    freeze: false,
    ducking: 0.0,
    mix: 1.0,
};

fn reverb(decay_seconds: f32, damping: f32) -> Settings {
    let mut settings = all_off();
    settings.layers[0].reverb = (true, ReverbSettings { decay_seconds, damping, ..REVERB });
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

const REVERBS: [ReverbKind; 4] =
    [ReverbKind::Natural, ReverbKind::Plate, ReverbKind::Spring, ReverbKind::Hall];

fn with_reverb(settings: ReverbSettings) -> Settings {
    let mut all = all_off();
    all.layers[0].reverb = (true, settings);
    all
}

/// Lets a band through, steeply enough that nothing else counts.
fn band(samples: &[f32], low_hz: f32, high_hz: f32) -> Vec<f32> {
    let high_pass = svf::Coefficients::high_pass(RATE, low_hz, svf::BUTTERWORTH_Q);
    let low_pass = svf::Coefficients::low_pass(RATE, high_hz, svf::BUTTERWORTH_Q);
    let mut filters = [svf::Svf::default(); 6];
    let (highs, lows) = filters.split_at_mut(3);
    let filter = |x: &f32| {
        let x = highs.iter_mut().fold(*x, |x, filter| filter.process(&high_pass, x));
        lows.iter_mut().fold(x, |x, filter| filter.process(&low_pass, x))
    };
    samples.iter().map(filter).collect()
}

/// The time to fall by 60 dB, from the line that fits the tail best once it is at its loudest.
fn decay_time(tail: &[f32], expected: f32) -> f32 {
    let window = (0.03 * RATE) as usize;
    let levels: Vec<f32> = tail.chunks_exact(window).map(power_db).collect();
    let loudest = levels.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
    let windows = |seconds: f32| (seconds * RATE) as usize / window;
    let falling = &levels[loudest + windows(0.08 * expected)..][..windows(0.65 * expected)];
    let middle = 0.5 * (falling.len() - 1) as f32;
    let average = falling.iter().sum::<f32>() / falling.len() as f32;
    let (mut rise, mut run) = (0.0, 0.0);
    for (index, level) in falling.iter().enumerate() {
        let along = index as f32 - middle;
        rise += along * (level - average);
        run += along * along;
    }
    -60.0 * run / rise * window as f32 / RATE
}

#[test]
fn every_reverb_type_decays_in_time_at_every_size() {
    for kind in REVERBS {
        for size in [0.0, 0.5, 1.0] {
            for decay_seconds in [0.8, 2.0, 6.0] {
                let settings = with_reverb(ReverbSettings { kind, size, decay_seconds, ..REVERB });
                let output = run(&settings, impulse(1.2 * decay_seconds + 0.3));
                let measured = decay_time(&band(&output, 150.0, 3_000.0), decay_seconds);
                let what = format!("{kind:?} of size {size} and {decay_seconds} s");
                assert_near(measured / decay_seconds, 1.0, 0.15, &what);
            }
        }
        // Damping shortens the treble and leaves the bass.
        let settings = with_reverb(ReverbSettings { kind, damping: 0.7, ..REVERB });
        let output = run(&settings, impulse(2.7));
        let bass = decay_time(&band(&output, 100.0, 400.0), 2.0);
        assert_near(bass, 2.0, 0.3, &format!("{kind:?}, damped bass"));
        let treble = decay_time(&band(&output, 7_000.0, 12_000.0), 0.8);
        assert!(treble < 1.2, "{kind:?}, damped treble: {treble} s");
    }
}

#[test]
fn reverb_types_are_as_loud_as_each_other_and_wide() {
    for decay_seconds in [1.0, 2.0, 6.0] {
        let play = |kind, input: Vec<f32>| {
            let settings = with_reverb(ReverbSettings { kind, decay_seconds, ..REVERB });
            run_stereo(&settings, input.clone(), input)
        };
        let natural = power_db(&play(ReverbKind::Natural, plucks(4.0))[0]);
        for kind in REVERBS {
            let what = format!("{kind:?} at {decay_seconds} s");
            assert_near(power_db(&play(kind, plucks(4.0))[0]), natural, 3.0, &what);
            let [left, right] = play(kind, noise(1, 4 * RATE as usize));
            assert_near(power_db(&left), power_db(&right), 1.5, &format!("{what}, balance"));
            let shared: f32 = left.iter().zip(&right).map(|(l, r)| l * r).sum();
            let total: f32 = left.iter().map(|x| x * x).sum();
            assert!((shared / total).abs() < 0.3, "{what}: sides correlate by {}", shared / total);
        }
    }
}

/// The power at every frequency up to half the rate, in steps that divide it evenly.
fn spectrum(samples: &[f32]) -> Vec<f32> {
    let mut bins: Vec<fft::Complex> = (0..1 << 16)
        .map(|i| {
            let share = i as f32 / samples.len() as f32;
            let window = 0.5 - 0.5 * (share * TAU).cos();
            fft::Complex::new(samples.get(i).map_or(0.0, |x| x * window), 0.0)
        })
        .collect();
    fft::Fft::new(bins.len()).forward(&mut bins);
    bins[..1 << 15].iter().map(|bin| bin.norm().powi(2)).collect()
}

/// How far the loudest frequency of a stretch of tail stands out from those around it, in dB. A
/// metallic ring is one that outlasts the others. Noise has about 9.
fn ringing_db(tail: &[f32]) -> f32 {
    let powers = spectrum(tail);
    let bin = |hz: f32| (2.0 * hz / RATE * powers.len() as f32) as usize;
    (bin(150.0)..bin(6_000.0))
        .map(|at| {
            let around = &powers[at * 8 / 9..at * 9 / 8];
            let average = around.iter().sum::<f32>() / around.len() as f32;
            10.0 * (powers[at] / average).log10()
        })
        .fold(0.0, f32::max)
}

#[test]
fn reverb_tails_are_dense_and_do_not_ring() {
    let kurtosis = |samples: &[f32]| {
        let average =
            |power: i32| samples.iter().map(|x| x.powi(power)).sum::<f32>() / samples.len() as f32;
        average(4) / average(2).powi(2)
    };
    let at = |seconds: f32| (seconds * RATE) as usize;
    // Noise has a kurtosis of 3, and separate echoes far more. The plate is dense soonest, while
    // the springs' first echoes should stand apart.
    let dense_after = [0.06, 0.04, 0.25, 0.08];
    for (kind, dense) in REVERBS.into_iter().zip(dense_after) {
        let settings = with_reverb(ReverbSettings { kind, decay_seconds: 3.0, ..REVERB });
        let output = run(&settings, impulse(3.0));
        let early = kurtosis(&output[at(dense)..at(dense + 0.04)]);
        assert!(early < 6.0, "{kind:?}: kurtosis {early} after {dense} s");
        let late = kurtosis(&output[at(0.5)..at(0.6)]);
        assert!(late < 4.5, "{kind:?}: kurtosis {late} later");
        let ringing = ringing_db(&output[at(1.5)..at(2.0)]);
        assert!(ringing < 18.0, "{kind:?}: a frequency {ringing} dB above the rest");
    }
}

/// Where the energy of the first moments of a sound lies on average, in seconds.
fn arrival(samples: &[f32], seconds: f32) -> f32 {
    let first = &samples[..(seconds * RATE) as usize];
    let total: f32 = first.iter().map(|x| x * x).sum();
    first.iter().enumerate().map(|(i, x)| i as f32 * x * x).sum::<f32>() / total / RATE
}

#[test]
fn springs_chirp_and_the_hall_builds_up_slowly() {
    let play = |kind| run(&with_reverb(ReverbSettings { kind, ..REVERB }), impulse(1.0));
    let spring = play(ReverbKind::Spring);
    let chirp = arrival(&band(&spring, 2_800.0, 3_800.0), 0.05)
        - arrival(&band(&spring, 300.0, 1_000.0), 0.05);
    assert!(chirp > 0.004, "high notes only arrive {chirp} s later");
    let top = power_db(&band(&spring, 8_000.0, 16_000.0)) - power_db(&spring);
    assert!(top < -20.0, "springs pass highs at {top} dB");

    let [plate, hall] = [ReverbKind::Plate, ReverbKind::Hall].map(|kind| arrival(&play(kind), 0.2));
    assert!(hall > plate + 0.015, "the hall arrives after {hall} s, the plate after {plate} s");
}

#[test]
fn reverb_cuts_take_off_what_lies_beyond_them() {
    for kind in REVERBS {
        let level = |hz: f32, low_cut_hz: f32, high_cut_hz: f32| {
            let settings = ReverbSettings { kind, low_cut_hz, high_cut_hz, ..REVERB };
            tone_db(&run(&with_reverb(settings), sine(hz, 2.0)), hz)
        };
        let open = |hz: f32| level(hz, 20.0, HIGHEST_CUT_HZ);
        let what = |cut: &str| format!("{kind:?}, {cut}");
        assert_near(level(400.0, 400.0, 20_000.0) - open(400.0), -3.0, 0.3, &what("low cut"));
        assert_near(level(100.0, 400.0, 20_000.0) - open(100.0), -24.1, 0.5, &what("below it"));
        assert_near(level(2_000.0, 20.0, 2_000.0) - open(2_000.0), -3.0, 0.3, &what("high cut"));
        assert_near(level(300.0, 20.0, 2_000.0) - open(300.0), 0.0, 0.2, &what("between"));
    }
}

#[test]
fn reverb_modulation_sways_the_pitch_of_the_tail() {
    for kind in REVERBS {
        // How far a tone strays from its pitch on average, in cents.
        let sway = |modulation: f32| {
            let settings = ReverbSettings { kind, modulation, decay_seconds: 1.0, ..REVERB };
            let output = run(&with_reverb(settings), sine(1_000.0, 3.0));
            let powers = spectrum(&output[output.len() - RATE as usize / 2..]);
            let hz = |bin: usize| bin as f32 * 0.5 * RATE / powers.len() as f32;
            let near = (0..powers.len()).filter(|bin| (hz(*bin) - 1_000.0).abs() < 60.0);
            let (mut strayed, mut total) = (0.0, 0.0);
            for bin in near {
                strayed += powers[bin] * (1_200.0 * (hz(bin) / 1_000.0).log2()).powi(2);
                total += powers[bin];
            }
            (strayed / total).sqrt()
        };
        let (still, swaying) = (sway(0.0), sway(1.0));
        assert!(still < 4.0, "{kind:?} sways by {still} cents on its own");
        assert!(swaying > 1.7 * still, "{kind:?}: from {still} to {swaying} cents");
        // The tail stays as loud.
        let level = |modulation: f32| {
            let settings = ReverbSettings { kind, modulation, ..REVERB };
            power_db(&run(&with_reverb(settings), noise(6, 3 * RATE as usize)))
        };
        assert_near(level(1.0), level(0.0), 1.0, &format!("{kind:?}, swaying loudness"));
    }
}

#[test]
fn reverb_ducks_while_playing_and_returns_in_the_gaps() {
    // A second of playing, then a gap. Also quiet instruments must duck it.
    for loudness in [0.5, 0.01] {
        let mut input: Vec<f32> = sine(220.0, 3.0).iter().map(|x| x * loudness).collect();
        input[RATE as usize..].fill(0.0);
        let play = |ducking: f32| {
            let settings = ReverbSettings { ducking, decay_seconds: 6.0, ..REVERB };
            run(&with_reverb(settings), input.clone())
        };
        let (plain, half, full) = (play(0.0), play(0.5), play(1.0));
        let change = |ducked: &[f32], from: f32, to: f32| {
            let stretch = (from * RATE) as usize..(to * RATE) as usize;
            power_db(&ducked[stretch.clone()]) - power_db(&plain[stretch])
        };
        assert_near(change(&full, 0.5, 1.0), -24.0, 1.0, "fully ducked while playing");
        assert_near(change(&half, 0.5, 1.0), -12.0, 1.0, "half ducked while playing");
        assert_near(change(&full, 2.5, 3.0), 0.0, 1.0, "back in the gap");
        assert!(change(&full, 1.0, 1.1) < -15.0, "comes back at once instead of rising");
    }
}

#[test]
fn every_reverb_type_freezes_and_shimmers() {
    for kind in REVERBS {
        let play = |input: &[f32], shimmer: f32, freeze_from: usize| {
            let mut settings = with_reverb(ReverbSettings { kind, shimmer, ..REVERB });
            let mut chain = Chain::new(RATE);
            let (mut left, mut right) = (input.to_vec(), input.to_vec());
            let (first_left, rest_left) = left.split_at_mut(freeze_from);
            let (first_right, rest_right) = right.split_at_mut(freeze_from);
            chain.process(&settings, first_left, first_right, None);
            settings.layers[0].reverb.1.freeze = true;
            chain.process(&settings, rest_left, rest_right, None);
            left
        };
        let mut burst = band(&noise(2, RATE as usize / 3), 200.0, 2_000.0);
        burst.resize(4 * RATE as usize, 0.0);
        let frozen = play(&burst, 0.0, RATE as usize / 2);
        let level =
            |from: f32, to: f32| power_db(&frozen[(from * RATE) as usize..(to * RATE) as usize]);
        assert_near(level(3.5, 4.0), level(0.7, 1.2), 3.0, &format!("{kind:?}, frozen"));

        let mut note = sine(440.0, 0.3);
        note.resize(RATE as usize, 0.0);
        let octave = |shimmer: f32| tone_db(&play(&note, shimmer, note.len()), 880.0);
        let (plain, risen) = (octave(0.0), octave(1.0));
        assert!(risen > plain + 10.0, "{kind:?}: the octave at {plain}, then {risen} dB");

        // Loud noise into a frozen shimmer can't build up without end.
        let mut settings =
            with_reverb(ReverbSettings { kind, shimmer: 1.0, decay_seconds: 20.0, ..REVERB });
        let mut chain = Chain::new(RATE);
        let loud = noise(3, 2 * RATE as usize);
        chain.process(&settings, &mut loud.clone(), &mut loud.clone(), None);
        settings.layers[0].reverb.1.freeze = true;
        let mut silence = [vec![0.0; 10 * RATE as usize], vec![0.0; 10 * RATE as usize]];
        let [left, right] = &mut silence;
        chain.process(&settings, left, right, None);
        let loudest = left.iter().fold(0.0f32, |most, x| most.max(x.abs()));
        assert!(loudest < 8.0, "{kind:?} built up to {loudest}");
    }
}

#[test]
fn changing_the_reverb_type_does_not_click_and_starts_afresh() {
    let mut chain = Chain::new(RATE);
    let mut output = Vec::new();
    let mut kinds = REVERBS.iter().cycle();
    for (step, block) in sine(100.0, 4.0).chunks(RATE as usize / 4).enumerate() {
        let kind = *kinds.next().unwrap();
        let high_cut_hz = if step % 3 == 0 { 3_000.0 } else { HIGHEST_CUT_HZ };
        let ducking = if step % 5 == 0 { 1.0 } else { 0.0 };
        let settings =
            with_reverb(ReverbSettings { kind, high_cut_hz, ducking, mix: 0.5, ..REVERB });
        let mut left: Vec<f32> = block.iter().map(|x| 0.25 * x).collect();
        chain.process(&settings, &mut left.clone(), &mut left, None);
        output.extend(left);
    }
    // The tone itself starts with a small click.
    let clicks = &band(&output, 5_000.0, 20_000.0)[1_000..];
    let loudest = clicks.iter().fold(0.0f32, |most, x| most.max(x.abs()));
    assert!(gain_to_db(loudest) < -60.0, "{} dB", gain_to_db(loudest));

    // The tail of one type can't come back once another has played.
    let mut chain = Chain::new(RATE);
    let mut play = |kind, input: Vec<f32>| {
        let settings = with_reverb(ReverbSettings { kind, decay_seconds: 20.0, ..REVERB });
        let mut left = input;
        chain.process(&settings, &mut left.clone(), &mut left, None);
        left
    };
    play(ReverbKind::Hall, noise(8, RATE as usize));
    let after = play(ReverbKind::Plate, vec![0.0; RATE as usize]);
    assert!(after[RATE as usize / 10..].iter().all(|x| x.abs() < 1e-4), "the old tail plays on");
}

const LIMITER: LimiterSettings =
    LimiterSettings { gain_db: 0.0, ceiling_db: -1.0, release_ms: 50.0, true_peak: false };

#[test]
fn limiter_never_passes_its_ceiling() {
    let mut settings = all_off();
    settings.limiter = (true, LimiterSettings { gain_db: 24.0, ceiling_db: -1.0, ..LIMITER });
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

/// The highest point of the wave the samples stand for, looked up sixteen times between each two
/// with a far longer filter than the limiter has.
fn true_peak(samples: &[f32]) -> f32 {
    const REACH: usize = 64;
    let mut most = 0.0f64;
    for step in 0..16 {
        let taps: Vec<f64> = (0..2 * REACH)
            .map(|tap| {
                let distance = tap as f64 - (REACH - 1) as f64 - f64::from(step) / 16.0;
                let angle = std::f64::consts::PI * distance;
                let window = 0.5 + 0.5 * (angle / REACH as f64).cos();
                if distance == 0.0 { 1.0 } else { window * angle.sin() / angle }
            })
            .collect();
        for around in samples.windows(2 * REACH) {
            let point: f64 = around.iter().zip(&taps).map(|(x, tap)| f64::from(*x) * tap).sum();
            most = most.max(point.abs());
        }
    }
    most as f32
}

#[test]
fn limiter_can_hold_the_peaks_between_samples() {
    // A quarter of the rate, sampled halfway up its slopes: the wave goes 3 dB higher than any
    // sample. And others whose samples drift past their peaks, up to the edge of hearing.
    let between: Vec<f32> =
        (0..24_000).map(|i| (TAU * (i % 4) as f32 / 4.0 + TAU / 8.0).sin()).collect();
    let mut inputs = vec![(between, 0.05), (band(&noise(5, 24_000), 20.0, 10_000.0), 0.3)];
    inputs.extend(
        [(997.0, 0.05), (7_919.0, 0.05), (13_001.0, 0.2), (19_001.0, 0.5)]
            .map(|(hz, tolerance)| (sine(hz, 0.5), tolerance)),
    );
    let mut settings = all_off();
    for (index, (input, tolerance)) in inputs.into_iter().enumerate() {
        let mut held = |true_peak: bool| {
            settings.limiter = (true, LimiterSettings { gain_db: 12.0, true_peak, ..LIMITER });
            gain_to_db(self::true_peak(&run(&settings, input.clone())[2_400..]))
        };
        let (samples, all) = (held(false), held(true));
        assert!(all <= -1.0 + tolerance, "input {index} peaks at {all} dB");
        assert!(all > -2.0, "input {index} is turned down to {all} dB");
        if index == 0 {
            assert_near(samples, 2.0, 0.1, "without true peaks");
        }
    }
}

#[test]
fn true_peak_changes_neither_the_latency_nor_what_needs_no_limiting() {
    let mut settings = all_off();
    settings.limiter = (true, LimiterSettings { true_peak: true, ..LIMITER });
    let mut chain = Chain::new(RATE);
    let quiet: Vec<f32> = noise(6, 9_600).iter().map(|x| x * 0.4).collect();
    let (mut left, mut right) = (quiet.clone(), quiet.clone());
    chain.process(&settings, &mut left, &mut right, None);
    assert_eq!(chain.latency(), latency());
    for (output, input) in left[latency()..].iter().zip(&quiet) {
        assert_near(*output, *input, 1e-5, "quiet sample");
    }

    // Switching it under a tone that it turns down fades instead of clicking.
    let mut chain = Chain::new(RATE);
    let mut output = Vec::new();
    for (step, block) in sine(100.0, 2.0).chunks(RATE as usize / 4).enumerate() {
        settings.limiter.1.true_peak = step % 2 == 1;
        settings.limiter.1.gain_db = 6.0;
        let (mut left, mut right) = (block.to_vec(), block.to_vec());
        chain.process(&settings, &mut left, &mut right, None);
        output.extend(left);
    }
    let clicks = &band(&output, 5_000.0, 20_000.0)[1_000..];
    let loudest = clicks.iter().fold(0.0f32, |most, x| most.max(x.abs()));
    assert!(gain_to_db(loudest) < -60.0, "{} dB", gain_to_db(loudest));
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
        settings.layers[0].eq.0 = step % 3 == 1;
        settings.layers[0].eq.1.high_cut.on = step % 2 == 1;
        settings.layers[0].eq.1.low_db = if step % 2 == 0 { 6.0 } else { -6.0 };
        settings.layers[0].compressor.0 = step % 4 == 1;
        settings.layers[0].modulator.0 = step % 5 == 1;
        settings.layers[0].wah.0 = step % 4 == 2;
        settings.layers[0].tremolo.0 = step % 6 == 1;
        settings.layers[0].width.0 = step % 4 == 3;
        settings.layers[0].gate.0 = step % 7 == 4;
        settings.layers[0].delay.0 = step % 7 > 2;
        settings.layers[0].delay.1.seconds = 0.05 + 0.03 * (step % 3) as f32;
        settings.layers[0].reverb.0 = step % 6 > 2;
        settings.layers[0].reverb.1.size = (step % 4) as f32 / 3.0;
        settings.limiter.0 = step % 5 > 2;
        settings.limiter.1.ceiling_db = -12.0 * (step % 2) as f32;
        settings.bypass = step % 11 == 10;
        let (mut left, mut right) = (block.to_vec(), block.to_vec());
        chain.process(&settings, &mut left, &mut right, None);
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
    const ROUNDS: u32 = 300;
    for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        let params = EightfoldParams::default();
        let map = params.param_map();
        let mut chain = Chain::new(rate);
        let mut random = noise(rate as u32, ROUNDS as usize * (map.len() + 10))
            .into_iter()
            .map(|x| 0.5 * x + 0.5);
        for round in 0..ROUNDS {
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
            let Levels { output_peak, .. } = chain.process(&settings, &mut left, &mut right, None);
            assert!(left.iter().chain(&right).all(|x| x.is_finite()), "{rate} Hz, round {round}");
            assert!(output_peak.iter().all(|peak| *peak < 2_000.0), "{output_peak:?}");
        }
        // After the sound stops, so does the output.
        let mut settings = all_off();
        [settings.layers[0], ..] = reverb(0.5, 0.5).layers;
        settings.layers[0].delay.0 = true;
        let mut left = vec![0.0; 12 * rate as usize];
        let mut right = left.clone();
        chain.process(&settings, &mut left, &mut right, None);
        assert!(left[11 * rate as usize..].iter().all(|x| x.abs() < 1e-5), "still ringing");
    }
}

/// Plucked 110 Hz notes, one every half second, peaking near -6 dB.
fn plucks(seconds: f32) -> Vec<f32> {
    (0..(seconds * RATE) as usize)
        .map(|i| {
            let t = (i % (RATE as usize / 2)) as f32 / RATE;
            let tone: f32 = (1..8).map(|h| (TAU * 110.0 * h as f32 * t).sin() / h as f32).sum();
            0.3 * tone * (-3.0 * t).exp()
        })
        .collect()
}

/// A wah in front narrows the sound to one quiet band. Every drive must still follow the notes as
/// they die away instead of cutting them off, and stay clear of clipping.
#[test]
fn drives_follow_dying_notes_behind_a_wah() {
    let input = plucks(3.0);
    for kind in DRIVES {
        let mut settings = all_off();
        settings.layers[0].wah = (
            true,
            WahSettings {
                kind: WahKind::Band,
                steep: false,
                wave: 0.0,
                drive_db: 0.0,
                mover: WahMover::Envelope { down: false },
                attack_ms: 4.0,
                release_ms: 80.0,
                rate_hz: 1.0,
                sensitivity: 0.5,
                low_hz: 400.0,
                high_hz: 2_500.0,
                resonance: 10.0,
                mix: 1.0,
            },
        );
        settings.layers[0].drive = (true, DriveSettings { tone_hz: 3_000.0, ..drive(kind, 40.0) });
        let output = run(&settings, input.clone());
        let peak = output.iter().map(|x| x.abs()).fold(0.0, f32::max);
        assert!(peak < db_to_gain(-1.0), "{}: peak at {} dB", kind as u8, gain_to_db(peak));
        let silenced = output
            .chunks(480)
            .zip(input.chunks(480))
            .skip(10)
            .filter(|(output, input)| power_db(input) > -40.0 && power_db(output) < -40.0)
            .count();
        assert_eq!(silenced, 0, "{}: notes cut off", kind as u8);
    }
}

/// Every effect on, at settings that make each one work.
fn everything_on() -> Settings {
    let mut s = EightfoldParams::default().settings(120.0);
    s.layers[0].gate.0 = true;
    s.layers[0].acoustic.0 = true;
    s.layers[0].acoustic.1.kind = AcousticKind::Twelve;
    s.layers[0].eq.0 = true;
    s.layers[0].eq.1.low_cut = Cut { on: true, hz: 40.0, stages: 4 };
    s.layers[0].eq.1.high_cut = Cut { on: true, hz: 12_000.0, stages: 4 };
    s.layers[0].compressor.0 = true;
    s.layers[0].wah.0 = true;
    s.layers[0].drive.0 = true;
    s.layers[0].crusher.0 = true;
    s.layers[0].pitch.0 = true;
    s.layers[0].sequencer.0 = true;
    (s.layers[0].wah.1.kind, s.layers[0].wah.1.steep) = (WahKind::LowPass, true);
    s.layers[0].wah.1.drive_db = 12.0;
    s.layers[0].synth_voice.0 = true;
    s.layers[0].synth_voice.1.body = BodyKind::Violin;
    s.layers[0].synth_voice.1.dynamics = 0.5;
    s.layers[0].sustainer.0 = true;
    s.layers[0].ring_mod.0 = true;
    s.layers[0].glitch.0 = true;
    s.layers[0].amp.0 = true;
    s.layers[0].cabinet.0 = true;
    s.layers[0].swell.0 = true;
    s.layers[0].vocoder.0 = true;
    s.layers[0].modulator = (true, all_modulations()[8].clone());
    s.layers[0].tremolo.0 = true;
    s.layers[0].delay.0 = true;
    s.layers[0].reverb.0 = true;
    s.layers[0].tremolo.1.kind = TremoloKind::Harmonic;
    s.layers[0].width.0 = true;
    s.limiter = (true, LimiterSettings { true_peak: true, ..s.limiter.1 });
    s
}

/// Two recorded speakers, given as responses, in place of the built-in cabinet.
fn recorded(responses: [Option<&[Frame]>; 2]) -> CabinetSettings {
    let (_, settings) =
        EightfoldParams::default().settings(120.0).layers.into_iter().next().unwrap().cabinet;
    for (to, response) in settings.responses.iter().zip(responses) {
        to.send(response.map(|response| Box::new(Convolver::new(response))));
    }
    settings
}

#[test]
fn recorded_speakers_replace_the_built_in_one_without_delay() {
    let play = |cabinet: CabinetSettings, input: &[f32]| {
        let mut settings = all_off();
        settings.layers[0].cabinet = (true, cabinet);
        run(&settings, input.into())[latency()..].to_vec()
    };
    let input = noise(5, 24_000);
    let expect = |output: &[f32], wanted: &dyn Fn(usize) -> f32, what: &str| {
        // The switches glide at first.
        for at in (5_000..output.len()).step_by(11) {
            assert_near(output[at], wanted(at), 1e-3, what);
        }
    };
    let (first, second) = ([[0.5; 2]], [[0.0; 2], [0.8; 2]]);
    let both = || recorded([Some(&first), Some(&second)]);
    let blend =
        |a: f32, b: f32, input: &[f32], at: usize| a * 0.5 * input[at] + b * 0.8 * input[at - 1];
    let alone = play(recorded([Some(&first), None]), &input);
    expect(&alone, &|at| 0.5 * input[at], "only the first");
    let alone = play(recorded([None, Some(&second)]), &input);
    expect(&alone, &|at| 0.8 * input[at - 1], "only the second");
    let output = play(CabinetSettings { blend: 0.25, ..both() }, &input);
    expect(&output, &|at| blend(0.75, 0.25, &input, at), "blend");
    let output = play(CabinetSettings { blend: 0.5, second_db: -6.0, ..both() }, &input);
    expect(&output, &|at| blend(0.5, 0.5 * db_to_gain(-6.0), &input, at), "level");
    for (align_ms, [a, b]) in [(1.0, [0, 48]), (-2.0, [96, 0])] {
        let output = play(CabinetSettings { align_ms, ..both() }, &input);
        let wanted = |at: usize| 0.25 * input[at - a] + 0.4 * input[at - b - 1];
        expect(&output, &wanted, "alignment");
    }

    for hz in [100.0, 5_000.0] {
        let cuts = CabinetSettings {
            low_cut: 100.0,
            high_cut: 5_000.0,
            ..recorded([Some(&[[1.0; 2]]), None])
        };
        let mut settings = all_off();
        settings.layers[0].cabinet = (true, cuts);
        assert_near(tone_db(&run(&settings, sine(hz, 1.0)), hz), -3.0, 0.2, "cut");
    }
}

#[test]
fn changing_speakers_while_playing_neither_clicks_nor_allocates() {
    let mut response = vec![[0.0; 2]; 3_000];
    for (index, frame) in response.iter_mut().enumerate() {
        *frame = [0.02 * (-(index as f32) / 500.0).exp(); 2];
    }
    let steps: [[Option<&[Frame]>; 2]; 5] = [
        [Some(&response), None],
        [Some(&response[..700]), Some(&response)],
        [None, Some(&response[..20])],
        [Some(&response[..1_500]), None],
        [None, None],
    ];
    let mut settings = all_off();
    settings.layers[0].cabinet = (true, recorded([None, None]));
    let responses = settings.layers[0].cabinet.1.responses.clone();
    let input: Vec<f32> = sine(110.0, 3.0).iter().map(|x| 0.3 * x).collect();
    let step = input.len() / (steps.len() + 1);
    let mut chain = Chain::new(RATE);
    let (mut left, mut right) = (input.clone(), input.clone());
    for (round, (left, right)) in left.chunks_mut(step).zip(right.chunks_mut(step)).enumerate() {
        if let Some(step) = round.checked_sub(1).and_then(|round| steps.get(round)) {
            for (to, response) in responses.iter().zip(step) {
                // The first gives way to the second, either before or after it was taken.
                to.send(Some(Box::new(Convolver::new(&[[1.0; 2]]))));
                if round % 2 == 0 {
                    chain.process(&settings, &mut [0.0; 0], &mut [0.0; 0], None);
                }
                to.send(response.map(|response| Box::new(Convolver::new(response))));
            }
        }
        COUNTING.with(|on| on.set(true));
        for (left, right) in left.chunks_mut(100).zip(right.chunks_mut(100)) {
            chain.process(&settings, left, right, None);
        }
        COUNTING.with(|on| on.set(false));
    }
    assert_eq!(ALLOCATIONS.with(std::cell::Cell::get), 0);
    let bend = |part: &[f32]| {
        part.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0f32, f32::max)
    };
    let (sharpest, loudest) =
        (bend(&left[step / 2..]), left.iter().fold(0.0f32, |a, b| a.max(b.abs())));
    // Any jump would bend the wave by a good part of its height.
    assert!(sharpest < 0.003 * loudest, "bends by {sharpest}, {loudest} high");
}

/// How evenly long responses spread their work: the average and the worst time for 32 samples, as
/// a share of the time they last. Run it like `cpu_cost`.
#[test]
#[ignore]
fn speaker_spikes() {
    for length in [2_048, 8_192, 24_000] {
        for stereo in [false, true] {
            let response: Vec<Frame> = noise(3, length)
                .iter()
                .enumerate()
                .map(|(i, x)| [*x, if stereo && i % 2 == 0 { -x } else { *x }])
                .collect();
            let mut settings = all_off();
            settings.layers.fill_with(|| {
                let mut layer = plain_layer();
                layer.cabinet = (true, recorded([Some(&response), Some(&response)]));
                layer
            });
            let mut chain = Chain::new(RATE);
            let input = noise(9, 4 * RATE as usize);
            // The best of several runs for each block, since other programs get in the way.
            let mut times = vec![f64::MAX; input.len() / BLOCK];
            for _ in 0..8 {
                chain.reset();
                let (mut left, mut right) = (input.clone(), input.clone());
                let blocks = left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK));
                for ((left, right), time) in blocks.zip(&mut times) {
                    let start = std::time::Instant::now();
                    chain.process(&settings, left, right, None);
                    *time = time.min(start.elapsed().as_secs_f64());
                }
            }
            let percent = |time: f64| 100.0 * time * f64::from(RATE) / BLOCK as f64;
            let mean = percent(times.iter().sum::<f64>() / times.len() as f64);
            let worst = percent(times.iter().copied().fold(0.0, f64::max));
            println!(
                "six responses of {length}, stereo {stereo}: {mean:.2}% on average, {worst:.2}% at worst"
            );
        }
    }
}

/// What each effect costs, in percent of one processor core. Run it with
/// `cargo test --release -- --ignored --nocapture cpu_cost`.
#[test]
#[ignore]
fn cpu_cost() {
    let input = noise(9, 10 * RATE as usize);
    let percent = |settings: &Settings| {
        let mut chain = Chain::new(RATE);
        let (mut left, mut right) = (input.clone(), input.clone());
        let start = std::time::Instant::now();
        for (left, right) in left.chunks_mut(512).zip(right.chunks_mut(512)) {
            chain.process(settings, left, right, None);
        }
        start.elapsed().as_secs_f64() * 10.0
    };
    println!("everything off: {:.2}%", percent(&all_off()));
    println!("everything on: {:.2}%", percent(&everything_on()));
    let mut layered = all_off();
    layered.layers.fill_with(plain_layer);
    println!("all layers on, their effects off: {:.2}%", percent(&layered));
    for true_peak in [false, true] {
        let mut limited = all_off();
        limited.limiter = (true, LimiterSettings { true_peak, ..LIMITER });
        println!("limiter, true peak {true_peak}: {:.2}%", percent(&limited));
    }
    for shifting in SHIFTINGS {
        let mut settings = all_off();
        settings.layers[0].pitch = (true, shifter(shifting, &[(-2.0, 1.0)], 1.0));
        println!("pitch {shifting:?}: {:.2}%", percent(&settings));
    }
    for (name, kind) in [("Octaves", PitchKind::Octaves), ("Analog octaves", PitchKind::Analog)] {
        let mut settings = all_off();
        settings.layers[0].pitch = (true, octaves(kind, 0.5, 0.5, 1.0));
        println!("{name}: {:.2}%", percent(&settings));
    }
    for kind in REVERBS {
        let load = percent(&with_reverb(ReverbSettings { kind, ..REVERB }));
        println!("{kind:?} reverb: {load:.2}%");
    }
}

/// Processors take many times longer to work with numbers this small, which some hosts send.
#[test]
fn inputs_too_small_to_be_sound_are_silence() {
    let tiny = vec![1e-40f32; 4_800];
    let mut settings = all_off();
    settings.bypass = true;
    assert!(run(&settings, tiny.clone()).iter().all(|x| *x == 0.0));
    let least = vec![f32::MIN_POSITIVE; 4_800];
    let output = run(&settings, least);
    assert!(output[latency()..].iter().all(|x| *x == f32::MIN_POSITIVE), "all else gets through");

    let with_voice = |level: f32| {
        let mut settings = all_off();
        settings.layers[0].vocoder.0 = true;
        let (mut left, mut right) = (noise(3, 4_800), noise(4, 4_800));
        let voice = vec![level; 4_800];
        Chain::new(RATE).process(&settings, &mut left, &mut right, Some([&voice, &voice]));
        left
    };
    assert!(with_voice(1e-40) == with_voice(0.0));
}

/// Whether long tails get slower to work out as they fade: the load while a note plays, in the
/// thirtieth second of silence after it, and then with input too small to be sound. Run it like
/// `cpu_cost`, with `EIGHTFOLD_CAPTURES` as for `capture_cost`. The plugin's wrapper has the
/// processor round results that are too small to zero, so this does the same.
#[test]
#[ignore]
#[cfg(target_arch = "x86_64")]
fn tail_cost() {
    let mut control = 0u32;
    // SAFETY: only sets the bit for flushing to zero, which this thread keeps to its end.
    unsafe {
        std::arch::asm!("stmxcsr [{}]", in(reg) &mut control);
        control |= 1 << 15;
        std::arch::asm!("ldmxcsr [{}]", in(reg) &control);
    }
    let response: Vec<Frame> = noise(3, 24_000).iter().map(|x| [*x, -x]).collect();
    let mut cases = vec![
        ("nothing".to_owned(), all_off()),
        ("speakers".to_owned(), all_off()),
        ("delay".to_owned(), EightfoldParams::default().settings(120.0)),
    ];
    cases[1].1.layers[0].cabinet = (true, recorded([Some(&response), Some(&response)]));
    cases[2].1.layers[0].delay.0 = true;
    cases[2].1.layers[0].reverb.0 = false;
    for kind in REVERBS {
        cases.push((format!("{kind:?}"), with_reverb(ReverbSettings { kind, ..REVERB })));
    }
    for path in std::env::var("EIGHTFOLD_CAPTURES").unwrap_or_default().split_terminator(';') {
        let mut settings = all_off();
        settings.layers[0].amp = (true, captured(&std::fs::read(path).unwrap(), RATE));
        cases.push((path.to_owned(), settings));
    }
    for (name, settings) in cases {
        let mut chain = Chain::new(RATE);
        let mut second = |level: f32| {
            let mut left: Vec<f32> = plucks(1.0).iter().map(|x| level * x).collect();
            let mut right: Vec<f32> = left.iter().map(|x| 0.5 * x).collect();
            let start = std::time::Instant::now();
            for (left, right) in left.chunks_mut(256).zip(right.chunks_mut(256)) {
                chain.process(&settings, left, right, None);
            }
            100.0 * start.elapsed().as_secs_f64()
        };
        let playing = (0..4).map(|_| second(1.0)).fold(f64::MAX, f64::min);
        let silent: Vec<f64> = (0..30).map(|_| second(0.0)).collect();
        let most = silent.iter().copied().fold(0.0, f64::max);
        let (after, tiny) = (silent[29], second(1e-39));
        println!(
            "{name}: playing {playing:.2}%, after {after:.2}%, most {most:.2}%, tiny {tiny:.2}%"
        );
    }
}

/// What a copy of each effect costs, in percent of one processor core and in megabytes, for the
/// numbers in `cost.rs` and the limits on copies. Run it like `cpu_cost`.
#[test]
#[ignore]
fn copy_cost() {
    let mut input = plucks(4.0);
    input.iter_mut().for_each(|x| *x += 1e-4);
    let percent = |params: &EightfoldParams, chain: &mut Chain, right: f32| {
        let (mut left, mut right) =
            (input.clone(), input.iter().map(|x| right * x).collect::<Vec<_>>());
        let start = std::time::Instant::now();
        for (left, right) in left.chunks_mut(256).zip(right.chunks_mut(256)) {
            chain.process(&params.settings(120.0), left, right, None);
        }
        100.0 * start.elapsed().as_secs_f64() * f64::from(RATE) / input.len() as f64
    };
    let empty = || {
        let params = EightfoldParams::default();
        for stage in [Stage::Delay, Stage::Reverb] {
            // SAFETY: the parameters are alive and used on one thread.
            unsafe { params.layers[0].switch(stage).as_ptr()._internal_set_normalized_value(0.0) };
        }
        let chain = Chain::new(RATE);
        params.attach(chain.publisher(RATE));
        (params, chain)
    };
    let (params, mut chain) = empty();
    let nothing = percent(&params, &mut chain, 0.9);
    println!("no effects: {nothing:.2}%");
    const COUNT: usize = 4;
    for stage in Stage::ALL {
        let (params, mut chain) = empty();
        let copies = (0..COUNT).map(|_| {
            let Link::Copy(knobs) = Link::new_copy(stage) else { unreachable!() };
            CopyParams::new(knobs, None)
        });
        let copies = copies.collect();
        BYTES.with(|bytes| bytes.set(0));
        COUNTING.with(|on| on.set(true));
        params.set_copies(0, copies);
        COUNTING.with(|on| on.set(false));
        let megabytes = BYTES.with(std::cell::Cell::get) as f64 / COUNT as f64 / 1e6;
        let [load, mono] = [0.9, 1.0].map(|right| {
            chain.reset();
            (percent(&params, &mut chain, right) - nothing) / COUNT as f64
        });
        println!("{stage:?}: {load:.2}%, {mono:.2}% in mono, {megabytes:.2} MB");
    }
}

/// A bass note is slower than a quick release. The gain must not follow its single waves.
#[test]
fn compressor_leaves_bass_undistorted() {
    let mut settings = all_off();
    settings.layers[0].compressor = (
        true,
        CompressorSettings {
            threshold_db: -30.0,
            ratio: 8.0,
            attack_ms: 1.0,
            release_ms: 30.0,
            makeup_db: 0.0,
            mix: 1.0,
            by_sidechain: false,
            low_cut_hz: None,
            ..clean_compressor()
        },
    );
    let output = run(&settings, sine(50.0, 2.0).iter().map(|x| x * 0.5).collect());
    let third = tone_db(&output, 150.0) - tone_db(&output, 50.0);
    assert!(third < -60.0, "third harmonic at {third} dB");
}

/// Drive should change the sound, not mainly its loudness.
#[test]
fn drive_keeps_its_loudness() {
    let input = plucks(2.0);
    for kind in DRIVES {
        for drive_db in [0.0, 20.0, 40.0] {
            let mut settings = all_off();
            settings.layers[0].drive = (true, drive(kind, drive_db));
            let change = power_db(&run(&settings, input.clone())) - power_db(&input);
            assert_near(change, 0.0, 4.5, &format!("{} at {drive_db} dB", kind as u8));
        }
    }
}

/// Counts what threads that ask for it allocate and free. Either on the audio thread can wait on
/// a lock, which shows as rare dropouts, so processing must never do it.
struct CountingAllocator;

thread_local! {
    static COUNTING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static ALLOCATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How much of what was allocated is still there.
    static BYTES: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
}

// SAFETY: hands everything on to the system allocator unchanged.
unsafe impl std::alloc::GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        if COUNTING.try_with(std::cell::Cell::get).unwrap_or(false) {
            ALLOCATIONS.with(|count| count.set(count.get() + 1));
            BYTES.with(|bytes| bytes.set(bytes.get() + layout.size() as isize));
        }
        // SAFETY: the caller's promises about `layout` pass through.
        unsafe { std::alloc::System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: std::alloc::Layout) {
        if COUNTING.try_with(std::cell::Cell::get).unwrap_or(false) {
            ALLOCATIONS.with(|count| count.set(count.get() + 1));
            BYTES.with(|bytes| bytes.set(bytes.get() - layout.size() as isize));
        }
        // SAFETY: as in `alloc`.
        unsafe { std::alloc::System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn processing_never_allocates() {
    // Building parameters allocates their names, which happens once, outside processing.
    let params = EightfoldParams::default();
    let mut bypassed = all_off();
    bypassed.bypass = true;
    let mut reordered = everything_on();
    reordered.layers[0].order.reverse();
    let mut layered = everything_on();
    layered.layers[1..].fill_with(|| {
        let [layer, ..] = everything_on().layers;
        layer
    });
    for (layer, kind) in layered.layers.iter_mut().zip(&REVERBS[1..]) {
        layer.reverb.1.kind = *kind;
        layer.reverb.1.high_cut_hz = 5_000.0;
        layer.reverb.1.ducking = 0.5;
    }
    let choices = [layered, reordered, all_off(), bypassed];
    let mut chain = Chain::new(RATE);
    let of_each = Stage::ALL
        .map(|stage| CopyParams::new(std::sync::Arc::new(EffectParams::new(stage)), Some(stage)));
    for (_, param, _) in of_each.iter().flat_map(|copy| copy.knobs.params().param_map()) {
        // SAFETY: the copies are alive, and nothing else uses them yet.
        unsafe { param._internal_set_normalized_value(1.0) };
    }
    // Every other one is in the subchain of the one before it, and of the first of an effect.
    let mut of_each: Vec<CopyParams> = of_each.into();
    let holders: Vec<_> = of_each.iter().map(|copy| Link::Copy(copy.knobs.clone())).collect();
    for (index, copy) in of_each.iter_mut().enumerate().skip(1).step_by(2) {
        let holder =
            if index % 4 == 1 { holders[index - 1].clone() } else { Link::First(Stage::Delay) };
        copy.within = Some(Subchain::new(holder, 0.6));
    }
    params.set_copies(0, of_each);
    // Every source moves something, in every effect and every copy.
    let targets = params.copies(0).into_iter().flat_map(|copy| {
        let knobs = copy.knobs.params().param_map().into_iter();
        knobs.flat_map(move |(id, ..)| {
            [None, Some(copy.number())].map(|copy| Target { copy, id: id.clone() })
        })
    });
    for (target, source) in targets.zip(modulation::Source::ALL.into_iter().cycle()) {
        params.assign(0, Assignment::new(source, target, 0.3));
    }
    // Everything that plays files has some.
    let folder = crate::library::tests::Folder::new("playing");
    std::fs::create_dir_all(&folder.0).unwrap();
    let (capture, speaker) = (folder.0.join("amp.nam"), folder.0.join("speaker.wav"));
    std::fs::write(&capture, capture_files::wavenet(44_100, "")).unwrap();
    std::fs::write(&speaker, crate::wav::tests::mono(44_100, &noise(9, 3_000))).unwrap();
    let copies = params.copies(0);
    let copied = copies.iter().flat_map(|copy| copy.knobs.files());
    let files: Vec<_> = params.layers[0].files().into_iter().chain(copied).collect();
    let choose = || {
        for file in &files {
            let path = if file.extension == "nam" { &capture } else { &speaker };
            file.choose(path.to_str().unwrap());
        }
    };
    choose();
    for stage in [Stage::Amp, Stage::Cabinet] {
        // SAFETY: the parameters are alive and used on one thread.
        unsafe { params.layers[0].switch(stage).as_ptr()._internal_set_normalized_value(1.0) };
    }
    params.attach(chain.publisher(RATE));
    assert!(files.len() == 6 && files.iter().all(|file| file.is_ready()));
    let mut left = noise(4, 4_096);
    let mut right = noise(5, 4_096);
    let left_voice = noise(7, 4_096);
    for (round, size) in [1, 7, 32, 33, 512, 4_096].into_iter().cycle().take(60).enumerate() {
        // Meanwhile, files come and go, and so do copies that play them and what moves them.
        match round {
            20 => files.iter().for_each(|file| file.choose("")),
            30 => choose(),
            40 => params.set_chain(0, Vec::new(), Vec::new()),
            50 => params.set_copies(0, copies.clone()),
            _ => {}
        }
        files.iter().for_each(|file| file.load());
        COUNTING.with(|on| on.set(true));
        // As the plugin does for every buffer.
        let from_knobs = params.settings(90.0);
        let settings = if round % 5 == 4 { &from_knobs } else { &choices[round % 5] };
        let voice = &left_voice[..size];
        chain.process(settings, &mut left[..size], &mut right[..size], Some([voice, voice]));
        chain.align(&params.cycles(90.0), 90.0, 7.25);
        // What the plugin itself holds on to goes with the settings of the buffer.
        drop(from_knobs);
        COUNTING.with(|on| on.set(false));
    }
    assert_eq!(ALLOCATIONS.with(std::cell::Cell::get), 0);
}

#[test]
fn tuner_reads_the_note_within_a_cent() {
    for hz in [41.2, 82.41, 196.0, 440.0, 1_046.5] {
        let mut tuner = tuner::Tuner::new(RATE);
        // A loud second harmonic, as a bridge pickup gives.
        let note: Vec<f32> =
            sine(hz, 0.5).iter().zip(sine(2.0 * hz, 0.5)).map(|(a, b)| 0.2 * a + 0.3 * b).collect();
        let heard = tuner.listen(&note, &note).expect("a note");
        let cents = 1_200.0 * (heard / hz).log2();
        assert!(cents.abs() < 1.0, "{hz} Hz read {cents:.2} cents off");
    }
    let mut tuner = tuner::Tuner::new(RATE);
    let hiss: Vec<f32> = noise(7, RATE as usize).iter().map(|x| 0.3 * x).collect();
    assert_eq!(tuner.listen(&hiss, &hiss), None, "noise has no note");
    let silence = vec![0.0; RATE as usize / 10];
    assert_eq!(tuner.listen(&silence, &silence), None, "silence has no note");
}

/// Counts, over real playing, how often the tracker loses a note that is still ringing loudly
/// and how often it jumps by an octave between two estimates.
#[test]
#[ignore]
fn tracker_report() {
    let paths = std::env::var("EIGHTFOLD_AUDIO").expect("EIGHTFOLD_AUDIO lists WAV files");
    for path in paths.split(';') {
        let take = read_wav(path);
        let mut tracker = pitch::tracker::Tracker::new(RATE);
        let mut estimates = Vec::new();
        for chunk in take.chunks(384) {
            for x in chunk {
                tracker.push(*x);
            }
            let power = chunk.iter().map(|x| x * x).sum::<f32>() / chunk.len() as f32;
            estimates.push((power > 1e-5, tracker.period()));
        }
        let same = |a: f32, b: f32| (12.0 * (a / b).log2()).abs() < 0.5;
        let octave = |a: f32, b: f32| ((12.0 * (a / b).log2()).abs() - 12.0).abs() < 0.8;
        let loud = estimates.iter().filter(|e| e.0).count();
        // A note that flips an octave for under 50 ms and comes back.
        let mut flips = 0;
        // A note lost for under 50 ms while loud, then found again.
        let mut gaps = 0;
        for i in 1..estimates.len() {
            let Some(before) = estimates[i - 1].1 else { continue };
            for len in 1..=6 {
                let Some(&(_, Some(after))) = estimates.get(i + len) else { continue };
                if !same(before, after) {
                    continue;
                }
                let middle = &estimates[i..i + len];
                if middle.iter().all(|e| e.0 && e.1.is_none()) {
                    gaps += 1;
                }
                if middle.iter().all(|e| e.1.is_some_and(|p| octave(p, before))) {
                    flips += 1;
                }
                break;
            }
        }
        let name = path.rsplit(std::path::is_separator).next().unwrap();
        println!("{name:24} loud {loud:6} short gaps {gaps:5} octave flips {flips:5}");
    }
}

/// What autotune does to recorded voices, at the 44.1 kHz of the takes in `EIGHTFOLD_AUDIO`:
/// how often its tracker misses or mistakes the note and how late it is, then how far from a note
/// the result is, how often it jumps to another for under 60 ms, and how rough it gets.
/// `EIGHTFOLD_RENDER` names a folder for the results.
#[test]
#[ignore]
fn voice_report() {
    use super::slot::Effect;
    const SUNG_RATE: f32 = 44_100.0;
    const STEP: f32 = SUNG_RATE / 200.0;
    let paths = std::env::var("EIGHTFOLD_AUDIO").expect("EIGHTFOLD_AUDIO lists WAV files");
    let note = |period: f32| 69.0 + 12.0 * (SUNG_RATE / period / 440.0).log2();
    let median = |mut values: Vec<f32>| -> f32 {
        values.sort_by(f32::total_cmp);
        values.get(values.len() / 2).copied().unwrap_or(f32::NAN)
    };
    let report = |path: &str| {
        let take = read_wav(path);
        let truth = sung_pitch(&take, SUNG_RATE, LOWEST_SUNG);
        let sung = truth.iter().flatten().count().max(1) as f32;
        let mut line = format!("{:>12} sung {:4.0} s", &path[path.len() - 12..], sung / 200.0);

        let share = |count: usize| 100.0 * count as f32 / sung;
        for (name, mut tracker) in [
            ("usual", pitch::tracker::Tracker::new(SUNG_RATE)),
            ("prompt", pitch::tracker::Tracker::prompt(SUNG_RATE)),
        ] {
            let mut heard = vec![None; truth.len()];
            let mut at = 0;
            for (index, x) in take.iter().enumerate() {
                tracker.push(*x);
                if at < heard.len() && index as f32 >= at as f32 * STEP {
                    heard[at] = tracker.period();
                    at += 1;
                }
            }
            let apart = |late: usize| -> Vec<Option<f32>> {
                let pairs = truth.iter().zip(&heard[late..]);
                pairs
                    .filter_map(|(t, h)| t.map(|t| h.map(|h| (note(h) - note(t.0)).abs())))
                    .collect()
            };
            let off = |late: usize| median(apart(late).into_iter().flatten().collect());
            let late = (0..20).min_by(|a, b| off(*a).total_cmp(&off(*b))).unwrap();
            let apart = apart(late);
            line += &format!(
                " | {name}: late {:2} ms, none {:4.1}%, wrong {:4.1}%",
                5 * late,
                share(apart.iter().filter(|x| x.is_none()).count()),
                share(apart.iter().flatten().filter(|x| **x > 0.7).count())
            );
        }

        let tune = |speed_ms: f32, amount: f32, vibrato: f32| -> Vec<f32> {
            let mut tuner = pitch::Autotune::new(SUNG_RATE);
            let scale = Scale { key: 0, notes: 0xfff };
            let settings = AutotuneSettings { scale, speed_ms, amount, vibrato, mix: 1.0 };
            let mut frames: Vec<Frame> = take.iter().map(|x| [*x, *x]).collect();
            for block in frames.chunks_mut(32) {
                tuner.process(&settings, block);
            }
            frames.iter().map(|frame| frame[0]).collect()
        };
        let rough = |pitch: &[Option<(f32, f32)>]| {
            median(pitch.iter().flatten().map(|p| 10.0 * p.1.max(1e-6).log10()).collect())
        };
        line += &format!(" | rough {:5.1} dB", rough(&truth));
        for (name, speed_ms, amount, vibrato) in [
            ("through", 0.0, 0.0, 0.0),
            ("0 ms", 0.0, 1.0, 0.0),
            ("70 ms", 70.0, 1.0, 0.0),
            ("vibrato", 25.0, 1.0, 1.0),
        ] {
            let output = tune(speed_ms, amount, vibrato);
            let tuned = sung_pitch(&output, SUNG_RATE, LOWEST_SUNG);
            let notes: Vec<f32> = tuned.iter().flatten().map(|p| note(p.0)).collect();
            let cents: Vec<f32> = notes.iter().map(|n| 100.0 * (n - n.round()).abs()).collect();
            let far = cents.iter().filter(|c| **c > 20.0).count() as f32 / cents.len() as f32;
            let runs = tuned
                .chunk_by(|a, b| match (a, b) {
                    (Some(a), Some(b)) => note(a.0).round() == note(b.0).round(),
                    (a, b) => a.is_none() && b.is_none(),
                })
                .collect::<Vec<_>>();
            // How far the middle of each note that lasts is off, whatever moves around it.
            let lasting = runs.iter().filter(|run| run[0].is_some() && run.len() >= 40);
            let middles = lasting.map(|run| {
                let middle = median(run.iter().flatten().map(|p| note(p.0)).collect());
                100.0 * (middle - middle.round()).abs()
            });
            let middle = median(middles.collect());
            let short = runs
                .windows(3)
                .filter(|w| w.iter().all(|run| run[0].is_some()) && w[1].len() < 12)
                .count() as f32;
            line += &format!(
                " | {name}: kept {:3.0}%, off {:4.1} c, held {middle:4.1} c, >20 c {:4.1}%, jumps {:4.2}/s, rough {:5.1}",
                share(notes.len()),
                median(cents),
                100.0 * far,
                200.0 * short / notes.len() as f32,
                rough(&tuned)
            );
            if let Ok(folder) = std::env::var("EIGHTFOLD_RENDER") {
                let take = path.rsplit(['/', '\\']).next().unwrap().trim_end_matches(".wav");
                let wav = crate::wav::tests::mono(SUNG_RATE as u32, &output);
                std::fs::write(format!("{folder}/{take} {name}.wav"), wav).unwrap();
            }
        }
        println!("{line}");
    };
    std::thread::scope(|scope| {
        for path in paths.split(';') {
            scope.spawn(move || report(path));
        }
    });
}

#[test]
fn sustainer_lets_a_note_go_once_it_has_faded_past_its_hold() {
    let mut settings = all_off();
    settings.layers[0].sustainer.0 = true;
    settings.layers[0].sustainer.1.sustain = 0.7;
    // A note left to ring out, never muted, over hum and hiss at -60 dB.
    let input: Vec<f32> = sine(110.0, 6.0)
        .iter()
        .zip(noise(3, (6.0 * RATE) as usize))
        .enumerate()
        .map(|(i, (x, n))| {
            let t = i as f32 / RATE;
            0.3 * x * (-2.3 * t).exp() + 1e-3 * n
        })
        .collect();
    let output = run(&settings, input.clone());
    // Within its range the note is held up...
    let early = latency() + (1.0 * RATE) as usize..latency() + (1.2 * RATE) as usize;
    assert!(power_db(&output[early.clone()]) > power_db(&input[early]) + 6.0, "holds the note");
    // ...but once it has died away past it, the hiss is not raised in its place.
    let tail = (5.5 * RATE) as usize..;
    let raised = power_db(&output[tail.clone()]) - power_db(&input[tail]);
    assert!(raised < 3.0, "the faded note's noise raised by {raised:.1} dB");
}

#[test]
fn tracker_keeps_a_note_through_a_moment_of_doubt_and_still_follows_an_octave_jump() {
    let mut tracker = pitch::tracker::Tracker::new(RATE);
    let note =
        |hz: f32, seconds: f32| -> Vec<f32> { sine(hz, seconds).iter().map(|x| 0.3 * x).collect() };
    // A scrape of the pick, with no period at all.
    let doubt: Vec<f32> = noise(5, (0.03 * RATE) as usize).iter().map(|x| 0.5 * x).collect();
    let mut periods = Vec::new();
    for part in [note(110.0, 0.3), doubt, note(110.0, 0.1), note(220.0, 0.2)] {
        for chunk in part.chunks(64) {
            for x in chunk {
                tracker.push(*x);
            }
            periods.push(tracker.period());
        }
    }
    let hz = |period: Option<f32>| period.map(|period| RATE / period);
    let start = (0.1 * RATE) as usize / 64;
    let jump = (0.43 * RATE) as usize / 64;
    for (index, period) in periods[start..jump].iter().enumerate() {
        let heard = hz(*period).expect("the note is kept");
        assert!((heard - 110.0).abs() < 6.0, "{heard} Hz at chunk {}", start + index);
    }
    let settled = hz(*periods.last().unwrap()).expect("the new note");
    assert!((settled - 220.0).abs() < 2.0, "moved to {settled} Hz");
}

/// The default order with one effect moved to another place.
fn order_with(stage: Stage, place: usize) -> Order {
    let mut order: Vec<Stage> = Stage::ALL.into_iter().filter(|other| *other != stage).collect();
    order.insert(place, stage);
    order.try_into().unwrap()
}

#[test]
fn effects_run_in_the_chosen_order() {
    let mut settings = all_off();
    settings.layers[0].eq.0 = true;
    settings.layers[0].eq.1.high_cut = Cut { on: true, hz: 500.0, stages: 1 };
    settings.layers[0].drive.0 = true;
    let input: Vec<f32> = sine(440.0, 1.0).iter().map(|x| 0.5 * x).collect();
    let third = |settings: &Settings| {
        let output = run(settings, input.clone());
        tone_db(&output, 1_320.0) - tone_db(&output, 440.0)
    };
    let filter_first = third(&settings);
    settings.layers[0].order = order_with(Stage::Eq, Stage::ALL.len() - 1);
    let filter_last = third(&settings);
    assert!(filter_last < filter_first - 10.0, "{filter_last} dB after, {filter_first} dB before");
}

/// Poly pitch and the swell both delay the sound. What listens to the playing must hear it as
/// late as the sound that reaches it, on either side of them.
#[test]
fn listeners_stay_in_time_wherever_they_sit() {
    let input = plucks(2.0);
    let places = [order_with(Stage::Pitch, 0), order_with(Stage::Pitch, Stage::ALL.len() - 1)];
    for order in places {
        let mut settings = all_off();
        settings.layers[0].order = order;
        settings.layers[0].pitch = (true, shifter(Shifting::Poly, &[(0.0, 1.0)], 1.0));
        settings.layers[0].swell = (true, SwellSettings { threshold_db: -50.0, attack_ms: 150.0 });
        let mut chain = Chain::new(RATE);
        let (mut left, mut right) = (input.clone(), input.clone());
        chain.process(&settings, &mut left, &mut right, None);
        for note in 1..3 {
            let pick = note * RATE as usize / 2 + chain.latency();
            let ms = RATE as usize / 1_000;
            let pluck = power_db(&left[pick + 3 * ms..pick + 20 * ms]);
            let held = power_db(&left[pick + 200 * ms..pick + 300 * ms]);
            assert!(held - pluck > 15.0, "note {note} swells only {} dB", held - pluck);
        }

        // The synth voice alone, starting with the note rather than a frame early or late.
        settings.layers[0].swell.0 = false;
        settings.layers[0].synth_voice.0 = true;
        settings.layers[0].synth_voice.1.mix = 1.0;
        let mut chain = Chain::new(RATE);
        let mut left = vec![0.0; RATE as usize / 2];
        left.extend(sine(220.0, 0.5).iter().map(|x| 0.3 * x));
        let mut right = left.clone();
        chain.process(&settings, &mut left, &mut right, None);
        let start = left.iter().position(|x| x.abs() > 0.02).expect("the voice plays");
        let late = (start as f32 - (RATE / 2.0 + chain.latency() as f32)) / RATE;
        assert!((-0.045..0.06).contains(&late), "the voice starts {late} s after the note");
    }
}

#[test]
fn reordering_while_playing_does_not_click() {
    let mut settings = all_off();
    settings.layers[0].eq.0 = true;
    settings.layers[0].swell = (true, SwellSettings { threshold_db: -60.0, attack_ms: 20.0 });
    settings.layers[0].modulator.0 = true;
    settings.layers[0].delay.0 = true;
    settings.layers[0].width.0 = true;
    let last = Stage::ALL.len() - 1;
    let mut reversed = Stage::ALL;
    reversed.reverse();
    for order in [
        order_with(Stage::Swell, 0),
        order_with(Stage::Eq, last),
        order_with(Stage::Delay, 0),
        order_with(Stage::Modulator, last),
        reversed,
    ] {
        let input: Vec<f32> = sine(220.0, 3.0).iter().map(|x| 0.3 * x).collect();
        let mut chain = Chain::new(RATE);
        let (mut left, mut right) = (input.clone(), input);
        let second = RATE as usize;
        settings.layers[0].order = Stage::ALL;
        chain.process(&settings, &mut left[..second], &mut right[..second], None);
        settings.layers[0].order = order;
        chain.process(&settings, &mut left[second..], &mut right[second..], None);
        // A click bends the wave far more sharply than anything in the steady sound.
        let bend = |part: &[f32]| {
            part.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0f32, f32::max)
        };
        let steady = bend(&left[second / 2..second]);
        let changed = bend(&left[second..]);
        assert!(changed < 3.0 * steady, "{order:?} bends by {changed}, steady {steady}");
    }
}

#[test]
fn reordering_only_interrupts_what_has_to_move() {
    let mut settings = all_off();
    settings.layers[0].drive.0 = true;
    let moved = |to: &Order, settings: &Settings| -> Vec<Stage> {
        let is_on = |node: run::Node| matches!(node.id, run::EffectId::First(stage) if settings.layers[0].is_on(stage));
        let mut moves = Vec::new();
        let [from, to] = [&Stage::ALL, to].map(|order| order.map(run::Node::first));
        run::find_moves(&from, &to, is_on, &mut moves);
        let moves = Stage::ALL.into_iter().zip(moves);
        moves.filter(|(_, to)| to.held).map(|(stage, _)| stage).collect()
    };
    assert_eq!(moved(&Stage::ALL, &settings), []);
    assert_eq!(moved(&order_with(Stage::Reverb, 0), &settings), [Stage::Reverb]);
    // The drive plays, so whatever it changes places with moves around it instead.
    let mut swapped = Stage::ALL;
    swapped.swap(Stage::Drive as usize, Stage::Crusher as usize);
    assert_eq!(moved(&swapped, &settings), [Stage::Crusher]);
}

fn plain_layer() -> LayerSettings {
    let [layer, ..] = all_off().layers;
    layer
}

/// A layer that only delays the sound, by the Poly pitch shifter's frame.
fn late_layer() -> LayerSettings {
    let mut layer = plain_layer();
    layer.pitch = (true, shifter(Shifting::Poly, &[(0.0, 1.0)], 0.0));
    layer
}

#[test]
fn layers_wait_for_the_slowest() {
    let input = noise(11, RATE as usize);
    let mut settings = all_off();
    settings.layers[1] = late_layer();
    let mut chain = Chain::new(RATE);
    let (mut left, mut right) = (input.clone(), input.clone());
    chain.process(&settings, &mut left, &mut right, None);
    let latency = chain.latency();
    assert!(latency > latency_off() + 1_000, "the Poly layer adds its delay");
    for (output, input) in left[latency..].iter().zip(&input) {
        assert_near(*output, 2.0 * input, 0.01, "both layers at once");
    }

    // A layer that is off has no say in it.
    settings.layers[1].on = false;
    chain.process(&settings, &mut left, &mut right, None);
    assert_eq!(chain.latency(), latency_off());
}

#[test]
fn layers_mix_by_their_level_pan_mute_and_solo() {
    let input = noise(12, 9_600);
    let sides = |change: &dyn Fn(&mut [LayerSettings; LAYERS])| {
        let mut settings = all_off();
        settings.layers[1] = LayerSettings { level_db: -6.0206, pan: 1.0, ..plain_layer() };
        change(&mut settings.layers);
        let output = run_stereo(&settings, input.clone(), input.clone());
        output.map(|side| side[latency() + 100] / input[100])
    };
    let check = |sides: [f32; 2], expected: [f32; 2], what: &str| {
        assert_near(sides[0], expected[0], 0.001, what);
        assert_near(sides[1], expected[1], 0.001, what);
    };
    check(sides(&|_| {}), [1.0, 1.5], "the second to the right at half");
    check(sides(&|layers| layers[1].on = false), [1.0, 1.0], "the second off");
    check(sides(&|layers| layers[0].mute = true), [0.0, 0.5], "the first muted");
    check(sides(&|layers| layers[1].solo = true), [0.0, 0.5], "the second solo");
    let off_solo = sides(&|layers| {
        layers[1].solo = true;
        layers[1].on = false;
    });
    check(off_solo, [1.0, 1.0], "solo counts for nothing while off");
}

#[test]
fn the_gate_tells_how_loud_what_it_listens_to_is() {
    let mut settings = all_off();
    let input: Vec<f32> = sine(440.0, 0.3).iter().map(|x| 0.02 * x).collect();
    let heard = |settings: &Settings| {
        let (mut left, mut right) = (input.clone(), input.clone());
        let levels = Chain::new(RATE).process(settings, &mut left, &mut right, None);
        levels.layers[0].gate_heard
    };
    assert_eq!(heard(&settings), 0.0, "off");
    settings.layers[0].gate.0 = true;
    settings.layers[0].gate.1.threshold_db = -20.0;
    assert_near(heard(&settings), 0.02, 0.001, "before it is turned down");
}

#[test]
fn every_layer_is_measured_as_it_goes_into_the_mix() {
    let mut settings = all_off();
    settings.layers[1] = LayerSettings { level_db: -6.0206, ..plain_layer() };
    settings.layers[2] = LayerSettings { mute: true, ..plain_layer() };
    let mut chain = Chain::new(RATE);
    let mut peaks = |settings: &Settings| {
        let mut left: Vec<f32> = sine(440.0, 0.2).iter().map(|x| 0.5 * x).collect();
        let mut right = left.clone();
        chain.process(settings, &mut left, &mut right, None);
        // Without what still faded.
        let (mut left, mut right) = (left[..4_800].to_vec(), right[..4_800].to_vec());
        left.copy_from_slice(&sine(440.0, 0.1).iter().map(|x| 0.5 * x).collect::<Vec<_>>());
        right.copy_from_slice(&left);
        chain.process(settings, &mut left, &mut right, None).layer_peaks
    };
    let [first, second, third] = peaks(&settings);
    assert_near(first, 0.5, 0.01, "as it came in");
    assert_near(second, 0.25, 0.01, "at half");
    assert_eq!(third, 0.0, "muted");
    settings.layers[1].on = false;
    assert_eq!(peaks(&settings)[1], 0.0, "off");
    settings.bypass = true;
    assert_eq!(peaks(&settings), [0.0; LAYERS], "bypassed");
}

#[test]
fn switching_layers_does_not_click() {
    // The sharpest bend of the wave, which a click exceeds by far.
    let bend = |samples: &[f32]| {
        samples.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0, f32::max)
    };
    let step = RATE as usize / 2;
    let input = sine(220.0, 4.0);
    let mut chain = Chain::new(RATE);
    let (mut left, mut right) = (input.clone(), input);
    let mut settings = all_off();
    settings.layers[1] = late_layer();
    let steady = 2.0 * bend(&left);
    for (round, (left, right)) in left.chunks_mut(step).zip(right.chunks_mut(step)).enumerate() {
        settings.layers[1].on = matches!(round, 1 | 2 | 5);
        settings.layers[1].mute = round == 2;
        settings.layers[1].pan = if round == 5 { -1.0 } else { 0.0 };
        settings.layers[0].solo = round == 4;
        settings.layers[0].on = round != 6;
        chain.process(&settings, left, right, None);
    }
    let sharpest = bend(&left[step / 2..]);
    assert!(sharpest < 3.0 * steady, "bends by {sharpest}, steady {steady}");
}

/// A steady 220 Hz played through the synth voice with this wave, after `before` played first.
fn synth_wave(before: Option<Wave>, wave: Wave) -> Vec<f32> {
    let mut settings = all_off();
    settings.layers[0].synth_voice.0 = true;
    let mut chain = Chain::new(RATE);
    let input: Vec<f32> = sine(220.0, 4.0).iter().map(|x| 0.3 * x).collect();
    let mut output = vec![];
    // An odd length, so the first wave stops partway through a cycle.
    for (wave, count) in [(before.unwrap_or(wave), 48_077), (wave, input.len() - 48_077)] {
        let voice = &mut settings.layers[0].synth_voice.1;
        voice.wave = wave;
        (voice.sub, voice.detune_cents, voice.vibrato_cents) = (0.0, 0.0, 0.0);
        (voice.breath, voice.chiff, voice.mix) = (0.0, 0.0, 1.0);
        voice.decay_seconds = f32::INFINITY;
        let start = output.len();
        let (mut left, mut right) =
            (input[start..start + count].to_vec(), input[start..start + count].to_vec());
        chain.process(&settings, &mut left, &mut right, None);
        output.extend(left);
    }
    output
}

#[test]
fn synth_waves_have_their_harmonics_and_no_others() {
    // The level of each harmonic against the first: 1/k for a saw, only the odd ones for a square,
    // and every fourth missing from a quarter-wide pulse.
    let pulse = |k: f32| (k * TAU / 8.0).sin().abs() / (TAU / 8.0).sin() / k;
    type Share = fn(f32) -> f32;
    let expected: [(Wave, &str, Share); 4] = [
        (Wave::Saw, "saw", |k| 1.0 / k),
        (Wave::Square, "square", |k| (k % 2.0) / k),
        (Wave::Pulse, "pulse", pulse),
        (Wave::Sine, "sine", |k| if k == 1.0 { 1.0 } else { 0.0 }),
    ];
    for (wave, name, share) in expected {
        let output = synth_wave(None, wave);
        let first = tone_db(&output, 220.0);
        for k in 2..=12 {
            let level = tone_db(&output, 220.0 * k as f32) - first;
            let wanted = gain_to_db(share(k as f32));
            if wanted < -60.0 {
                assert!(level < -45.0, "{name}: harmonic {k} at {level} dB");
            } else {
                assert_near(level, wanted, 0.7, &format!("{name}: harmonic {k}"));
            }
        }
        assert!(tone_db(&output, 330.0) - first < -45.0, "{name}: between its harmonics");
        // The 440 periods of the last two seconds.
        let tail = &output[output.len() - 2 * RATE as usize..];
        let offset = tail.iter().sum::<f32>() / tail.len() as f32;
        assert!(offset.abs() < 0.002, "{name}: off centre by {offset}");
    }
}

/// The tine's tone depends on how its two sines line up, which must not depend on the past.
#[test]
fn tine_sounds_the_same_whatever_played_before() {
    let fresh = synth_wave(None, Wave::Tine);
    for before in [Wave::Saw, Wave::Bell] {
        let output = synth_wave(Some(before), Wave::Tine);
        for k in 1..=3 {
            let hz = 220.0 * k as f32;
            assert_near(tone_db(&output, hz), tone_db(&fresh, hz), 0.3, &format!("harmonic {k}"));
        }
        let tail = &output[output.len() - 2 * RATE as usize..];
        let offset = tail.iter().sum::<f32>() / tail.len() as f32;
        assert!(offset.abs() < 0.002, "off centre by {offset}");
    }
}

/// How far each harmonic of a 220 Hz note, from the second on, stands from the note, in dB.
fn harmonics(settings: &Settings, level: f32) -> [f32; 5] {
    let output = run(settings, sine(220.0, 1.0).iter().map(|x| x * level).collect());
    std::array::from_fn(|i| tone_db(&output, 220.0 * (i + 2) as f32) - tone_db(&output, 220.0))
}

fn with_drive(settings: DriveSettings) -> Settings {
    let mut all = all_off();
    all.layers[0].drive = (true, settings);
    all
}

/// Plucked at 110 Hz, once a second, each at a peak in dB, fading by 12 dB a second until
/// the hand stops it shortly before the next.
fn picked_at(peaks_db: &[f32]) -> Vec<f32> {
    let mut output = Vec::new();
    for db in peaks_db {
        output.extend((0..RATE as usize).map(|i| {
            let t = i as f32 / RATE;
            let stop = ((0.96 - t) / 0.02).clamp(0.0, 1.0);
            stop * db_to_gain(db - 12.0 * t) * (t / 0.002).min(1.0) * (TAU * 110.0 * t).sin()
        }));
    }
    output
}

#[test]
fn quiet_boost_lifts_soft_notes_clean_and_leaves_hard_ones_and_noise() {
    let peaks = [-36.0, -12.0, -36.0, -24.0, -12.0, -36.0];
    let through = |quiet_db| {
        run(
            &with_drive(DriveSettings { quiet_db, ..drive(DriveKind::Overdrive, 12.0) }),
            picked_at(&peaks),
        )
    };
    let (plain, lifted) = (through(0.0), through(12.0));
    let part = |sound: &[f32], note: usize, from: f32, to: f32| {
        let at = |t: f32| ((note as f32 + t) * RATE) as usize;
        sound[at(from)..at(to)].to_vec()
    };
    for (note, peak) in peaks.into_iter().enumerate() {
        let gain =
            power_db(&part(&lifted, note, 0.05, 0.4)) - power_db(&part(&plain, note, 0.05, 0.4));
        let expected = match peak {
            -36.0 => 11.0..12.5,
            -24.0 => 5.0..9.0,
            _ => -0.1..1.5,
        };
        assert!(expected.contains(&gain), "note {note} at {peak} dB: {gain} dB louder");
        // The hard ones still fade out.
        let steps: Vec<f32> = (0..8)
            .map(|i| 0.05 + 0.1 * i as f32)
            .map(|t| power_db(&part(&lifted, note, t, t + 0.1)))
            .collect();
        assert!(steps.windows(2).all(|pair| pair[1] < pair[0]), "note {note} swells: {steps:?}");
    }
    // As clean as without: the third harmonic is as far below the note.
    let dirt = |sound: &[f32]| {
        let note = part(sound, 0, 0.1, 0.9);
        tone_db(&note, 330.0) - tone_db(&note, 110.0)
    };
    assert!((dirt(&lifted) - dirt(&plain)).abs() < 0.5, "{} from {}", dirt(&lifted), dirt(&plain));
    let hum = |quiet_db| {
        let hum = sine(100.0, 1.0).iter().map(|x| 0.0008 * x).collect();
        power_db(&run(
            &with_drive(DriveSettings { quiet_db, ..drive(DriveKind::Overdrive, 12.0) }),
            hum,
        ))
    };
    assert!((hum(18.0) - hum(0.0)).abs() < 0.1, "hum gets louder");
}

/// Every effect off but the automatic level, which starts at these gains.
fn with_auto_level(found: [f32; 2]) -> (Settings, std::sync::Arc<auto_level::Found>) {
    use std::sync::atomic::Ordering;
    let gains = std::sync::Arc::new(auto_level::Found::default());
    gains.input_db.store(found[0], Ordering::Relaxed);
    gains.output_db.store(found[1], Ordering::Relaxed);
    let auto = auto_level::AutoLevelSettings {
        lowest_db: -15.0,
        highest_db: -9.0,
        is_held: false,
        found: gains.clone(),
    };
    (Settings { auto_level: Some(auto), ..all_off() }, gains)
}

fn found(gains: &auto_level::Found) -> [f32; 2] {
    [&gains.input_db, &gains.output_db].map(|gain| gain.load(std::sync::atomic::Ordering::Relaxed))
}

/// Hard and soft notes, 18 dB apart, for ten seconds.
const HARD_AND_SOFT: [f32; 10] =
    [-12.0, -30.0, -12.0, -30.0, -12.0, -30.0, -12.0, -30.0, -12.0, -30.0];

#[test]
fn auto_level_brings_any_guitar_to_the_range_and_keeps_its_dynamics() {
    for off_db in [-35.0, -15.0, 0.0, 10.0] {
        let input: Vec<f32> =
            picked_at(&HARD_AND_SOFT).iter().map(|x| db_to_gain(off_db) * x).collect();
        let (settings, gains) = with_auto_level([0.0; 2]);
        let output = run(&settings, input.clone());
        let part = |note: usize| {
            let from = note * RATE as usize;
            &output[from..from + RATE as usize / 2]
        };
        let peak_db = |x: &[f32]| gain_to_db(x.iter().fold(0.0f32, |most, x| most.max(x.abs())));
        let (hard, soft) = (peak_db(part(8)), peak_db(part(9)));
        assert!((-15.5..-8.5).contains(&hard), "{off_db}: hard notes at {hard} dB");
        assert!((hard - soft - 18.0).abs() < 1.0, "{off_db}: {} dB apart", hard - soft);
        assert!(found(&gains)[1].abs() < 0.5, "{off_db}: nothing changed the loudness");
    }
}

#[test]
fn auto_level_leaves_soft_passages_and_noise_alone() {
    let mut peaks = vec![-12.0; 4];
    peaks.extend([-34.0; 16]);
    let (settings, gains) = with_auto_level([0.0; 2]);
    run(&settings, picked_at(&peaks));
    assert!(found(&gains)[0].abs() < 0.1, "a soft passage moved it by {} dB", found(&gains)[0]);
    let (settings, gains) = with_auto_level([6.0, 0.0]);
    run(&settings, sine(50.0, 8.0).iter().map(|x| 0.001 * x).collect());
    assert!((found(&gains)[0] - 6.0).abs() < 0.1, "hum moved it to {} dB", found(&gains)[0]);
}

#[test]
fn auto_level_evens_out_sounds_and_holds_still_when_locked() {
    let input = picked_at(&HARD_AND_SOFT);
    for level_db in [-12.0, 12.0] {
        let (mut settings, gains) = with_auto_level([0.0; 2]);
        settings.layers[0].level_db = level_db;
        run(&settings, input.clone());
        let even = found(&gains)[1];
        assert!((even + level_db).abs() < 1.6, "{even} dB for a sound at {level_db} dB");
    }
    let (mut settings, gains) = with_auto_level([4.0, -3.0]);
    settings.layers[0].level_db = 6.0;
    settings.auto_level.as_mut().unwrap().is_held = true;
    let output = run(&settings, input.iter().map(|x| 0.5 * x).collect());
    assert_eq!(found(&gains), [4.0, -3.0]);
    let expected = db_to_gain(4.0 + 6.0 - 3.0) * 0.5;
    let latency = latency();
    for at in (RATE as usize..9 * RATE as usize).step_by(997) {
        assert!((output[at + latency] - expected * input[at]).abs() < 1e-3, "at {at}");
    }
}

/// Plays takes (see `preset_report`) through every drive at three settings and every
/// acoustic guitar. Prints how much louder
/// each makes them to the ear, which the trims in its voicings keep alike, then how far its lows,
/// mids and highs stand from the whole. Run it like `cpu_cost`.
#[test]
#[ignore]
fn drive_report() {
    let paths = std::env::var("EIGHTFOLD_AUDIO").expect("EIGHTFOLD_AUDIO lists WAV files");
    let takes: Vec<Vec<f32>> = paths.split(';').map(read_wav).collect();
    let through = |sound: &[f32], filters: &[Coefficients]| {
        let mut sound = sound.to_vec();
        for filter in filters {
            let mut state = Svf::default();
            sound.iter_mut().for_each(|x| *x = state.process(filter, *x));
        }
        sound
    };
    // About as ITU-R BS.1770 weighs them.
    let ear = [
        Coefficients::high_shelf(RATE, 1_500.0, 0.7, 4.0),
        Coefficients::high_pass(RATE, 38.0, 0.5),
    ];
    let low = |hz| Coefficients::low_pass(RATE, hz, BUTTERWORTH_Q);
    let high = |hz| Coefficients::high_pass(RATE, hz, BUTTERWORTH_Q);
    let bands = [vec![low(250.0)], vec![high(250.0), low(2_000.0)], vec![high(2_000.0)]];
    println!("kind drive louder   lows   mids  highs");
    let drives = DRIVES.iter().flat_map(|kind| {
        [8.0, 18.0, 28.0]
            .map(|db| (format!("{:>4} {db:>5}", *kind as u8), with_drive(drive(*kind, db))))
    });
    let amps = AMPS.iter().flat_map(|kind| {
        [8.0, 18.0, 28.0].map(|db| {
            let mut settings = all_off();
            settings.layers[0].amp = amp(*kind, db, 6.0);
            (format!("amp {} {db:>5}", *kind as u8), settings)
        })
    });
    let guitars =
        ACOUSTICS.map(|kind| (format!("acoustic {}", kind as u8), acoustic(kind, |_| ())));
    for (name, settings) in std::iter::once(("untreated".to_owned(), all_off()))
        .chain(drives)
        .chain(guitars)
        .chain(amps)
    {
        let mut sums = [0.0; 4];
        for take in &takes {
            let output = run(&settings, take.clone());
            sums[0] += power_db(&through(&output, &ear)) - power_db(&through(take, &ear));
            for (sum, band) in sums[1..].iter_mut().zip(&bands) {
                *sum += power_db(&through(&output, band)) - power_db(&output);
            }
        }
        let [louder, lows, mids, highs] = sums.map(|sum| sum / takes.len() as f32);
        println!("{name} {louder:>6.1} {lows:>6.1} {mids:>6.1} {highs:>6.1}");
    }
}

#[test]
fn drive_types_differ_as_promised() {
    let [octave, ..] = harmonics(&with_drive(drive(DriveKind::Octave, 24.0)), 0.15);
    assert!(octave > 6.0, "octave at {octave} dB");
    // One stage each, driven equally far past its bend: rounding makes fewer high harmonics than a hard edge.
    let [.., soft, _] = harmonics(&with_drive(drive(DriveKind::Screamer, 13.5)), 0.15);
    let [.., hard, _] = harmonics(&with_drive(drive(DriveKind::Hard, 10.0)), 0.15);
    assert!(hard > soft, "fifth harmonic at {hard} dB hard, {soft} dB soft");
    let [even, ..] = harmonics(&with_drive(drive(DriveKind::Warm, 18.0)), 0.15);
    let [warm, ..] = harmonics(&with_drive(drive(DriveKind::Tube, 18.0)), 0.15);
    assert!(even < -60.0 && warm > -25.0, "second harmonic at {even} and {warm} dB");
    // Folding keeps changing with the level, where clipping has long settled.
    let folded = |level| harmonics(&with_drive(drive(DriveKind::Folder, 34.0)), level)[1];
    assert!((folded(0.05) - folded(0.1)).abs() > 3.0, "{} and {}", folded(0.05), folded(0.1));
}

#[test]
fn drive_types_stay_clear_of_aliasing() {
    for kind in DRIVES {
        let input = sine(5_000.0, 1.0).iter().map(|x| x * 0.15).collect();
        let settings = DriveSettings { tone_hz: 12_000.0, ..drive(kind, 24.0) };
        let output = run(&with_drive(settings), input);
        let loudest = tone_db(&output, 5_000.0).max(tone_db(&output, 10_000.0));
        for hz in [1_000.0, 2_000.0, 3_000.0, 4_000.0, 7_000.0, 8_000.0] {
            let alias = tone_db(&output, hz) - loudest;
            assert!(alias < -40.0, "{}: {alias} dB at {hz} Hz", kind as u8);
        }
    }
}

#[test]
fn drive_knobs_shape_the_clipping() {
    for kind in [DriveKind::Overdrive, DriveKind::Distortion, DriveKind::Hard, DriveKind::Warm] {
        let second =
            |bias| harmonics(&with_drive(DriveSettings { bias, ..drive(kind, 24.0) }), 0.15)[0];
        assert!(second(-1.0) < -40.0, "{}: {} dB when even", kind as u8, second(-1.0));
        assert!(second(1.0) > -20.0, "{}: {} dB when lopsided", kind as u8, second(1.0));
    }
    // Too quiet to clip.
    let level = |hz: f32, change: fn(&mut DriveSettings)| {
        let mut settings = drive(DriveKind::Overdrive, 0.0);
        change(&mut settings);
        let input = sine(hz, 1.0).iter().map(|x| x * 0.005).collect();
        tone_db(&run(&with_drive(settings), input), hz)
    };
    let gained = |hz, change| level(hz, change) - level(hz, |_| ());
    assert_near(gained(700.0, |drive| drive.mid_db = 6.0), 6.0, 0.3, "mid");
    // From 100 to 400 Hz: a twelve dB per octave slope starts four times higher.
    assert!(gained(60.0, |drive| drive.low_cut_octaves = 2.0) < -20.0, "low cut up");
    assert!(gained(60.0, |drive| drive.low_cut_octaves = -2.0) > 6.0, "low cut down");
}

const ACOUSTICS: [AcousticKind; 3] =
    [AcousticKind::Steel, AcousticKind::Twelve, AcousticKind::Nylon];

fn acoustic(kind: AcousticKind, change: impl Fn(&mut AcousticSettings)) -> Settings {
    let mut all = all_off();
    let mut settings =
        AcousticSettings { kind, body: 0.5, tone_db: 0.0, attack: 0.5, pairs: 0.6, mix: 1.0 };
    change(&mut settings);
    all.layers[0].acoustic = (true, settings);
    all
}

/// Prints how much louder each acoustic guitar makes takes (see `preset_report`) to the ear, then
/// how far each octave from 62 Hz to 16 kHz stands from the loudest. Run it like `cpu_cost`.
#[test]
#[ignore]
fn acoustic_report() {
    let paths = std::env::var("EIGHTFOLD_AUDIO").expect("EIGHTFOLD_AUDIO lists WAV files");
    let takes: Vec<Vec<f32>> = paths.split(';').map(read_wav).collect();
    let through = |sound: &[f32], filter: Coefficients| -> Vec<f32> {
        let mut state = Svf::default();
        sound.iter().map(|x| state.process(&filter, *x)).collect()
    };
    let ear = |sound: &[f32]| {
        let lifted = through(sound, Coefficients::high_shelf(RATE, 1_500.0, 0.7, 4.0));
        power_db(&through(&lifted, Coefficients::high_pass(RATE, 38.0, 0.5)))
    };
    println!("guitar     louder    62   125   250   500    1k    2k    4k    8k   16k");
    let guitars = ACOUSTICS.map(|kind| (kind as u8 as i8, acoustic(kind, |_| ())));
    for (name, settings) in std::iter::once((-1, all_off())).chain(guitars) {
        let (mut louder, mut octaves) = (0.0, [0.0; 9]);
        for take in &takes {
            let output = run(&settings, take.clone());
            louder += (ear(&output) - ear(take)) / takes.len() as f32;
            for (octave, sum) in octaves.iter_mut().enumerate() {
                let band = Coefficients::band_pass(RATE, 62.5 * (octave as f32).exp2(), 1.4);
                let band = through(&through(&output, band), band);
                *sum += (power_db(&band) - power_db(&output)) / takes.len() as f32;
            }
        }
        let most = octaves.iter().copied().fold(f32::MIN, f32::max);
        let shown: String = octaves.iter().map(|x| format!("{:>6.1}", x - most)).collect();
        println!("{name:>9} {louder:>7.1} {shown}");
    }
}

#[test]
fn acoustic_types_differ_as_promised() {
    // The highs against the middle.
    let bright = |kind| {
        let level = |hz: f32| {
            let input = sine(hz, 1.0).iter().map(|x| x * 0.01).collect();
            tone_db(&run(&acoustic(kind, |guitar| guitar.pairs = 0.0), input), hz)
        };
        level(6_000.0) - level(700.0)
    };
    let [steel, _, nylon] = ACOUSTICS.map(bright);
    assert!(steel > 6.0 && nylon < 0.0, "steel at {steel} dB, nylon at {nylon} dB");

    // A note over the low E string, which can be silent.
    let both = |hz, low: f32| -> Vec<f32> {
        sine(hz, 2.0).iter().zip(sine(82.4, 2.0)).map(|(x, y)| 0.1 * x + low * y).collect()
    };
    let octave = |kind, hz: f32, pairs, low: f32| {
        let settings = acoustic(kind, |guitar| guitar.pairs = pairs);
        let output = run(&settings, both(hz, low));
        // It wanders around the exact octave, so all that is near it counts.
        let near = |hz| {
            let band = Coefficients::band_pass(RATE, hz, 20.0);
            let mut states = [Svf::default(); 3];
            let near: Vec<f32> = output
                .iter()
                .map(|x| states.iter_mut().fold(*x, |x, state| state.process(&band, x)))
                .collect();
            power_db(&near[near.len() / 2..])
        };
        near(2.0 * hz) - near(hz)
    };
    // The pairs of the low four strings are an octave apart, those of the open B and E in unison.
    for hz in [110.0, 147.0, 196.0] {
        let level = octave(AcousticKind::Twelve, hz, 1.0, 0.0);
        assert!(level > -25.0, "{hz} Hz: octave at {level} dB");
    }
    for hz in [247.0, 330.0] {
        let level = octave(AcousticKind::Twelve, hz, 1.0, 0.0);
        assert!(level < -50.0, "{hz} Hz: octave at {level} dB");
        let level = octave(AcousticKind::Twelve, hz, 1.0, 0.03);
        assert!(level > -25.0, "{hz} Hz over a low note: octave at {level} dB");
    }
    assert!(octave(AcousticKind::Steel, 196.0, 1.0, 0.0) < -40.0);
}

#[test]
fn acoustic_bodies_ring_and_picks_stand_out() {
    // How much is left right after a low note is cut off.
    let ringing = |body| {
        let mut input: Vec<f32> = sine(100.0, 0.5).iter().map(|x| x * 0.2).collect();
        let end = input.len();
        input.resize(end + RATE as usize / 4, 0.0);
        let output = run(&acoustic(AcousticKind::Steel, |guitar| guitar.body = body), input);
        power_db(&output[end + 480..end + 2_400])
    };
    assert!(ringing(1.0) > ringing(0.0) + 12.0, "{} and {} dB", ringing(1.0), ringing(0.0));

    // The start of a note against its middle.
    let snap = |attack| {
        let settings = acoustic(AcousticKind::Steel, |guitar| guitar.attack = attack);
        let output = run(&settings, plucks(2.0));
        let note = &output[RATE as usize..];
        power_db(&note[..480]) - power_db(&note[7_200..9_600])
    };
    assert!(snap(1.0) > snap(0.0) + 2.0, "{} and {} dB", snap(1.0), snap(0.0));

    // A fingertip on nylon starts notes softer than a pick on steel.
    let [steel, _, nylon] = ACOUSTICS.map(|kind| {
        let note = &run(&acoustic(kind, |_| ()), plucks(2.0))[RATE as usize..];
        power_db(&note[..480]) - power_db(&note[2_400..4_800])
    });
    assert!(nylon < steel - 3.0, "nylon at {nylon} dB, steel at {steel} dB");
}

#[test]
fn acoustic_notes_lose_their_highs_first() {
    // How far a held tone, which an electric guitar would sustain, falls in a second.
    let fall = |kind, hz| {
        let input = sine(hz, 1.5).iter().map(|x| x * 0.1).collect();
        let output = run(&acoustic(kind, |guitar| guitar.pairs = 0.0), input);
        let part =
            |from: f32| power_db(&output[(from * RATE) as usize..((from + 0.1) * RATE) as usize]);
        part(0.2) - part(1.2)
    };
    for (kind, least) in [(AcousticKind::Steel, 5.0), (AcousticKind::Nylon, 5.0)] {
        let (low, high) = (fall(kind, 200.0), fall(kind, 5_000.0));
        assert!(low > 2.0 && high > low + least, "{low} dB low, {high} dB high");
    }
}

#[test]
fn changing_the_acoustic_does_not_click() {
    let input: Vec<f32> = sine(220.0, 1.0).iter().map(|x| x * 0.2).collect();
    let mut chain = Chain::new(RATE);
    let mut output = Vec::new();
    for (part, input) in input.chunks(4_800).enumerate() {
        let (mut left, mut right) = (input.to_vec(), input.to_vec());
        let settings = acoustic(ACOUSTICS[(part / 3) % 3], |guitar| guitar.pairs = 0.0);
        chain.process(&settings, &mut left, &mut right, None);
        output.extend(left);
    }
    let most = |sound: &[f32]| sound.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    let steady = [9_600, 24_000, 38_400].map(|at| most(&output[at..at + 4_400]));
    let steady = steady.into_iter().fold(0.0, f32::max);
    assert!(most(&output[14_000..]) < 1.5 * steady, "{} of {steady}", most(&output[14_000..]));
}

#[test]
fn drive_types_have_their_own_tone() {
    // Too quiet to clip.
    let level = |kind, hz: f32, mid_db| {
        let settings = DriveSettings { mid_db, ..drive(kind, 0.0) };
        let input = sine(hz, 1.0).iter().map(|x| x * 0.005).collect();
        tone_db(&run(&with_drive(settings), input), hz)
    };
    for (kind, hz) in [(DriveKind::Distortion, 550.0), (DriveKind::BigFuzz, 900.0)] {
        assert_near(level(kind, hz, 6.0) - level(kind, hz, 0.0), 6.0, 0.3, "mid");
        let hollow = level(kind, hz, 0.0) - level(kind, 150.0, 0.0);
        assert!(hollow < -1.5, "{}: mids at {hollow} dB", kind as u8);
    }
    // The bass cut before its clipping would leave 28 dB less, but some passes beside it.
    let bass = level(DriveKind::Screamer, 60.0, 0.0) - level(DriveKind::Screamer, 720.0, 0.0);
    assert!((-20.0..-8.0).contains(&bass), "bass at {bass} dB");
    // The gentle ones keep the whole range, and tape bends it.
    let against_mids = |kind, hz| level(kind, hz, 0.0) - level(kind, 1_000.0, 0.0);
    assert_near(against_mids(DriveKind::Warm, 80.0), 0.0, 0.3, "lows of Warm");
    assert_near(against_mids(DriveKind::Tube, 80.0), 0.0, 0.3, "lows of Tube");
    assert!(against_mids(DriveKind::Tape, 80.0) > 1.5, "no lift in the lows of Tape");
    let highs = |kind| {
        let settings = DriveSettings { tone_hz: 12_000.0, ..drive(kind, 0.0) };
        let input = sine(7_500.0, 1.0).iter().map(|x| x * 0.005).collect();
        tone_db(&run(&with_drive(settings), input), 7_500.0)
    };
    assert!(highs(DriveKind::Tape) < highs(DriveKind::Warm) - 2.0, "highs of Tape not rounded");
}

#[test]
fn the_lows_of_a_drive_can_be_driven_on_their_own() {
    let measure = |lows_db, level: f32| {
        let settings = with_drive(DriveSettings { lows_db, ..drive(DriveKind::Warm, 18.0) });
        let output = run(&settings, sine(60.0, 1.0).iter().map(|x| x * level).collect());
        [tone_db(&output, 60.0), tone_db(&output, 180.0)]
    };
    let [quiet, harder] = [measure(0.0, 0.001), measure(18.0, 0.001)];
    assert_near(harder[0], quiet[0], 0.5, "level of the lows");
    let third = |lows_db| {
        let [note, third] = measure(lows_db, 0.05);
        third - note
    };
    assert!(third(-18.0) < third(0.0) - 15.0, "lows still driven");
    assert!(third(18.0) > third(0.0) + 5.0, "lows not driven harder");
}

#[test]
fn crusher_follows_quiet_playing_and_softens_its_top() {
    let crushed = |settings: CrusherSettings, input: Vec<f32>| {
        let mut all = all_off();
        all.layers[0].crusher = (true, settings);
        run(&all, input)
    };
    let quiet: Vec<f32> = sine(220.0, 1.0).iter().map(|x| x * 0.02).collect();
    let coarse = |follow| CrusherSettings { bits: 2.0, follow, ..CRUSHER };
    let fixed = crushed(coarse(0.0), quiet.clone());
    assert!(power_db(&fixed[RATE as usize / 2..]) < -80.0, "fixed steps swallow it");
    let followed = crushed(coarse(1.0), quiet.clone());
    assert_near(power_db(&followed) - power_db(&quiet), 0.0, 3.0, "loudness");
    // Below the quietest playing it follows, noise is still swallowed.
    let hiss = noise(5, RATE as usize).iter().map(|x| x * 1e-4).collect();
    let hiss = crushed(coarse(1.0), hiss);
    assert!(power_db(&hiss[RATE as usize / 2..]) < -100.0, "crushes the noise loud");

    let top = |tone_hz| {
        let settings = CrusherSettings { bits: 16.0, tone_hz, ..CRUSHER };
        tone_db(&crushed(settings, sine(8_000.0, 1.0)), 8_000.0)
    };
    assert_near(top(20_000.0), 0.0, 0.1, "open");
    assert_near(top(4_000.0), -12.0, 3.0, "tone");
}

#[test]
fn amp_knobs_shape_its_clipping_and_blend_in_the_dry_sound() {
    let with = |settings: AmpSettings| {
        let mut all = all_off();
        all.layers[0].amp = (true, settings);
        all
    };
    let crunch = || amp(AmpKind::Crunch, 24.0, 0.0).1;
    let second = |bias| harmonics(&with(AmpSettings { bias, ..crunch() }), 0.15)[0];
    assert!(second(-1.0) < -50.0, "{} dB when even", second(-1.0));
    assert!(second(1.0) > second(0.0), "{} dB, {} dB as it was", second(1.0), second(0.0));

    let clean = || amp(AmpKind::Clean, 0.0, 0.0).1;
    let low = |low_cut_octaves| {
        let settings = with(AmpSettings { low_cut_octaves, ..clean() });
        tone_db(&run(&settings, sine(60.0, 1.0).iter().map(|x| x * 0.01).collect()), 60.0)
    };
    assert!(low(2.0) < low(0.0) - 12.0 && low(-2.0) > low(0.0) + 2.0, "low cut");

    let pushed = || amp(AmpKind::Crunch, 30.0, 18.0).1;
    let dip = |sag| {
        let mut input = vec![0.0; (0.2 * RATE) as usize];
        input.extend(sine(220.0, 1.0).iter().map(|x| x * 0.3));
        let output = run(&with(AmpSettings { sag, ..pushed() }), input);
        let level =
            |from: f32, to: f32| power_db(&output[(from * RATE) as usize..(to * RATE) as usize]);
        level(0.21, 0.23) - level(0.8, 1.0)
    };
    assert!(dip(0.0) < 0.5 && dip(2.0) > dip(1.0) + 1.0, "{} {} {}", dip(0.0), dip(1.0), dip(2.0));

    let dry = run(&with(AmpSettings { mix: 0.0, ..pushed() }), sine(1_000.0, 1.0));
    assert_near(tone_db(&dry, 1_000.0), 0.0, 0.1, "dry path");
}

/// An amp with its knobs in the middle and a capture in it.
fn captured(file: &[u8], sample_rate: f32) -> AmpSettings {
    let (_, settings) = amp(AmpKind::Crunch, 18.0, 6.0);
    settings.capture.send(Some(Box::new(Capture::new(file, sample_rate).unwrap())));
    settings
}

#[test]
fn a_capture_replaces_the_amp_at_any_sample_rate() {
    for (rate, made_at) in [(48_000.0, 48_000), (44_100.0, 48_000), (96_000.0, 44_100)] {
        let play = |settings: AmpSettings, input: &[f32]| {
            let mut all = all_off();
            all.layers[0].amp = (true, settings);
            let mut chain = Chain::new(rate);
            let (mut left, mut right) = (input.to_vec(), input.to_vec());
            chain.process(&all, &mut left, &mut right, None);
            assert_eq!(left, right);
            (left, chain.latency())
        };
        let wire = || captured(&capture_files::wire(made_at, ""), rate);
        let low = |i: usize| 0.2 * (i as f32 * TAU * 800.0 / rate).sin();
        let input: Vec<f32> = (0..rate as usize).map(low).collect();
        let without = Chain::new(rate).latency();
        for mix in [0.0, 0.5, 1.0] {
            let (output, late) = play(AmpSettings { mix, ..wire() }, &input);
            assert_eq!(late > without, rate != made_at as f32, "reports what the rates cost");
            for at in rate as usize / 2..input.len() {
                assert_near(output[at], input[at - late], 3e-3, "passed on");
            }
        }
        // It comes out as loud as it goes in, however hard it is driven, until Level says so.
        for gain_db in [0.0, 18.0, 40.0] {
            let file = capture_files::wavenet(made_at, "");
            let settings = || AmpSettings { gain_db, ..captured(&file, rate) };
            let level = |settings| power_db(&play(settings, &input).0) - power_db(&input);
            assert_near(level(settings()), 0.0, 6.0, "loudness");
            let louder = level(AmpSettings { level_db: 6.0, ..settings() });
            assert_near(louder - level(settings()), 6.0, 0.1, "level");
        }
    }
}

#[test]
fn a_capture_follows_its_input_level_and_the_knobs() {
    // How much of the sound its clipping adds.
    let dirt = |more: &str, gain_db: f32| {
        let mut all = all_off();
        let file = capture_files::wavenet(48_000, more);
        all.layers[0].amp = (true, AmpSettings { gain_db, ..captured(&file, RATE) });
        let output = run(&all, sine(220.0, 1.0).iter().map(|x| 0.3 * x).collect());
        tone_db(&output, 660.0) - tone_db(&output, 220.0)
    };
    let plain = dirt("", 18.0);
    assert!(dirt("", 34.0) > plain + 6.0, "gain drives it");
    // Made for a level 12 dB hotter than an interface's, so it gets that much less.
    let calibrated = dirt(r#", "metadata": {"input_level_dbu": 24.0}"#, 30.0);
    assert_near(calibrated, plain, 0.5, "calibration");

    let level = |hz: f32, change: fn(&mut AmpSettings)| {
        let mut all = all_off();
        let mut settings = captured(&capture_files::wire(48_000, ""), RATE);
        change(&mut settings);
        all.layers[0].amp = (true, settings);
        tone_db(&run(&all, sine(hz, 1.0)), hz)
    };
    assert_near(level(40.0, |amp| amp.bass_db = 6.0), 6.0, 1.0, "bass");
    assert_near(level(650.0, |amp| amp.mid_db = 6.0), 6.0, 0.5, "mid");
    assert_near(level(9_000.0, |amp| amp.treble_db = 6.0), 6.0, 1.0, "treble");
}

/// The second side is only worked out while it differs, and must then sound as if it always were.
#[test]
fn a_capture_plays_both_sides_when_they_differ() {
    let mut all = all_off();
    all.layers[0].amp = (true, captured(&capture_files::wire(44_100, ""), RATE));
    let mut chain = Chain::new(RATE);
    let input: Vec<f32> = sine(220.0, 4.0).iter().map(|x| 0.3 * x).collect();
    let (mut left, mut right) = (input.clone(), input.clone());
    let second = RATE as usize;
    // The second second is upside down on the right.
    for (at, sample) in right[second..2 * second].iter_mut().enumerate() {
        *sample *= (1.0 - at as f32 / 480.0).max(-1.0);
    }
    // As it is behind the filter that takes out offsets.
    let filtered = |sound: &[f32]| -> Vec<f32> {
        let high_pass = svf::Coefficients::high_pass(RATE, amp::OFFSET_HZ, svf::BUTTERWORTH_Q);
        let mut filter = svf::Svf::default();
        sound.iter().map(|x| filter.process(&high_pass, *x)).collect()
    };
    let wanted = [&left, &right].map(|side| filtered(side));
    for (left, right) in left.chunks_mut(300).zip(right.chunks_mut(300)) {
        chain.process(&all, left, right, None);
    }
    let late = chain.latency();
    for at in 5_000..input.len() {
        assert_near(left[at], wanted[0][at - late], 3e-3, "left");
        // It takes a moment to come in.
        if !(second..second + 6_000).contains(&at) {
            assert_near(right[at], wanted[1][at - late], 3e-3, "right");
        }
    }
}

#[test]
fn changing_captures_while_playing_neither_clicks_nor_allocates() {
    let mut all = all_off();
    let (_, settings) = amp(AmpKind::Clean, 0.0, 0.0);
    let to = settings.capture.clone();
    all.layers[0].amp = (true, settings);
    let build = |file: Vec<u8>| Some(Box::new(Capture::new(&file, RATE).unwrap()));
    let steps = [
        build(capture_files::wavenet(48_000, "")),
        build(capture_files::wire(48_000, "")),
        build(capture_files::wavenet(44_100, "")),
        None,
    ];
    let input: Vec<f32> = sine(110.0, 2.5).iter().map(|x| 0.05 * x).collect();
    let (mut left, mut right) = (input.clone(), input.iter().map(|x| -x).collect::<Vec<_>>());
    let step = input.len() / (steps.len() + 1);
    let mut chain = Chain::new(RATE);
    let mut steps = steps.into_iter();
    for (round, (left, right)) in left.chunks_mut(step).zip(right.chunks_mut(step)).enumerate() {
        if round > 0
            && let Some(step) = steps.next()
        {
            to.send(step);
        }
        COUNTING.with(|on| on.set(true));
        for (left, right) in left.chunks_mut(100).zip(right.chunks_mut(100)) {
            chain.process(&all, left, right, None);
        }
        COUNTING.with(|on| on.set(false));
    }
    assert_eq!(ALLOCATIONS.with(std::cell::Cell::get), 0);
    let sharpest = left[step / 2..].windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs());
    let sharpest = sharpest.fold(0.0f32, f32::max);
    let loudest = left.iter().fold(0.0f32, |a, b| a.max(b.abs()));
    assert!(sharpest < 0.01 * loudest, "bends by {sharpest}, {loudest} high");
}

/// What captures cost. Run it like `cpu_cost`, with `EIGHTFOLD_CAPTURES` listing files,
/// `;`-separated.
#[test]
#[ignore]
fn capture_cost() {
    let files = std::env::var("EIGHTFOLD_CAPTURES").expect("EIGHTFOLD_CAPTURES lists captures");
    for (path, rate) in files.split(';').flat_map(|path| [(path, 48_000.0), (path, 44_100.0)]) {
        let file = std::fs::read(path).unwrap();
        let start = std::time::Instant::now();
        let mut all = all_off();
        all.layers[0].amp = (true, captured(&file, rate));
        let load = start.elapsed().as_secs_f64() * 1e3;
        let mut chain = Chain::new(rate);
        for stereo in [false, true] {
            let mut left: Vec<f32> = plucks(4.0);
            let mut right: Vec<f32> =
                left.iter().map(|x| if stereo { 0.5 * x } else { *x }).collect();
            let before = power_db(&left);
            let seconds = left.len() as f64 / f64::from(rate);
            let start = std::time::Instant::now();
            for (left, right) in left.chunks_mut(64).zip(right.chunks_mut(64)) {
                chain.process(&all, left, right, None);
            }
            let percent = 100.0 * start.elapsed().as_secs_f64() / seconds;
            println!(
                "{path} at {rate} Hz, stereo {stereo}: {percent:.1}%, loaded in {load:.0} ms, {:+.1} dB",
                power_db(&left) - before
            );
        }
    }
}

type ReadKnobs = dyn Fn() -> (bool, EffectSettings) + Send + Sync;

/// A copy whose knobs stay as they are.
struct Fixed(Stage, Box<ReadKnobs>);

impl copies::Knobs for Fixed {
    fn stage(&self) -> Stage {
        self.0
    }

    fn read(&self, _tempo: f32) -> (bool, EffectSettings) {
        (self.1)()
    }

    fn cycle(&self, _tempo: f32) -> Option<f64> {
        None
    }
}

fn copy(
    stage: Stage,
    after: Option<Stage>,
    settings: impl Fn() -> EffectSettings + Send + Sync + 'static,
) -> copies::Placed {
    let read = Box::new(move || (true, settings()));
    copies::Placed { knobs: std::sync::Arc::new(Fixed(stage, read)), after, within: None }
}

fn poly_copy(after: Option<Stage>) -> copies::Placed {
    copy(Stage::Pitch, after, || EffectSettings::Pitch(shifter(Shifting::Poly, &[(0.0, 1.0)], 0.0)))
}

fn low_pass_copy(after: Option<Stage>, high_cut: f32) -> copies::Placed {
    let high_cut = Cut { on: true, hz: high_cut, stages: 1 };
    copy(Stage::Eq, after, move || EffectSettings::Eq(EqSettings { high_cut, ..all_off_eq() }))
}

fn chain_with(copies: Vec<copies::Placed>) -> Chain {
    let chain = Chain::new(RATE);
    chain.publisher(RATE).publish(&[copies, Vec::new(), Vec::new()], Default::default());
    chain
}

#[test]
fn copies_play_in_their_place_beside_the_first() {
    let mut settings = all_off();
    settings.layers[0].drive.0 = true;
    let input: Vec<f32> = sine(440.0, 1.0).iter().map(|x| 0.5 * x).collect();
    let third = |copies: Vec<copies::Placed>| {
        let (mut left, mut right) = (input.clone(), input.clone());
        chain_with(copies).process(&settings, &mut left, &mut right, None);
        tone_db(&left, 1_320.0) - tone_db(&left, 440.0)
    };
    let none = third(Vec::new());
    let before = third(vec![low_pass_copy(None, 500.0)]);
    let once = third(vec![low_pass_copy(Some(Stage::Drive), 500.0)]);
    let twice = third(vec![
        low_pass_copy(Some(Stage::Drive), 500.0),
        low_pass_copy(Some(Stage::Drive), 500.0),
    ]);
    assert!(once < before - 10.0, "{once} dB behind the drive, {before} dB in front");
    assert_near(twice - once, once - none, 0.5, "the second copy cuts as much as the first");
}

/// Every Poly shifter adds its frame, and the lines grow for it while the sound goes on.
#[test]
fn latencies_of_copies_add_up_and_layers_still_line_up() {
    let input = noise(21, 3 * RATE as usize);
    let mut settings = all_off();
    settings.layers[1] = plain_layer();
    let mut chain = Chain::new(RATE);
    let mut publisher = chain.publisher(RATE);
    let (mut left, mut right) = (input.clone(), input.clone());
    let second = RATE as usize;
    chain.process(&settings, &mut left[..second], &mut right[..second], None);
    let polys = || [poly_copy(None), poly_copy(Some(Stage::Eq)), poly_copy(Some(Stage::Width))];
    publisher.publish(&[polys().into(), Vec::new(), Vec::new()], Default::default());
    for (left, right) in left[second..].chunks_mut(480).zip(right[second..].chunks_mut(480)) {
        chain.process(&settings, left, right, None);
    }
    let frame = shifter_frame();
    assert_eq!(chain.latency(), latency_off() + 3 * frame);
    let start = 2 * second;
    for (output, input) in left[start..].iter().zip(&input[start - chain.latency()..]) {
        assert_near(*output, 2.0 * input, 0.01, "both layers at once");
    }

    settings.bypass = true;
    let (mut left, mut right) = (input.clone(), input.clone());
    chain.process(&settings, &mut left, &mut right, None);
    for (output, input) in left[second..].iter().zip(&input[second - chain.latency()..]) {
        assert_near(*output, *input, 1e-6, "bypassed");
    }
}

/// What a Poly shifter adds to the latency.
fn shifter_frame() -> usize {
    let mut settings = all_off();
    settings.layers[0].pitch = (true, shifter(Shifting::Poly, &[(0.0, 1.0)], 0.0));
    let mut chain = Chain::new(RATE);
    chain.process(&settings, &mut [0.0; 64], &mut [0.0; 64], None);
    chain.latency() - latency_off()
}

#[test]
fn listeners_hear_in_time_behind_copies() {
    let mut settings = all_off();
    settings.layers[0].synth_voice.0 = true;
    settings.layers[0].synth_voice.1.mix = 1.0;
    let mut chain = chain_with(vec![poly_copy(None), poly_copy(None)]);
    let mut left = vec![0.0; RATE as usize / 2];
    left.extend(sine(220.0, 0.5).iter().map(|x| 0.3 * x));
    let mut right = left.clone();
    chain.process(&settings, &mut left, &mut right, None);
    let start = left.iter().position(|x| x.abs() > 0.02).expect("the voice plays");
    let late = (start as f32 - (RATE / 2.0 + chain.latency() as f32)) / RATE;
    assert!((-0.045..0.06).contains(&late), "the voice starts {late} s after the note");
}

#[test]
fn changing_copies_while_playing_neither_clicks_nor_allocates() {
    let boost = |after| {
        copy(Stage::Eq, after, || EffectSettings::Eq(EqSettings { low_db: 6.0, ..all_off_eq() }))
    };
    let (first, second) = (boost(None), boost(Some(Stage::Drive)));
    let moved = copies::Placed { after: Some(Stage::Width), ..first.clone() };
    let steps = [
        vec![first.clone()],
        vec![first.clone(), second.clone()],
        vec![second.clone(), moved.clone()],
        vec![moved.clone(), poly_copy(None)],
        Vec::new(),
        vec![first, second],
    ];
    let step = RATE as usize / 4;
    let input: Vec<f32> = sine(220.0, 2.0).iter().map(|x| 0.2 * x).collect();
    let bend = |part: &[f32]| {
        part.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0f32, f32::max)
    };
    // As loud as it gets with both boosts.
    let steady = 4.0 * bend(&input);
    let settings = all_off();
    let mut chain = Chain::new(RATE);
    let mut publisher = chain.publisher(RATE);
    let (mut left, mut right) = (input.clone(), input);
    for (round, (left, right)) in left.chunks_mut(step).zip(right.chunks_mut(step)).enumerate() {
        if let Some(copies) = round.checked_sub(1).and_then(|round| steps.get(round)) {
            // Twice in a row, so the second replaces a plan nobody has taken yet.
            publisher.publish(&[copies.clone(), Vec::new(), Vec::new()], Default::default());
            publisher.publish(&[copies.clone(), copies.clone(), Vec::new()], Default::default());
        }
        COUNTING.with(|on| on.set(true));
        for (left, right) in left.chunks_mut(100).zip(right.chunks_mut(100)) {
            chain.process(&settings, left, right, None);
        }
        COUNTING.with(|on| on.set(false));
    }
    assert_eq!(ALLOCATIONS.with(std::cell::Cell::get), 0);
    let sharpest = bend(&left[step / 2..]);
    assert!(sharpest < 1.5 * steady, "bends by {sharpest}, steady {steady}");
}

fn all_off_eq() -> EqSettings {
    EqSettings {
        low_cut: Cut { on: false, hz: 20.0, stages: 1 },
        low_db: 0.0,
        low_hz: 100.0,
        mids: [Bell { db: 0.0, hz: 1_000.0, q: 0.7 }; 2],
        high_db: 0.0,
        high_hz: 8_000.0,
        high_cut: Cut { on: false, hz: 20_000.0, stages: 1 },
        resonance: svf::BUTTERWORTH_Q,
    }
}

/// A copy that is removed and brought back before the audio thread noticed must still play once.
#[test]
fn copies_brought_back_play_once() {
    let settings = all_off();
    let cut = low_pass_copy(None, 500.0);
    let level = |plans: &[Vec<copies::Placed>]| {
        let mut chain = Chain::new(RATE);
        let mut publisher = chain.publisher(RATE);
        let (mut left, mut right) = (sine(2_000.0, 0.1), sine(2_000.0, 0.1));
        publisher.publish(&[vec![cut.clone()], Vec::new(), Vec::new()], Default::default());
        chain.process(&settings, &mut left, &mut right, None);
        for plan in plans {
            publisher.publish(&[plan.clone(), Vec::new(), Vec::new()], Default::default());
        }
        let (mut left, mut right) = (sine(2_000.0, 1.0), sine(2_000.0, 1.0));
        for (left, right) in left.chunks_mut(100).zip(right.chunks_mut(100)) {
            chain.process(&settings, left, right, None);
        }
        tone_db(&left, 2_000.0)
    };
    let steady = level(&[]);
    assert_near(level(&[Vec::new(), vec![cut.clone()]]), steady, 0.1, "brought back");
    assert!(level(&[Vec::new()]) > steady + 10.0, "removed");
}

#[test]
fn nothing_too_small_to_be_a_normal_number_comes_out() {
    let mut settings = all_off();
    settings.output_db = -24.0;
    let mut left = vec![2.0 * f32::MIN_POSITIVE; 4_096];
    let mut right = left.clone();
    Chain::new(RATE).process(&settings, &mut left, &mut right, None);
    assert!(left.iter().chain(&right).all(|sample| !sample.is_subnormal()));
}

/// A holder's subchain, with this blend if the holder has no mix.
fn within(holder: copies::Owner, blend: f32, mut copy: copies::Placed) -> copies::Placed {
    struct Still(f32);
    impl subchain::Amount for Still {
        fn get(&self) -> f32 {
            self.0
        }
    }
    copy.within = Some(copies::Within { holder, blend: std::sync::Arc::new(Still(blend)) });
    copy
}

fn echoing() -> chain::Settings {
    let mut settings = all_off();
    let delay = &mut settings.layers[0].delay;
    delay.0 = true;
    delay.1.mix = 0.5;
    settings
}

#[test]
fn a_subchain_works_on_nothing_but_the_sound_of_its_holder() {
    let settings = echoing();
    let burst: Vec<f32> = sine(3_000.0, 0.05).iter().map(|x| 0.3 * x).collect();
    let mut input = burst.clone();
    input.resize(2 * RATE as usize, 0.0);
    let play = |copies| {
        let (mut left, mut right) = (input.clone(), input.clone());
        let mut chain = chain_with(copies);
        chain.process(&settings, &mut left, &mut right, None);
        left.drain(..chain.latency());
        left
    };
    let holder = copies::Owner::First(Stage::Delay);
    let plain = play(Vec::new());
    let cut = play(vec![within(holder, 1.0, low_pass_copy(None, 200.0))]);
    let behind = play(vec![low_pass_copy(Some(Stage::Delay), 200.0)]);
    let level = |sound: &[f32]| tone_db_over(sound, 3_000.0);
    let (own, echoes) = (0..burst.len() / 2, burst.len()..RATE as usize);
    assert_near(level(&cut[own.clone()]), level(&plain[own.clone()]), 0.3, "the notes");
    assert!(level(&behind[own.clone()]) < level(&plain[own]) - 20.0, "all of it otherwise");
    assert!(level(&cut[echoes.clone()]) < level(&plain[echoes]) - 20.0, "the echoes");
}

#[test]
fn a_subchain_blends_and_waits_for_the_slowest_in_it() {
    let input = noise(5, RATE as usize);
    let mut settings = all_off();
    settings.layers[0].eq = (true, all_off_eq());
    let holder = copies::Owner::First(Stage::Eq);
    for blend in [0.0, 0.5, 1.0] {
        let mut chain = chain_with(vec![within(holder, blend, poly_copy(None))]);
        let (mut left, mut right) = (input.clone(), input.clone());
        chain.process(&settings, &mut left, &mut right, None);
        assert_eq!(chain.latency(), latency_off() + shifter_frame());
        let start = left.len() / 2;
        for (output, input) in left[start..].iter().zip(&input[start - chain.latency()..]) {
            assert_near(*output, *input, 0.01, "nothing combs");
        }
    }
    // Without its holder it neither plays nor delays anything.
    settings.layers[0].eq.0 = false;
    let mut chain = chain_with(vec![
        within(holder, 1.0, poly_copy(None)),
        within(holder, 1.0, low_pass_copy(None, 200.0)),
    ]);
    let (mut left, mut right) = (input.clone(), input.clone());
    chain.process(&settings, &mut left, &mut right, None);
    assert_eq!(chain.latency(), latency_off());
    for (output, input) in left[latency_off()..].iter().zip(&input) {
        assert_near(*output, *input, 1e-6, "passes");
    }
}

#[test]
fn a_copy_holds_a_subchain_too() {
    let mut settings = all_off();
    settings.layers[0].drive.0 = true;
    let input: Vec<f32> = sine(3_000.0, 0.5).iter().map(|x| 0.3 * x).collect();
    let level = |copies| {
        let (mut left, mut right) = (input.clone(), input.clone());
        chain_with(copies).process(&settings, &mut left, &mut right, None);
        tone_db(&left, 3_000.0)
    };
    let eq = || copy(Stage::Eq, None, || EffectSettings::Eq(all_off_eq()));
    let cut = |blend| within(copies::Owner::Copy(0), blend, low_pass_copy(None, 200.0));
    let open = level(vec![eq()]);
    assert!(level(vec![eq(), cut(1.0)]) < open - 20.0);
    // Half of the sound goes around it.
    assert!((-7.0..-1.0).contains(&(level(vec![eq(), cut(0.5)]) - open)));
}

#[test]
fn changing_subchains_while_playing_neither_clicks_nor_allocates() {
    let boost =
        copy(Stage::Eq, None, || EffectSettings::Eq(EqSettings { low_db: 6.0, ..all_off_eq() }));
    let other = copy(Stage::Eq, None, || EffectSettings::Eq(all_off_eq()));
    let first = copies::Owner::First(Stage::Modulator);
    let steps = [
        vec![within(first, 1.0, boost.clone())],
        vec![within(first, 1.0, boost.clone()), within(first, 1.0, other.clone())],
        vec![within(first, 1.0, other.clone()), within(first, 1.0, boost.clone())],
        // Out of it, right behind it.
        vec![
            within(first, 1.0, other.clone()),
            copies::Placed { after: Some(Stage::Modulator), ..boost.clone() },
        ],
        vec![other.clone(), within(copies::Owner::Copy(0), 0.5, boost.clone())],
        vec![within(first, 1.0, poly_copy(None)), within(first, 1.0, boost.clone())],
        Vec::new(),
        vec![within(first, 1.0, boost)],
    ];
    let mut settings = all_off();
    settings.layers[0].modulator.0 = true;
    settings.layers[0].modulator.1 =
        ModulatorSettings::Chorus(ChorusSettings { mix: 0.3, ..chorus(ChorusKind::Clean) });
    let step = RATE as usize / 4;
    let input: Vec<f32> = sine(220.0, 2.5).iter().map(|x| 0.2 * x).collect();
    let bend = |part: &[f32]| {
        part.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0f32, f32::max)
    };
    // As loud as it gets with the boost.
    let steady = 2.0 * bend(&input);
    let mut chain = Chain::new(RATE);
    let mut publisher = chain.publisher(RATE);
    let (mut left, mut right) = (input.clone(), input);
    for (round, (left, right)) in left.chunks_mut(step).zip(right.chunks_mut(step)).enumerate() {
        if let Some(copies) = round.checked_sub(1).and_then(|round| steps.get(round)) {
            // Twice in a row, so the second replaces a plan nobody has taken yet.
            publisher.publish(&[Vec::new(), copies.clone(), Vec::new()], Default::default());
            publisher.publish(&[copies.clone(), copies.clone(), Vec::new()], Default::default());
        }
        COUNTING.with(|on| on.set(true));
        for (left, right) in left.chunks_mut(100).zip(right.chunks_mut(100)) {
            chain.process(&settings, left, right, None);
        }
        COUNTING.with(|on| on.set(false));
    }
    assert_eq!(ALLOCATIONS.with(std::cell::Cell::get), 0);
    for (round, part) in left.chunks(step).enumerate().skip(1) {
        let sharpest = bend(part);
        assert!(sharpest < 1.5 * steady, "round {round} bends by {sharpest}, steady {steady}");
    }
}

/// A split or return behind the effect given.
fn split_copy(after: Option<Stage>, mix: f32) -> copies::Placed {
    copy(Stage::Split, after, move || EffectSettings::Split(SplitSettings { mix, spread: 0.0 }))
}

fn return_copy(after: Option<Stage>, last_only: bool) -> copies::Placed {
    let settings = move || EffectSettings::Return(ReturnSettings { last_only, level_db: 0.0 });
    copy(Stage::Return, after, settings)
}

fn play_copies(copies: Vec<copies::Placed>, input: &[f32]) -> (Vec<f32>, usize) {
    let (mut left, mut right) = (input.to_vec(), input.to_vec());
    let mut chain = chain_with(copies);
    chain.process(&all_off(), &mut left, &mut right, None);
    (left, chain.latency())
}

#[test]
fn paths_wait_for_each_other_and_add_up_to_the_sound_that_was_split() {
    let input = noise(5, RATE as usize);
    let on_path = |copy| within(copies::Owner::Copy(0), 1.0, copy);
    let frame = shifter_frame();
    // The slow one changes nothing but the time. Two that play side by side count once.
    let cases = [
        ("empty", vec![split_copy(None, 0.5)], 0),
        ("returned", vec![split_copy(None, 0.5), return_copy(None, false)], 0),
        ("slow path", vec![split_copy(None, 0.5), on_path(poly_copy(None))], frame),
        ("slow chain", vec![split_copy(None, 0.5), poly_copy(None)], frame),
        (
            "both slow",
            vec![split_copy(None, 0.3), on_path(poly_copy(None)), poly_copy(None)],
            frame,
        ),
        (
            "slow behind the return",
            vec![
                split_copy(None, 0.5),
                on_path(poly_copy(None)),
                return_copy(None, false),
                poly_copy(None),
            ],
            2 * frame,
        ),
    ];
    for (what, copies, late) in cases {
        let (output, latency) = play_copies(copies, &input);
        assert_eq!(latency, latency_off() + late, "{what}");
        let start = output.len() / 2;
        for (output, input) in output[start..].iter().zip(&input[start - latency..]) {
            assert_near(*output, *input, 0.01, what);
        }
    }
}

#[test]
fn effects_work_on_the_paths_they_are_on() {
    let input: Vec<f32> = sine(3_000.0, 0.5).iter().map(|x| 0.3 * x).collect();
    let level = |copies| tone_db(&play_copies(copies, &input).0, 3_000.0);
    let plain = level(Vec::new());
    let cut = || low_pass_copy(None, 200.0);
    let on_path = |copy| within(copies::Owner::Copy(0), 1.0, copy);
    let gone = |level: f32| level < plain - 20.0;
    // Only the chain is cut: what is left comes down the path, and the other way round.
    assert!(gone(level(vec![split_copy(None, 0.0), cut()])));
    assert_near(level(vec![split_copy(None, 1.0), cut()]), plain, 0.1, "the path");
    assert!(gone(level(vec![split_copy(None, 1.0), on_path(cut())])));
    assert_near(level(vec![split_copy(None, 0.0), on_path(cut())]), plain, 0.1, "the chain");
    // Behind the return it cuts both.
    let behind = vec![split_copy(None, 1.0), return_copy(None, false), cut()];
    assert!(gone(level(behind)));
    // Of two paths, the later comes back before the cut, and the first behind it.
    let two = |last_only| {
        vec![split_copy(None, 1.0), split_copy(None, 0.5), return_copy(None, last_only), cut()]
    };
    assert!(gone(level(two(false))));
    assert_near(level(two(true)), plain, 0.1, "the first path");
}

#[test]
fn many_paths_play_side_by_side() {
    let input = noise(9, RATE as usize / 2);
    let splits = (0..12).map(|_| split_copy(None, 0.5));
    let (output, latency) = play_copies(splits.collect(), &input);
    for (output, input) in output[latency..].iter().zip(&input) {
        assert_near(*output, *input, 1e-4, "twelve paths");
    }
}

#[test]
fn changing_paths_while_playing_neither_clicks_nor_allocates() {
    let boost =
        copy(Stage::Eq, None, || EffectSettings::Eq(EqSettings { low_db: 6.0, ..all_off_eq() }));
    let other = copy(Stage::Eq, None, || EffectSettings::Eq(all_off_eq()));
    let (split, second) = (split_copy(None, 0.5), split_copy(None, 0.4));
    let (back, last) = (return_copy(None, false), return_copy(None, true));
    let on_path = |copy: &copies::Placed| within(copies::Owner::Copy(0), 1.0, copy.clone());
    let steps = [
        vec![split.clone()],
        vec![split.clone(), on_path(&boost)],
        vec![split.clone(), on_path(&boost), other.clone(), back.clone()],
        // The return moves to the other side of an effect.
        vec![split.clone(), on_path(&boost), back.clone(), other.clone()],
        vec![split.clone(), on_path(&boost), second.clone(), last.clone(), other.clone()],
        vec![split.clone(), second.clone(), back.clone(), on_path(&boost)],
        vec![second, other],
        Vec::new(),
        vec![split, back, boost],
    ];
    let settings = all_off();
    let step = RATE as usize / 4;
    let input: Vec<f32> = sine(220.0, 2.5).iter().map(|x| 0.2 * x).collect();
    let bend = |part: &[f32]| {
        part.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0f32, f32::max)
    };
    let steady = 2.0 * bend(&input);
    let mut chain = Chain::new(RATE);
    let mut publisher = chain.publisher(RATE);
    let (mut left, mut right) = (input.clone(), input);
    for (round, (left, right)) in left.chunks_mut(step).zip(right.chunks_mut(step)).enumerate() {
        if let Some(copies) = round.checked_sub(1).and_then(|round| steps.get(round)) {
            publisher.publish(&[copies.clone(), Vec::new(), Vec::new()], Default::default());
        }
        COUNTING.with(|on| on.set(true));
        for (left, right) in left.chunks_mut(100).zip(right.chunks_mut(100)) {
            chain.process(&settings, left, right, None);
        }
        COUNTING.with(|on| on.set(false));
    }
    assert_eq!(ALLOCATIONS.with(std::cell::Cell::get), 0);
    for (round, part) in left.chunks(step).enumerate().skip(1) {
        let sharpest = bend(part);
        assert!(sharpest < 1.5 * steady, "round {round} bends by {sharpest}, steady {steady}");
    }
}

#[test]
fn autotune_moves_notes_into_the_scale_at_its_speed() {
    const C_MAJOR: u16 = 0b1010_1011_0101;
    let tune = |notes: u16, speed_ms: f32, amount: f32, input: Vec<f32>| {
        let mut settings = all_off();
        let scale = Scale { key: 0, notes };
        settings.layers[0].autotune =
            (true, AutotuneSettings { scale, speed_ms, amount, vibrato: 0.0, mix: 1.0 });
        run(&settings, input)
    };
    let cents = |output: &[f32], hz: f32| 1_200.0 * (mean_hz(output) / hz).log2();
    let last = |output: &[f32]| output[output.len() / 2..].to_vec();
    // An A 35 cents sharp, and a G sharp that C major moves up or down but not leaves.
    let sharp = 220.0 * (0.35f32 / 12.0).exp2();
    let output = last(&tune(0xfff, 0.0, 1.0, sine(sharp, 2.0)));
    assert!(cents(&output, 220.0).abs() < 4.0, "{} cents", cents(&output, 220.0));
    let half = last(&tune(0xfff, 0.0, 0.5, sine(sharp, 2.0)));
    assert!((cents(&half, 220.0) - 17.5).abs() < 4.0, "{} cents", cents(&half, 220.0));
    let output = last(&tune(C_MAJOR, 0.0, 1.0, sine(207.65 * 1.005, 2.0)));
    assert!(cents(&output, 220.0).abs() < 4.0, "{} cents", cents(&output, 220.0));

    // Slowly, it is still on its way when a fast one has long arrived.
    let early = |speed_ms: f32| {
        let output = tune(0xfff, speed_ms, 1.0, sine(sharp, 1.0));
        cents(&output[(0.1 * RATE) as usize..(0.25 * RATE) as usize], 220.0)
    };
    assert!(early(0.0).abs() < 6.0 && early(400.0) > 20.0, "{} {}", early(0.0), early(400.0));

    // A note in tune keeps its sound.
    let level = tone_db(&last(&tune(0xfff, 20.0, 1.0, sine(220.0, 2.0))), 220.0);
    assert_near(level, 0.0, 0.5, "in tune");
}

/// A voice's pitch never stands still, so a tracker that lags behind corrects where it was.
#[test]
fn autotune_at_full_speed_flattens_a_wide_vibrato() {
    let mut settings = all_off();
    let scale = Scale { key: 9, notes: 1 };
    settings.layers[0].autotune =
        (true, AutotuneSettings { scale, speed_ms: 0.0, amount: 1.0, vibrato: 0.0, mix: 1.0 });
    let mut phase = 0.0;
    let sung: Vec<f32> = (0..(3.0 * RATE) as usize)
        .map(|i| {
            let bend = 0.8 * (TAU * 5.5 * i as f32 / RATE).sin();
            phase = (phase + 220.0 * (bend / 12.0).exp2() / RATE).fract();
            (1..6).map(|n| (TAU * phase * n as f32).sin() / n as f32).sum::<f32>() * 0.2
        })
        .collect();
    let spread = |sound: &[f32]| {
        let pitch = sung_pitch(sound, RATE, LOWEST_SUNG);
        let mut cents: Vec<f32> =
            pitch.iter().flatten().map(|p| (1_200.0 * (RATE / p.0 / 220.0).log2()).abs()).collect();
        assert!(cents.len() > 300, "{} estimates", cents.len());
        cents.sort_by(f32::total_cmp);
        cents[cents.len() / 2]
    };
    let (before, after) = (spread(&sung), spread(&run(&settings, sung.clone())));
    assert!(before > 40.0 && after < 0.5 * before, "{before} cents before, {after} after");
}

#[test]
fn autotune_can_move_a_note_and_keep_its_vibrato() {
    // Sharp, slid into from below, with a vibrato that reaches halfway to the next note.
    let mut phase = 0.0;
    let sung: Vec<f32> = (0..(3.0 * RATE) as usize)
        .map(|i| {
            let at = i as f32 / RATE;
            let bend = 0.2 + 0.3 * (TAU * 5.5 * at).sin() - 0.7 * (1.0 - at / 0.12).max(0.0);
            phase = (phase + 220.0 * (bend / 12.0).exp2() / RATE).fract();
            (1..6).map(|n| (TAU * phase * n as f32).sin() / n as f32).sum::<f32>() * 0.2
        })
        .collect();
    let tune = |vibrato: f32| {
        let mut settings = all_off();
        let scale = Scale { key: 0, notes: 0xfff };
        settings.layers[0].autotune =
            (true, AutotuneSettings { scale, speed_ms: 20.0, amount: 1.0, vibrato, mix: 1.0 });
        run(&settings, sung.clone())
    };
    // The middle, and how far it moves around that.
    let measure = |sound: &[f32], from: f32| {
        let pitch = sung_pitch(&sound[(from * RATE) as usize..], RATE, LOWEST_SUNG);
        let cents = pitch.iter().flatten().map(|p| 1_200.0 * (RATE / p.0 / 220.0).log2());
        let mut cents: Vec<f32> = cents.collect();
        cents.sort_by(f32::total_cmp);
        let part = |share: f32| cents[(share * cents.len() as f32) as usize];
        (0.5 * (part(0.05) + part(0.95)), 0.5 * (part(0.95) - part(0.05)))
    };
    let (middle, width) = measure(&sung, 0.5);
    assert!((middle - 20.0).abs() < 4.0 && width > 25.0, "{middle} {width}");
    for from in [0.3, 1.0] {
        let (middle, width) = measure(&tune(1.0), from);
        assert!(middle.abs() < 8.0 && width > 22.0, "{middle} {width} from {from} s");
    }
    let (middle, width) = measure(&tune(0.0), 0.5);
    assert!(middle.abs() < 8.0 && width < 24.5, "{middle} {width} without it");
}

/// They work out the second channel only while it differs, which nobody may hear.
#[test]
fn clipping_effects_sound_the_same_in_mono_and_stereo() {
    let second = RATE as usize;
    let guitar = plucks(5.0);
    let other = noise(5, guitar.len());
    // The same on both sides, then apart, then the same for long enough to join again.
    let mut right = guitar.clone();
    right[second..2 * second].copy_from_slice(&other[second..2 * second]);
    let mut cases = [all_off(), all_off(), all_off()];
    cases[0].layers[0].amp = amp(AmpKind::HighGain, 24.0, 6.0);
    cases[1].layers[0].drive = (true, drive(DriveKind::Fuzz, 24.0));
    cases[2].layers[0].drive =
        (true, DriveSettings { lows_db: 6.0, ..drive(DriveKind::Tape, 18.0) });
    for (index, settings) in cases.iter().enumerate() {
        let [_, played] = run_stereo(settings, guitar.clone(), right.clone());
        // Beside silence both channels are always worked out.
        let [_, expected] = run_stereo(settings, vec![0.0; right.len()], right.clone());
        let most = played.iter().zip(&expected).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(most < 1e-5, "case {index} is off by {most}");
    }
}

/// How clean and how late the shifters are, on chords made up of their partials and on the takes in
/// `EIGHTFOLD_AUDIO`, which are held against the same takes slowed down.
#[test]
#[ignore = "prints numbers"]
fn pitch_report() {
    let chord = |notes: &[f32], ratio: f32| -> Vec<f32> {
        let mut sound = vec![0.0f32; 3 * RATE as usize];
        for (string, hz) in notes.iter().enumerate() {
            let start = (0.1 * RATE) as usize + 400 * string;
            for harmonic in 1..=12 {
                let h = harmonic as f32;
                let f = hz * ratio * h;
                for (i, x) in sound[start..].iter_mut().enumerate() {
                    let t = i as f32 / RATE;
                    let phase = (f64::from(f) * i as f64 / f64::from(RATE)).fract() as f32;
                    *x += 0.05 / h * (-t * (0.4 + 0.15 * h)).exp() * (TAU * phase + h * h).sin();
                }
            }
        }
        sound
    };
    let e = [82.41, 123.47, 164.81, 207.65, 246.94, 329.63];
    // C minor seventh, close together.
    let tight = [130.81f32, 155.56, 196.0, 233.08];
    let purity = |output: &[f32], notes: &[f32], ratio: f32| {
        let from = (0.6 * RATE) as usize;
        let window: Vec<f32> = output[from..from + 2 * RATE as usize]
            .iter()
            .enumerate()
            .map(|(i, x)| x * (0.5 - 0.5 * (TAU * i as f32 / (2.0 * RATE)).cos()))
            .collect();
        let total: f32 = window.iter().map(|x| x * x).sum::<f32>() / window.len() as f32;
        let mut bins = std::collections::BTreeSet::new();
        for hz in notes {
            for h in 1..=12 {
                let bin = (hz * ratio * h as f32 * 2.0).round() as i32;
                bins.extend(bin - 4..=bin + 4);
            }
        }
        let wanted: f32 = bins
            .iter()
            .map(|bin| {
                let (mut re, mut im) = (0.0f64, 0.0f64);
                for (i, x) in window.iter().enumerate() {
                    let phase = (f64::from(*bin) * i as f64 / window.len() as f64).fract();
                    let (sin, cos) = (phase * std::f64::consts::TAU).sin_cos();
                    re += f64::from(*x) * cos;
                    im += f64::from(*x) * sin;
                }
                (2.0 * (re * re + im * im) / (window.len() as f64).powi(2)) as f32
            })
            .sum();
        10.0 * (((total - wanted).max(1e-12)) / wanted).log10()
    };
    // When the sound first gets to half its loudness of the first 100 ms.
    let onset = |output: &[f32]| {
        let power: Vec<f32> = output.chunks(48).map(power_db).collect();
        let most = power[100..220].iter().fold(-200.0f32, |a, b| a.max(*b));
        power.iter().position(|x| *x > most - 6.0).unwrap_or(0) as f32 - 100.0
    };
    let takes = std::env::var("EIGHTFOLD_AUDIO").unwrap_or_default();
    let show = |name: &str, play: &dyn Fn(Vec<f32>, f32) -> Vec<f32>| {
        print!("{name:<18}");
        for semitones in [-2.0f32, -5.0, 4.0] {
            let ratio = (semitones / 12.0).exp2();
            print!(" |");
            for notes in [&e[..], &tight[..], &e[..1]] {
                let output = play(chord(notes, 1.0), ratio);
                print!(" {:>5.1}", purity(&output, notes, ratio));
            }
            let low = play(chord(&e[..1], 1.0), ratio);
            print!(
                " {:>3.0}ms {:>5.1}",
                onset(&low),
                power_db(&low) - power_db(&chord(&e[..1], ratio))
            );
        }
        println!();
        for path in takes.split(';').filter(|path| !path.is_empty()) {
            let ratio = (-2.0f32 / 12.0).exp2();
            let take = read_wav(path);
            let output = play(take.clone(), ratio);
            print!("   ");
            // The take played slower has the right pitch, and at each moment the right spectrum.
            let slowed: Vec<f32> = (0..(take.len() as f32 / ratio) as usize - 4)
                .map(|i| {
                    let at = i as f32 * ratio;
                    let (whole, t) = (at as usize, at.fract());
                    lerp(take[whole], take[whole + 1], t)
                })
                .collect();
            for size in [8_192usize, 2_048] {
                let fft = fft::Fft::new(size);
                let spectrum = |sound: &[f32], centre: isize| -> Option<Vec<f32>> {
                    let start = usize::try_from(centre - size as isize / 2).ok()?;
                    let part = sound.get(start..start + size)?;
                    let mut data: Vec<fft::Complex> = part
                        .iter()
                        .enumerate()
                        .map(|(i, x)| {
                            let w = 0.5 - 0.5 * (TAU * i as f32 / size as f32).cos();
                            fft::Complex::new(w * x, 0.0)
                        })
                        .collect();
                    fft.forward(&mut data);
                    Some(data[..size / 8].iter().map(|x| x.norm()).collect())
                };
                let mut best = (f32::MAX, 0.0);
                for late in (0..120).step_by(5) {
                    let (mut wrong, mut all) = (0.0, 0.0);
                    for at in (size..take.len()).step_by(size) {
                        let shift = (late as f32 * 0.001 * RATE) as isize;
                        let own = spectrum(&output, at as isize + shift);
                        let truth = spectrum(&slowed, (at as f32 / ratio) as isize);
                        let (Some(own), Some(truth)) = (own, truth) else { continue };
                        for (own, truth) in own.iter().zip(&truth) {
                            wrong += (own - truth).powi(2);
                            all += truth.powi(2);
                        }
                    }
                    let score = 10.0 * (wrong / all).log10();
                    if score < best.0 {
                        best = (score, late as f32);
                    }
                }
                print!(" {:>5.1} dB at {:>3} ms", best.0, best.1);
            }
            let frames: Vec<Frame> = output.iter().map(|x| [*x; 2]).collect();
            let stem = std::path::Path::new(path).file_stem().unwrap().to_str().unwrap();
            println!("  | {stem}");
            if let Ok(folder) = std::env::var("EIGHTFOLD_RENDER") {
                let file = format!("{folder}/{stem} {name}.wav");
                std::fs::write(file, crate::wav::write(48_000, &frames)).unwrap();
            }
        }
    };
    println!("for each interval: open E, C minor seventh, low E, delay, level");
    for shifting in SHIFTINGS {
        show(&format!("{shifting:?}"), &|input, ratio| {
            let mut settings = all_off();
            settings.layers[0].pitch =
                (true, shifter(shifting, &[(12.0 * ratio.log2(), 1.0)], 1.0));
            run(&settings, input)
        });
    }
}
