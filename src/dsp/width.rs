use std::f32::consts::TAU;

use super::delay_line::DelayLine;
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::{Frame, lerp};

pub const LONGEST_DOUBLE_MS: f32 = 40.0;
/// The second player on the right comes in this much later than the one on the left, so that
/// neither side leads.
const RIGHT_LATER: f32 = 1.4;
/// How far the players drift, in seconds, and how often: as much as leaves each up to about
/// 5 cents out of tune, and never twice the same way.
const DRIFT_SECONDS: f32 = 0.001_3;
const DRIFT_HZ: [[f32; 2]; 2] = [[0.17, 0.29], [0.23, 0.13]];
/// The guitar itself in the middle and the second player beside it. Their powers add up to 1.
const MIDDLE: f32 = 0.6;
const PLAYER: f32 = 0.8;

/// All-pass filters at these frequencies turn the sound so that parts of it add up on one side
/// and cancel on the other.
const SPREADERS_HZ: [f32; 6] = [180.0, 420.0, 900.0, 1_900.0, 3_900.0, 7_800.0];
const SPREADERS_Q: f32 = 0.8;
const SPREAD: f32 = 0.8;

#[derive(Clone, Copy, PartialEq)]
pub enum WidthKind {
    /// Only what already differs between the sides.
    Stereo,
    /// Two more performances made from the first, one on each side.
    Double,
    /// Different frequencies to each side, without any delay. In mono nothing of it is left.
    Spread,
}

#[derive(Clone)]
pub struct WidthSettings {
    pub kind: WidthKind,
    /// 0 is mono, 1 leaves the sound as it is, 2 doubles the difference between the sides.
    pub width: f32,
    /// Below this the sides are made the same, which keeps bass centred and safe in mono.
    pub mono_below_hz: f32,
    /// How much later the performances of Double come in.
    pub double_ms: f32,
}

/// Turns the difference between the channels up or down, or makes one.
pub struct Width {
    sample_rate: f32,
    width: Smooth,
    /// In octaves.
    mono_below: Smooth,
    glide: Glide,
    filter: Svf,
    /// How much of each way to make a difference is heard.
    double: Smooth,
    spread: Smooth,
    double_ms: Smooth,
    lines: [DelayLine; 2],
    drift: [[f32; 2]; 2],
    lows: [Svf; 2],
    spreaders: [Coefficients; SPREADERS_HZ.len()],
    spread_filters: [Svf; SPREADERS_HZ.len()],
}

impl Width {
    pub fn new(sample_rate: f32) -> Self {
        let smooth = || Smooth::new(sample_rate, 20.0);
        let longest = LONGEST_DOUBLE_MS / 1_000.0 * RIGHT_LATER + 2.0 * DRIFT_SECONDS;
        Self {
            sample_rate,
            width: smooth(),
            mono_below: smooth(),
            glide: Glide::default(),
            filter: Svf::default(),
            double: smooth(),
            spread: smooth(),
            // Slow, since a moving delay bends the pitch.
            double_ms: Smooth::new(sample_rate, 200.0),
            lines: std::array::from_fn(|_| DelayLine::new((longest * sample_rate) as usize + 1)),
            drift: [[0.0, 0.3], [0.6, 0.8]],
            lows: Default::default(),
            spreaders: SPREADERS_HZ.map(|hz| Coefficients::band_pass(sample_rate, hz, SPREADERS_Q)),
            spread_filters: Default::default(),
        }
    }

    /// The guitar with a second player on each side, except for its lows.
    fn double(&mut self, frame: Frame, high_pass: &Coefficients) -> Frame {
        let base = self.double_ms.next() / 1_000.0;
        std::array::from_fn(|side| {
            let mut late = base * if side == 0 { 1.0 } else { RIGHT_LATER };
            for (phase, hz) in self.drift[side].iter_mut().zip(DRIFT_HZ[side]) {
                *phase = (*phase + hz / self.sample_rate).fract();
                late += DRIFT_SECONDS * (TAU * *phase).sin();
            }
            let player = self.lines[side].read_between((late * self.sample_rate).max(1.0));
            let doubled = MIDDLE * frame[side] + PLAYER * player;
            frame[side] + self.lows[side].process(high_pass, doubled - frame[side])
        })
    }
}

impl Effect for Width {
    type Settings = WidthSettings;

    fn process(&mut self, settings: &WidthSettings, frames: &mut [Frame]) {
        self.width.set(settings.width);
        self.mono_below.set(settings.mono_below_hz.log2());
        let share = |kind| if settings.kind == kind { 1.0 } else { 0.0 };
        self.double.set(share(WidthKind::Double));
        self.spread.set(share(WidthKind::Spread));
        self.double_ms.set(settings.double_ms);
        let hz = self.mono_below.advance(frames.len()).exp2();
        self.glide.aim(Coefficients::high_pass(self.sample_rate, hz, BUTTERWORTH_Q), frames.len());

        for frame in frames {
            let high_pass = self.glide.next();
            for (line, sample) in self.lines.iter_mut().zip(*frame) {
                line.push(sample);
            }
            let double = self.double.next();
            if double > 0.0 {
                let doubled = self.double(*frame, &high_pass);
                *frame = std::array::from_fn(|side| lerp(frame[side], doubled[side], double));
            }
            let [left, right] = *frame;
            let mut mid = 0.5 * (left + right);
            let mut side = 0.5 * (left - right);
            let spread = SPREAD * self.spread.next();
            if spread > 0.0 {
                let turned = self.spreaders.iter().zip(&mut self.spread_filters);
                side += spread * turned.fold(mid, |x, (c, filter)| x - 2.0 * filter.process(c, x));
                // As loud as before with the sides together.
                let level = 1.0 / (1.0 + spread * spread).sqrt();
                (mid, side) = (level * mid, level * side);
            }
            let side = self.width.next() * self.filter.process(&high_pass, side);
            *frame = [mid + side, mid - side];
        }
    }

    fn reset(&mut self) {
        for smooth in [
            &mut self.width,
            &mut self.mono_below,
            &mut self.double,
            &mut self.spread,
            &mut self.double_ms,
        ] {
            smooth.reset();
        }
        self.glide.reset();
        self.filter = Svf::default();
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.lows = Default::default();
        self.spread_filters = Default::default();
    }
}
