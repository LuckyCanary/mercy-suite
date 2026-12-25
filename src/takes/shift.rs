//! Shifts stretches of a recording. Knowing what comes next, it plays every moment in its place,
//! where the shifters that play live are always a little late.

use std::f32::consts::FRAC_PI_2;

use super::{Patch, STEP};
use crate::dsp::Frame;

/// Half a grain, and the distance between two. Longer ones sound smoother on held notes, shorter
/// ones follow vibrato better.
const HOP_SECONDS: f32 = 0.015;
/// How far a grain is moved from where the pitch says it lines up, in shares of a period.
const SLACK: f32 = 0.12;

/// What one step of the take plays, and how far it has to go.
#[derive(Clone, Copy, Debug)]
pub struct Move {
    pub pitch: f32,
    pub semitones: f32,
}

/// Reads faster or slower, around the place in the recording that it plays at its centre.
#[derive(Clone, Copy)]
struct Grain {
    centre: usize,
    place: f64,
    ratio: f64,
    is_plain: bool,
}

struct Source<'a>(&'a [Frame]);

impl Source<'_> {
    fn frame(&self, at: isize) -> Frame {
        usize::try_from(at).ok().and_then(|at| self.0.get(at)).copied().unwrap_or_default()
    }

    /// Between samples, along a curve through the nearest four.
    fn read(&self, at: f64) -> Frame {
        let whole = at.floor();
        let t = (at - whole) as f32;
        let [a, b, c, d] = [-1, 0, 1, 2].map(|next| self.frame(whole as isize + next));
        std::array::from_fn(|side| {
            let (a, b, c, d) = (a[side], b[side], c[side], d[side]);
            let slope = 0.5 * (c - a);
            let bend = a - 2.5 * b + 2.0 * c - 0.5 * d;
            let rest = 0.5 * (d - a) + 1.5 * (b - c);
            ((rest * t + bend) * t + slope) * t + b
        })
    }

    /// How differently the wave goes on around two places.
    fn difference(&self, one: f64, other: f64, span: f64) -> f32 {
        const POINTS: usize = 64;
        let step = (span / POINTS as f64).max(1.0);
        let count = (span / step) as usize;
        (0..count)
            .map(|index| {
                let away = index as f64 * step - span / 2.0;
                let (one, other) = (self.read(one + away), self.read(other + away));
                one.iter().zip(other).map(|(one, other)| (one - other).powi(2)).sum::<f32>()
            })
            .sum()
    }

    /// The place closest to `wanted` where the wave is at the same point as at `playing`.
    fn in_step(&self, wanted: f64, playing: f64, period: f64) -> f64 {
        let aligned = playing + ((wanted - playing) / period).round() * period;
        let slack = (f64::from(SLACK) * period).ceil();
        // The pitch isn't exact, and its error adds up over the periods between.
        let (mut best, mut least) = (aligned, f32::MAX);
        let mut offset = -slack;
        while offset <= slack {
            let difference = self.difference(aligned + offset, playing, period);
            if difference < least {
                (best, least) = (aligned + offset, difference);
            }
            offset += 1.0;
        }
        // Whole samples are too coarse: their errors would add up from grain to grain.
        let [before, after] = [-1.0, 1.0].map(|next| self.difference(best + next, playing, period));
        let bend = before - 2.0 * least + after;
        let nudge = if bend > 0.0 { 0.5 * (before - after) / bend } else { 0.0 };
        best + f64::from(nudge.clamp(-0.5, 0.5))
    }
}

/// What the steps with a move sound like after it.
pub fn patches(sound: &[Frame], rate: f32, moves: &[Option<Move>]) -> Vec<Patch> {
    let hop = (HOP_SECONDS * rate) as usize;
    let source = Source(sound);
    let step_at = |sample: usize| (sample as f32 / rate / STEP) as usize;
    let mut patches: Vec<Patch> = Vec::new();
    let mut last = Grain { centre: 0, place: 0.0, ratio: 1.0, is_plain: true };
    for centre in (0..sound.len() + hop).step_by(hop).skip(1) {
        let grain = match moves.get(step_at(centre)).copied().flatten() {
            None => Grain { centre, place: centre as f64, ratio: 1.0, is_plain: true },
            Some(Move { pitch, semitones }) => {
                let ratio = f64::from((semitones / 12.0).exp2());
                let hz = 440.0 * f64::from((pitch - 69.0) / 12.0).exp2();
                // It starts to be heard at the centre of the last one, and has to line up there.
                let lead = ratio * hop as f64;
                let period = f64::from(rate) / hz;
                let start = source.in_step(centre as f64 - lead, last.place, period);
                Grain { centre, place: start + lead, ratio, is_plain: false }
            }
        };
        if !(last.is_plain && grain.is_plain) {
            let from = last.centre;
            if patches.last().is_none_or(|patch| patch.from + patch.frames.len() != from) {
                patches.push(Patch { from, frames: Vec::new() });
            }
            let patch = patches.last_mut().expect("one was just added");
            patch.frames.extend((from..centre.min(sound.len())).map(|at| {
                let turn = (at - from) as f32 / hop as f32 * FRAC_PI_2;
                let (new, old) = (turn.sin().powi(2), turn.cos().powi(2));
                let read = |grain: Grain| {
                    source.read(grain.place + grain.ratio * (at as f64 - grain.centre as f64))
                };
                let (then, now) = (read(last), read(grain));
                std::array::from_fn(|side| old * then[side] + new * now[side])
            }));
        }
        last = grain;
    }
    patches
}
