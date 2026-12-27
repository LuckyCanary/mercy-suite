//! Compares a sound with a recording of the same playing through something else: `reference_report`
//! in `presets.rs` prints what differs and writes a page for listening without knowing which is
//! which. Only for the tests.

use crate::dsp::fft::{Complex, Fft};
use crate::dsp::loudness::{Ear, ear_weights};
use crate::dsp::{Frame, db_to_gain};

/// Third octaves, by their middles in hertz.
pub const BANDS: [f32; 24] = [
    50.0, 63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0, 500.0, 630.0, 800.0,
    1_000.0, 1_250.0, 1_600.0, 2_000.0, 2_500.0, 3_150.0, 4_000.0, 5_000.0, 6_300.0, 8_000.0,
    10_000.0,
];
/// Third octaves in the lows are narrower than its steps, so they share what lies between.
const SIZE: usize = 8_192;
/// The parts of a sound that are compared with each other.
const PART_SECONDS: f32 = 0.1;
/// Parts quieter than this below the loudest are pauses.
const PAUSE_DB: f32 = 40.0;
/// How many steps the search for a delay takes together, longer than a wave of the lowest string.
const STRETCH: usize = 15;
/// The peaks of the page's sounds.
const CEILING: f32 = 0.98;

fn db(power: f32) -> f32 {
    10.0 * power.max(1e-20).log10()
}

fn mean(values: impl IntoIterator<Item = f32>) -> f32 {
    let (sum, count) = values.into_iter().fold((0.0, 0.0), |(sum, n), x| (sum + x, n + 1.0));
    if count > 0.0 { sum / count } else { 0.0 }
}

fn power(frames: &[Frame]) -> f32 {
    mean(frames.iter().flatten().map(|x| x * x))
}

fn part(rate: f32) -> usize {
    (PART_SECONDS * rate) as usize
}

/// The powers of the parts, weighed as the ear does.
fn heard(frames: &[Frame], rate: f32) -> Vec<f32> {
    let (mut ear, weights) = (Ear::default(), ear_weights(rate));
    frames.chunks_exact(part(rate)).map(|part| ear.hear_frames(&weights, part)).collect()
}

/// About the integrated loudness of ITU-R BS.1770, which leaves pauses out, in dB.
pub fn loudness(frames: &[Frame], rate: f32) -> f32 {
    let parts = heard(frames, rate);
    // Both sides count.
    let blocks: Vec<f32> = parts.windows(4).map(|x| 2.0 * mean(x.iter().copied())).collect();
    let above = |limit: f32| mean(blocks.iter().copied().filter(|x| db(*x) - 0.691 > limit));
    let limit = db(above(-70.0)) - 0.691 - 10.0;
    db(above(limit)) - 0.691
}

pub fn scale(frames: &mut [Frame], by_db: f32) {
    let gain = db_to_gain(by_db);
    frames.iter_mut().flatten().for_each(|sample| *sample *= gain);
}

/// How many samples later the second sound plays what the first does, up to a second either way. It
/// goes by the attacks, as an amp leaves little of the wave.
pub fn delay_between(first: &[Frame], second: &[Frame], rate: f32) -> isize {
    // In steps of a millisecond, then of a sixteenth.
    let coarse = best_shift(first, second, (rate / 1_000.0) as usize, 0, 1_000);
    let fine = (rate / 16_000.0) as usize;
    best_shift(first, second, fine, coarse, (rate / 500.0) as isize / fine as isize)
}

fn best_shift(a: &[Frame], b: &[Frame], step: usize, around: isize, reach: isize) -> isize {
    // Attacks are how much louder it gets from one stretch to the next. What is far below the
    // loudest counts as silence, or hiss and hum would be full of them.
    let rises = |frames: &[Frame]| {
        let powers: Vec<f32> = frames.chunks_exact(step).map(power).collect();
        let smooth: Vec<f32> = powers.windows(STRETCH).map(|x| mean(x.iter().copied())).collect();
        let floor = smooth.iter().copied().fold(1e-12, f32::max) * 1e-3;
        let levels: Vec<f32> = smooth.iter().map(|x| (x + floor).ln()).collect();
        let rises = levels.iter().zip(levels.iter().skip(STRETCH)).map(|(a, b)| (b - a).max(0.0));
        let rises: Vec<f32> = rises.collect();
        let usual = mean(rises.iter().copied());
        rises.into_iter().map(|x| x - usual).collect::<Vec<_>>()
    };
    let (a, b) = (rises(a), rises(b));
    let around = around / step as isize;
    let alike = |shift: isize| {
        let (from, to) = (0.max(-shift), (a.len() as isize).min(b.len() as isize - shift));
        (from..to).map(|i| a[i as usize] * b[(i + shift) as usize]).sum::<f32>()
    };
    let shifts = around - reach..=around + reach;
    let best = shifts.max_by(|x, y| alike(*x).total_cmp(&alike(*y)));
    best.unwrap_or(around) * step as isize
}

/// What a sound is like, in parts of a tenth of a second.
pub struct Look {
    /// The level of each third octave, in dB.
    bands: Vec<[f32; BANDS.len()]>,
    levels: Vec<f32>,
    /// Peaks over the average, in dB.
    pub crest: f32,
    /// What differs between the sides against what is the same, in dB.
    pub width: f32,
}

impl Look {
    pub fn new(frames: &[Frame], rate: f32) -> Self {
        let fft = Fft::new(SIZE);
        let window = |i: usize| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / SIZE as f32).cos();
        let window: Vec<f32> = (0..SIZE).map(window).collect();
        let at = |hz: f32| hz * SIZE as f32 / rate;
        let edge = 2f32.powf(1.0 / 6.0);
        let count = frames.len() / part(rate);
        let bands = (0..count).map(|index| {
            // The two sides at once, as the real and the imaginary part, whose powers add up.
            let start = index * part(rate);
            let sound = |i: usize| {
                let [re, im] = frames.get(start + i).copied().unwrap_or_default();
                Complex { re: window[i] * re, im: window[i] * im }
            };
            let mut data: Vec<Complex> = (0..SIZE).map(sound).collect();
            fft.forward(&mut data);
            let power = |bin: usize| {
                let norm = |x: Complex| x.re * x.re + x.im * x.im;
                norm(data[bin]) + norm(data[SIZE - bin])
            };
            BANDS.map(|middle| {
                let (low, high) = (at(middle / edge), at(middle * edge));
                let bins = low.floor() as usize..=(high.ceil() as usize).min(SIZE / 2 - 1);
                let share = |bin: usize| {
                    let bin = bin as f32;
                    ((bin + 0.5).min(high) - (bin - 0.5).max(low)).clamp(0.0, 1.0)
                };
                let sum: f32 = bins.map(|bin| share(bin) * power(bin)).sum();
                db(sum / (SIZE * SIZE) as f32)
            })
        });
        let peak = frames.iter().flatten().fold(0.0f32, |most, x| most.max(x.abs()));
        let of = |mix: fn(&Frame) -> f32| mean(frames.iter().map(mix).map(|x| x * x));
        let (same, apart) = (of(|[l, r]| 0.5 * (l + r)), of(|[l, r]| 0.5 * (l - r)));
        Self {
            bands: bands.collect(),
            levels: heard(frames, rate).into_iter().map(db).collect(),
            crest: db(peak * peak) - db(power(frames)),
            width: (db(apart) - db(same)).max(-60.0),
        }
    }
}

/// How the first sound differs from the second, of the same length and loudness.
pub struct Difference {
    /// How much louder each third octave is on average, in dB.
    pub tone: [f32; BANDS.len()],
    /// How far it strays from that average over time, in dB. It says whether the tone moves with
    /// the playing in the same way.
    pub movement: [f32; BANDS.len()],
    /// The range between loud and soft playing, in dB.
    pub ranges: [f32; 2],
    /// The level in the pauses of the playing, in dB.
    pub noise: [f32; 2],
}

/// `playing` is what both were made from.
pub fn compare(sounds: [&Look; 2], playing: &[Frame], rate: f32) -> Difference {
    let input: Vec<f32> = heard(playing, rate).into_iter().map(db).collect();
    let loudest = input.iter().copied().fold(f32::MIN, f32::max);
    let count = sounds.iter().map(|x| x.bands.len()).min().unwrap_or(0).min(input.len());
    let played: Vec<usize> = (0..count).filter(|i| input[*i] > loudest - PAUSE_DB).collect();
    let apart = |i: usize, band: usize| sounds[0].bands[i][band] - sounds[1].bands[i][band];
    let tone = std::array::from_fn(|band| mean(played.iter().map(|i| apart(*i, band))));
    let movement = std::array::from_fn(|band| {
        mean(played.iter().map(|i| (apart(*i, band) - tone[band]).powi(2))).sqrt()
    });
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by(|a, b| input[*a].total_cmp(&input[*b]));
    let quietest = &order[..count.div_ceil(20)];
    let ranges = sounds.map(|look| {
        let mut levels: Vec<f32> = played.iter().map(|i| look.levels[*i]).collect();
        levels.sort_by(f32::total_cmp);
        let place = |share: usize| levels.get(levels.len() * share / 10).copied().unwrap_or(0.0);
        place(9) - place(1)
    });
    let level = |look: &Look| db(mean(quietest.iter().map(|i| 10f32.powf(look.levels[*i] / 10.0))));
    Difference { tone, movement, ranges, noise: sounds.map(level) }
}

fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for part in bytes.chunks(3) {
        let all =
            part.iter().fold(0u32, |all, x| all << 8 | u32::from(*x)) << (8 * (3 - part.len()));
        for sign in 0..4 {
            let is_there = sign <= part.len();
            let index = (all >> (18 - 6 * sign) & 63) as usize;
            text.push(if is_there { SIGNS[index] as char } else { '=' });
        }
    }
    text
}

/// A page that plays both and lets someone find out whether they hear a difference. Everything is
/// in it, so it can be passed on. The sounds should be equally loud.
pub fn page(names: [&str; 2], sounds: [&[Frame]; 2], rate: f32) -> String {
    let peak = sounds.iter().copied().flatten().flatten().fold(0.0f32, |most, x| most.max(x.abs()));
    // Both by the same, or they wouldn't be equally loud any more.
    let gain = (CEILING / peak.max(1e-9)).min(1.0);
    let whole = |x: &f32| ((gain * x * 32_767.0) as i16).to_le_bytes();
    let data =
        sounds.map(|sound| base64(&sound.iter().flatten().flat_map(whole).collect::<Vec<u8>>()));
    let escape = |text: &str| text.replace(['<', '>', '&', '"', '\\', '\n'], " ");
    include_str!("page.html")
        .replace("%RATE%", &rate.to_string())
        .replace("%FIRST%", &escape(names[0]))
        .replace("%SECOND%", &escape(names[1]))
        .replace("%A%", &data[0])
        .replace("%B%", &data[1])
}

mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    /// Plucks of noise with some seconds in between, at three levels, and a pause at the end.
    fn playing() -> Vec<Frame> {
        let (mut seed, mut last) = (1u32, 0.0);
        let sample = |i: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            last += 0.3 * (seed as f32 / u32::MAX as f32 - 0.5 - last);
            let (pluck, at) = (i / 19_000, i % 19_000);
            let level = if pluck < 9 { [0.8, 0.3, 0.1][pluck % 3] } else { 0.0 };
            [level * last * (-(at as f32) / 6_000.0).exp(); 2]
        };
        (0..240_000).map(sample).collect()
    }

    #[test]
    fn a_later_and_distorted_sound_is_found_in_the_other() {
        let mut first = playing();
        let mut seed = 7u32;
        for sample in first.iter_mut().flatten() {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *sample += 2e-4 * (seed as f32 / u32::MAX as f32 - 0.5);
        }
        for late in [-3_700isize, 0, 1_234, 30_000] {
            let sample = |i: usize| {
                let from = i as isize - late;
                let x = usize::try_from(from).ok().and_then(|i| first.get(i)).copied();
                x.unwrap_or_default().map(|x| (20.0 * x).tanh())
            };
            let second: Vec<Frame> = (0..first.len()).map(sample).collect();
            let found = delay_between(&first, &second, RATE);
            assert!((found - late).abs() <= 24, "{found} instead of {late}");
        }
    }

    #[test]
    fn loudness_is_that_of_the_standard() {
        // By definition, a sine of 997 Hz at full scale on one side has -3.01.
        let sine = |i: usize| (std::f32::consts::TAU * (997.0 * i as f32 / RATE).fract()).sin();
        let mut frames: Vec<Frame> = (0..96_000).map(|i| [sine(i), 0.0]).collect();
        assert!((loudness(&frames, RATE) + 3.01).abs() < 0.3, "{}", loudness(&frames, RATE));
        let before = loudness(&frames, RATE);
        frames.extend(vec![[0.0; 2]; 96_000]);
        // Only the blocks that reach into the pause count, as in the standard.
        assert!((loudness(&frames, RATE) - before).abs() < 0.5, "a pause counts");
        scale(&mut frames, -20.0);
        assert!((loudness(&frames, RATE) - before + 20.0).abs() < 0.5);
    }

    #[test]
    fn each_difference_is_told_by_its_own_number() {
        let input = playing();
        let plain = Look::new(&input, RATE);
        let change = |change: &dyn Fn(usize, Frame) -> Frame| {
            let frames: Vec<Frame> =
                input.iter().enumerate().map(|(i, frame)| change(i, *frame)).collect();
            let look = Look::new(&frames, RATE);
            (compare([&look, &plain], &input, RATE), look)
        };
        let most = |values: &[f32]| values.iter().fold(0.0f32, |most, x| most.max(x.abs()));

        let (same, look) = change(&|_, frame| frame);
        assert!(most(&same.tone) < 0.01 && most(&same.movement) < 0.01);
        assert!((look.width + 60.0).abs() < 0.01 && (look.crest - plain.crest).abs() < 0.01);

        let (louder, _) = change(&|_, frame| frame.map(|x| 2.0 * x));
        assert!(louder.tone.iter().all(|x| (x - 6.02).abs() < 0.05), "{:?}", louder.tone);
        assert!(most(&louder.movement) < 0.05);

        // Squeezing makes a smaller range, and moves the level over time.
        let (squeezed, look) = change(&|_, frame| frame.map(|x| (20.0 * x).tanh() / 20.0));
        assert!(squeezed.ranges[0] < squeezed.ranges[1] - 3.0, "{:?}", squeezed.ranges);
        assert!(look.crest < plain.crest - 3.0 && most(&squeezed.movement) > 1.0);

        let hiss = |i: usize| if i.is_multiple_of(2) { 0.001 } else { -0.001 };
        let (noisy, _) = change(&|i, frame| frame.map(|x| x + hiss(i)));
        assert!(noisy.noise[0] > noisy.noise[1] + 20.0, "{:?}", noisy.noise);

        let (_, look) = change(&|_, [left, _]| [left, 0.0]);
        assert!(look.width.abs() < 0.01, "{}", look.width);
    }

    #[test]
    fn the_page_has_both_sounds() {
        assert_eq!(
            ["", "a", "ab", "abc"].map(|x| base64(x.as_bytes())),
            ["", "YQ==", "YWI=", "YWJj"]
        );
        let page = page(["Lead <b>", "Other"], [&[[0.5; 2]], &[[2.0; 2]]], RATE);
        let places = ["%RATE%", "%FIRST%", "%SECOND%", "%A%", "%B%"];
        assert!(places.iter().all(|place| !page.contains(place)));
        assert!(page.contains("Lead  b ") && page.contains("48000"));
        // The louder one fits, the other keeps its distance.
        let whole = |x: f32| base64(&[(x * 32_767.0) as i16; 2].map(i16::to_le_bytes).concat());
        assert!(page.contains(&whole(0.98)) && page.contains(&whole(0.245)));
    }
}
