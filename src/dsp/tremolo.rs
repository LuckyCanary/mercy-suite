use std::f32::consts::{FRAC_PI_2, SQRT_2, TAU};

use super::slot::{Effect, Fader};
use super::smooth::Smooth;
use super::{Frame, flush, keep, lerp};

/// Steps in one pass through a pattern.
pub const STEPS: usize = 16;
/// Between the lows and the highs that sway against each other.
const SPLIT_HZ: f32 = 800.0;
/// How much of its cycle the optical wave takes to dip. The rest is the way back.
const FALL: f32 = 0.25;
/// Rounds off the drop at the start of each of the pump's cycles, which would otherwise click.
const DROP_MS: f32 = 1.0;
const SWITCH_MS: f32 = 10.0;

/// What moves the volume.
#[derive(Clone, Copy, PartialEq)]
pub enum TremoloKind {
    /// A sine or, with more shape, nearly a square.
    Wave,
    /// The same wave, with the highs going down as the lows come up.
    Harmonic,
    /// Dips quickly and recovers slowly, as a lamp shining on a light-sensitive resistor does.
    Optical,
    /// A rhythm of steps that are on or off.
    Pattern {
        /// Which steps let the sound through, the first step in the highest bit.
        steps: u16,
        /// How much of each open step the sound stays on, from 0 to 1.
        length: f32,
        /// How long the volume takes to follow the steps.
        smooth_ms: f32,
    },
    /// Drops on every beat and swells back, like a compressor keyed by a kick drum. More shape
    /// stays down longer and then rises quickly.
    Pump {
        /// How much of each cycle the sound takes to come back up, from 0 to 1.
        release: f32,
    },
}

#[derive(Clone)]
pub struct TremoloSettings {
    pub kind: TremoloKind,
    /// Cycles per second, or steps of a pattern.
    pub rate_hz: f32,
    pub depth: f32,
    pub shape: f32,
    /// Moves the sound between the sides instead of turning it up and down.
    pub pan: bool,
}

/// Turns the volume, or the balance, up and down with a wave or a rhythm.
pub struct Tremolo {
    sample_rate: f32,
    /// Where in the cycle, or in the whole pattern, it is, from 0 to 1.
    phase: f32,
    depth: Smooth,
    shape: Smooth,
    pan: Fader,
    /// How far the highs go against the lows.
    against: Fader,
    kind: Option<TremoloKind>,
    /// From -1, all the way down, to 1, without `offset`.
    wave: f32,
    /// Where the wave of the kind before was from this one's, which fades out so that nothing
    /// clicks.
    offset: f32,
    lows: Frame,
}

impl Tremolo {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            phase: 0.0,
            depth: Smooth::new(sample_rate, 20.0),
            shape: Smooth::new(sample_rate, 20.0),
            pan: Fader::new(sample_rate),
            against: Fader::new(sample_rate),
            kind: None,
            wave: 0.0,
            offset: 0.0,
            lows: [0.0; 2],
        }
    }
}

/// A sine squeezed towards a square. Its edges stay rounded, since a true square would click.
fn squeezed(phase: f32, shape: f32) -> f32 {
    let steepness = 0.01 + 12.0 * shape;
    (steepness * (phase * TAU).sin()).tanh() / steepness.tanh()
}

impl TremoloKind {
    fn wave(self, phase: f32, shape: f32) -> f32 {
        match self {
            Self::Wave | Self::Harmonic => squeezed(phase, shape),
            Self::Optical => {
                // From the top of the sine at the start to its bottom, and slower back up.
                let half =
                    if phase < FALL { phase / FALL } else { 1.0 + (phase - FALL) / (1.0 - FALL) };
                squeezed(0.25 + 0.5 * half, shape)
            }
            Self::Pattern { steps, length, .. } => {
                let position = phase * STEPS as f32;
                let step = (position as usize).min(STEPS - 1);
                let on = steps & (1 << (STEPS - 1 - step)) != 0;
                if on && position.fract() < length { 1.0 } else { -1.0 }
            }
            Self::Pump { release } => {
                let rise = (phase / release.max(0.01)).min(1.0).powf(1.0 + 3.0 * shape);
                2.0 * rise - 1.0
            }
        }
    }

    /// How long the volume takes to follow the wave.
    fn smooth_ms(self) -> Option<f32> {
        match self {
            Self::Pattern { smooth_ms, .. } => Some(smooth_ms),
            Self::Pump { .. } => Some(DROP_MS),
            _ => None,
        }
    }
}

impl Effect for Tremolo {
    type Settings = TremoloSettings;

    fn process(&mut self, settings: &TremoloSettings, frames: &mut [Frame]) {
        let kind = settings.kind;
        self.depth.set(settings.depth);
        self.shape.set(settings.shape);
        self.pan.set(settings.pan);
        self.against.set(kind == TremoloKind::Harmonic);
        let lag = kind.smooth_ms().map_or(0.0, |smooth| keep(self.sample_rate, smooth));
        let fade = keep(self.sample_rate, SWITCH_MS);
        let split = keep(self.sample_rate, 1000.0 / (TAU * SPLIT_HZ));
        let steps = if matches!(kind, TremoloKind::Pattern { .. }) { STEPS } else { 1 };
        let advance = settings.rate_hz / steps as f32 / self.sample_rate;

        let same = |before| std::mem::discriminant(&before) == std::mem::discriminant(&kind);
        if !self.kind.is_some_and(same) {
            let wave = kind.wave(self.phase, settings.shape);
            self.offset = if self.kind.is_some() { self.wave + self.offset - wave } else { 0.0 };
            self.wave = wave;
        }
        self.kind = Some(kind);

        for frame in frames {
            self.phase = (self.phase + advance).fract();
            let target = kind.wave(self.phase, self.shape.next());
            self.wave = target + flush(self.wave - target) * lag;
            self.offset = flush(self.offset * fade);
            let wave = self.wave + self.offset;
            let (depth, pan) = (self.depth.next(), self.pan.next());
            let gains = |wave: f32| {
                let volume = 1.0 - depth * (0.5 - 0.5 * wave);
                if pan == 0.0 {
                    return [volume; 2];
                }
                // Equal-power panning, scaled so the middle leaves both sides as they are.
                let (right, left) = ((0.5 + 0.5 * depth * wave) * FRAC_PI_2).sin_cos();
                [left, right].map(|side| lerp(volume, SQRT_2 * side, pan))
            };
            let against = self.against.next();
            let low = gains(wave);
            let high = if against == 0.0 { low } else { gains(lerp(wave, -wave, against)) };
            for side in 0..2 {
                let sample = frame[side];
                let lows = sample + flush(self.lows[side] - sample) * split;
                self.lows[side] = lows;
                frame[side] = sample * high[side] + lows * (low[side] - high[side]);
            }
        }
    }

    fn reset(&mut self) {
        self.depth.reset();
        self.shape.reset();
        self.pan.reset();
        self.against.reset();
        self.kind = None;
        self.lows = [0.0; 2];
    }

    fn align(&mut self, phase: f32) {
        self.phase = phase;
    }
}
