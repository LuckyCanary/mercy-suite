use std::f32::consts::TAU;

use crate::dsp::delay_line::DelayLine;
use crate::dsp::slot::Effect;
use crate::dsp::smooth::Smooth;
use crate::dsp::{Frame, flush, keep, mix_gains};

/// How far full Depth sweeps either side of the centre.
const SWEEP_OCTAVES: f32 = 1.75;
/// The longest delay it can sweep to: from the lowest centre, 200 Hz.
const LONGEST_SECONDS: f32 = 0.0085;
/// The right side sweeps a quarter cycle behind the left.
const PHASES: [f32; 2] = [0.0, 0.25];
/// Above this each round of the feedback loses highs, which would whistle.
const FEEDBACK_HZ: f32 = 7_000.0;

/// How late the dry sound of the tape type is, so that the other can also overtake it.
const LATE_SECONDS: f32 = 0.001;
/// How far ahead of it and behind it full Depth takes the other.
const AHEAD_SECONDS: f32 = 0.000_9;
const BEHIND_SECONDS: f32 = 0.004;
/// The two sides pass each other at nearly the same time, or the whoosh would be lost.
const TAPE_PHASES: [f32; 2] = [0.0, 0.04];

#[derive(Clone, Copy, PartialEq)]
pub enum FlangerKind {
    /// A short delay with feedback, as in pedals.
    Pedal,
    /// Two tapes of which one falls behind and then overtakes the other, so the notches run up
    /// through all highs and come back.
    Tape,
}

#[derive(Clone)]
pub struct FlangerSettings {
    pub kind: FlangerKind,
    pub rate_hz: f32,
    pub depth: f32,
    /// The lowest notch in the middle of the sweep. Not for tape.
    pub centre_hz: f32,
    /// From -1 to 1. Negative feedback gives a hollower sound. Not for tape.
    pub feedback: f32,
    pub mix: f32,
}

#[derive(Default)]
struct Sweep {
    /// In samples, at the end of the last block.
    delay: Option<f32>,
    /// The feedback without its highs.
    echo: f32,
}

/// A very short swept delay mixed with the dry sound, which sweeps a comb of notches up and down.
pub struct Flanger {
    sample_rate: f32,
    phase: f32,
    depth: Smooth,
    /// In octaves.
    centre: Smooth,
    feedback: Smooth,
    mix: Smooth,
    lines: [DelayLine; 2],
    sweeps: [Sweep; 2],
}

impl Flanger {
    pub fn new(sample_rate: f32) -> Self {
        let longest = (LONGEST_SECONDS * sample_rate) as usize + 1;
        Self {
            sample_rate,
            phase: 0.0,
            depth: Smooth::new(sample_rate, 50.0),
            centre: Smooth::new(sample_rate, 50.0),
            feedback: Smooth::new(sample_rate, 20.0),
            mix: Smooth::new(sample_rate, 20.0),
            lines: std::array::from_fn(|_| DelayLine::new(longest)),
            sweeps: Default::default(),
        }
    }
}

impl Effect for Flanger {
    type Settings = FlangerSettings;

    fn process(&mut self, settings: &FlangerSettings, frames: &mut [Frame]) {
        let count = frames.len();
        let is_tape = settings.kind == FlangerKind::Tape;
        self.depth.set(settings.depth);
        self.centre.set(settings.centre_hz.log2());
        self.feedback.set(if is_tape { 0.0 } else { settings.feedback });
        self.mix.set(settings.mix);
        self.phase = (self.phase + settings.rate_hz * count as f32 / self.sample_rate).fract();
        let depth = self.depth.advance(count);
        let centre = self.centre.advance(count);
        let late = self.latency(settings);
        let darken = keep(self.sample_rate, 1000.0 / (TAU * FEEDBACK_HZ));

        let mut steps = [0.0; 2];
        let mut delays = [0.0; 2];
        for (side, sweep) in self.sweeps.iter_mut().enumerate() {
            let seconds = match settings.kind {
                FlangerKind::Pedal => {
                    let sway = ((self.phase + PHASES[side]) * TAU).sin();
                    0.5 / (centre + depth * SWEEP_OCTAVES * sway).exp2()
                }
                FlangerKind::Tape => {
                    // Squared, it takes its time where the two are close.
                    let sway = 0.5 - 0.5 * ((self.phase + TAPE_PHASES[side]) * TAU).cos();
                    let behind = (AHEAD_SECONDS + BEHIND_SECONDS) * sway * sway - AHEAD_SECONDS;
                    late as f32 / self.sample_rate + depth * behind
                }
            };
            // Reading before writing adds one sample of delay, and reading between samples needs
            // another.
            let target = (seconds * self.sample_rate).max(2.0) - 1.0;
            delays[side] = sweep.delay.replace(target).unwrap_or(target);
            steps[side] = (target - delays[side]) / count as f32;
        }

        for frame in frames {
            let feedback = self.feedback.next();
            let (dry, wet) = mix_gains(self.mix.next());
            for (side, sample) in frame.iter_mut().enumerate() {
                let (line, sweep) = (&mut self.lines[side], &mut self.sweeps[side]);
                delays[side] += steps[side];
                let echo = line.read_between(delays[side].max(1.0));
                sweep.echo = echo + flush(sweep.echo - echo) * darken;
                line.push(flush(*sample + feedback * sweep.echo));
                let straight = if is_tape { line.read(late) } else { *sample };
                *sample = dry * straight + wet * echo;
            }
        }
    }

    fn reset(&mut self) {
        for smooth in [&mut self.depth, &mut self.centre, &mut self.feedback, &mut self.mix] {
            smooth.reset();
        }
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.sweeps = Default::default();
    }

    fn latency(&self, settings: &FlangerSettings) -> usize {
        if settings.kind == FlangerKind::Tape { self.longest_latency() } else { 0 }
    }

    fn longest_latency(&self) -> usize {
        (LATE_SECONDS * self.sample_rate) as usize
    }

    fn align(&mut self, phase: f32) {
        self.phase = phase;
    }
}
