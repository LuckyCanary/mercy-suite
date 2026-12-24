//! The response of an acoustic guitar's body to its strings, as microphones in front of it hear.
//! It is worked out rather than recorded: a few resonances of the whole box, then hundreds of
//! small ones of its plates, which die away within milliseconds the higher they are.

use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};
use std::sync::{Arc, Mutex, PoisonError};

use super::fft::Complex;
use super::{Frame, db_to_gain, lerp};

const SECONDS: f32 = 0.2;
/// The plates' resonances are about this far apart, up to the highest.
const SPACING_HZ: f32 = 34.0;
const HIGHEST_HZ: f32 = 13_000.0;
/// How long the plates ring, as a Q, at frequencies in between as far as they are apart.
const PLATE_QS: [[f32; 2]; 4] = [[400.0, 26.0], [1_200.0, 42.0], [5_000.0, 50.0], [13_000.0, 45.0]];
/// Where the two sides start and stop getting different.
const SAME_HZ: f32 = 200.0;
const DIFFERENT_HZ: f32 = 2_500.0;
/// How different they get, from 0 to 1.
const WIDTH: f32 = 0.6;
/// A resonance is over once it has fallen by this many times e, about 80 dB.
const SILENT: f32 = 9.2;

pub struct Wood {
    /// The resonances of the whole box: the frequency, the Q and the level.
    pub box_modes: &'static [[f32; 3]],
    /// Where the plates take over.
    pub plates_from_hz: f32,
    /// How well the plates carry each frequency, in dB, with straight lines in between.
    pub plates_db: &'static [[f32; 2]],
    pub seed: u32,
}

/// The value at a frequency of a curve given by points, straight over octaves.
fn along(points: &[[f32; 2]], hz: f32) -> f32 {
    let above = points.iter().position(|[at, _]| *at > hz);
    match above {
        Some(0) => points[0][1],
        Some(next) => {
            let ([from, start], [to, end]) = (points[next - 1], points[next]);
            lerp(start, end, (hz / from).log2() / (to / from).log2())
        }
        None => points.last().map_or(0.0, |[_, last]| *last),
    }
}

struct Dice(u32);

impl Dice {
    /// From -1 to 1.
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// About normally distributed.
    fn throw(&mut self) -> f32 {
        self.roll() + self.roll() + self.roll()
    }
}

/// Responses by the seed of the wood and the bits of the sample rate.
type Known = BTreeMap<(u32, u32), Arc<Vec<Frame>>>;

/// The same woods are needed by every layer and copy, so each is only worked out once.
pub fn response(wood: &Wood, sample_rate: f32) -> Arc<Vec<Frame>> {
    static KNOWN: Mutex<Known> = Mutex::new(BTreeMap::new());
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let key = (wood.seed, sample_rate.to_bits());
    known.entry(key).or_insert_with(|| Arc::new(work_out(wood, sample_rate))).clone()
}

fn work_out(wood: &Wood, sample_rate: f32) -> Vec<Frame> {
    let mut sound = vec![[0.0; 2]; (SECONDS * sample_rate) as usize];
    let mut ring = |hz: f32, q: f32, levels: Frame| {
        let decay = PI * hz / q;
        // A resonance this strong lets its own frequency through at its level.
        let strength = 2.0 * decay / sample_rate;
        let turn = Complex::from_angle(TAU * hz / sample_rate).scale((-decay / sample_rate).exp());
        let mut now = Complex::new(strength, 0.0);
        let length = (SILENT / decay * sample_rate) as usize;
        for frame in sound.iter_mut().take(length) {
            for (sample, level) in frame.iter_mut().zip(levels) {
                *sample += level * now.re;
            }
            now = now * turn;
        }
    };
    for [hz, q, level] in wood.box_modes {
        ring(*hz, *q, [*level; 2]);
    }
    let mut dice = Dice(wood.seed);
    let mut hz = wood.plates_from_hz;
    while hz < HIGHEST_HZ {
        let q = along(&PLATE_QS, hz);
        // Where they overlap, more of them add up.
        let overlap = (0.5 * PI * hz / (q * SPACING_HZ)).max(1.0).sqrt();
        let level = db_to_gain(along(wood.plates_db, hz)) / overlap;
        let apart = (hz / SAME_HZ).log2() / (DIFFERENT_HZ / SAME_HZ).log2();
        let (own, shared) = (WIDTH * apart.clamp(0.0, 1.0) * PI / 4.0).sin_cos();
        let middle = shared * dice.throw();
        let levels = [0; 2].map(|_| level * (middle + own * dice.throw()));
        ring(hz, q * (1.0 + 0.3 * dice.roll()), levels);
        hz += SPACING_HZ * (1.0 + 0.7 * dice.roll());
    }
    // What is left of the lowest at the end would stop with a click.
    let fade = sound.len() / 4;
    for (left, frame) in sound.iter_mut().rev().take(fade).enumerate() {
        *frame = frame.map(|sample| sample * left as f32 / fade as f32);
    }
    sound
}
