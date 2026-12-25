use std::f32::consts::TAU;

use super::delay_line::DelayLine;
use super::layer::Heard;
use super::pitch::tracker::Tracker;
use super::slot::Effect;
use super::smooth::Smooth;
use super::{BLOCK, Frame, lerp};

/// Two chains of allpass filters whose outputs stay a quarter turn apart from about 20 Hz to
/// 20 kHz (Olli Niemitalo's coefficients, squared here), which turns the sound into the pair of
/// signals a frequency shifter needs.
const FIRST: [f32; 4] = [0.479_400_9, 0.876_218_5, 0.976_597_6, 0.997_499_3];
const SECOND: [f32; 4] = [0.161_758_5, 0.733_028_9, 0.945_349_7, 0.990_599_2];

/// What is fed back comes this much later. Long enough for the notches it cuts to sit in the guitar's
/// range, and short enough not to be heard as an echo.
const FEEDBACK_SECONDS: f32 = 0.004;

#[derive(Clone, Copy, PartialEq)]
pub enum RingMode {
    /// Multiplies by a sine: every frequency becomes a pair, a bell or robot tone.
    Ring,
    /// Moves every frequency up by the same number of hertz, which breaks their harmonic ratios.
    ShiftUp,
    ShiftDown,
}

#[derive(Clone)]
pub struct RingModSettings {
    pub mode: RingMode,
    pub hz: f32,
    /// Goes by the note played instead of `hz`: that note, moved by this many semitones.
    pub interval: Option<f32>,
    /// How much of the result goes through again, from 0 to 1. Shifted by a few hertz each time, it
    /// rises or falls without end.
    pub feedback: f32,
    pub mix: f32,
}

#[derive(Clone, Copy, Default)]
struct Allpass {
    inputs: [f32; 2],
    outputs: [f32; 2],
}

impl Allpass {
    fn process(&mut self, coefficient: f32, input: f32) -> f32 {
        let output = coefficient * (input + self.outputs[1]) - self.inputs[1];
        self.inputs = [input, self.inputs[0]];
        self.outputs = [output, self.outputs[0]];
        output
    }
}

#[derive(Clone, Copy, Default)]
struct Hilbert {
    first: [Allpass; 4],
    second: [Allpass; 4],
    /// The first chain is a sample behind the second.
    delayed: f32,
}

impl Hilbert {
    /// The sound and the same sound a quarter turn earlier.
    fn process(&mut self, input: f32) -> (f32, f32) {
        let mut real = input;
        for (allpass, coefficient) in self.first.iter_mut().zip(FIRST) {
            real = allpass.process(coefficient, real);
        }
        let mut imaginary = input;
        for (allpass, coefficient) in self.second.iter_mut().zip(SECOND) {
            imaginary = allpass.process(coefficient, imaginary);
        }
        let delayed = self.delayed;
        self.delayed = real;
        (delayed, imaginary)
    }
}

/// A ring modulator and a frequency shifter, for metallic, bell-like and robotic sounds.
pub struct RingMod {
    sample_rate: f32,
    phase: f32,
    hz: Smooth,
    feedback: Smooth,
    mix: Smooth,
    hilberts: [Hilbert; 2],
    lines: [DelayLine; 2],
    late: usize,
    tracker: Tracker,
    /// The last note heard, in hertz.
    note: Option<f32>,
    /// The guitar as played, for the frames about to be processed.
    played: [f32; BLOCK],
}

impl RingMod {
    pub fn new(sample_rate: f32) -> Self {
        let late = (FEEDBACK_SECONDS * sample_rate) as usize;
        Self {
            sample_rate,
            phase: 0.0,
            hz: Smooth::new(sample_rate, 30.0),
            feedback: Smooth::new(sample_rate, 20.0),
            mix: Smooth::new(sample_rate, 20.0),
            hilberts: Default::default(),
            lines: std::array::from_fn(|_| DelayLine::new(late)),
            late,
            tracker: Tracker::new(sample_rate),
            note: None,
            played: [0.0; BLOCK],
        }
    }
}

impl Effect for RingMod {
    type Settings = RingModSettings;

    fn mix(settings: &mut RingModSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &RingModSettings, frames: &mut [Frame]) {
        if settings.interval.is_some() {
            for sample in &self.played[..frames.len()] {
                self.tracker.push(*sample);
            }
            // Chords and silence have no note, so the last one stays.
            self.note = self.tracker.period().map(|period| self.sample_rate / period).or(self.note);
        }
        let by_note = settings.interval.zip(self.note);
        self.hz.set(by_note.map_or(settings.hz, |(interval, note)| {
            (note * (interval / 12.0).exp2()).min(0.45 * self.sample_rate)
        }));
        self.feedback.set(settings.feedback);
        self.mix.set(settings.mix);
        for frame in frames {
            self.phase = (self.phase + self.hz.next() / self.sample_rate).fract();
            let (sin, cos) = (self.phase * TAU).sin_cos();
            let mix = self.mix.next();
            let feedback = self.feedback.next();
            let sides = self.hilberts.iter_mut().zip(&mut self.lines);
            for (sample, (hilbert, line)) in frame.iter_mut().zip(sides) {
                let again = if feedback > 0.0 { feedback * line.read(self.late - 1) } else { 0.0 };
                let input = *sample + again;
                let (real, quarter) = hilbert.process(input);
                let wet = match settings.mode {
                    RingMode::Ring => input * cos,
                    RingMode::ShiftUp => real * cos + quarter * sin,
                    RingMode::ShiftDown => real * cos - quarter * sin,
                };
                if feedback > 0.0 {
                    line.push(wet);
                }
                *sample = lerp(*sample, wet, mix);
            }
        }
    }

    fn reset(&mut self) {
        self.hz.reset();
        self.mix.reset();
        self.hilberts = Default::default();
        self.feedback.reset();
        for line in &mut self.lines {
            line.clear();
        }
        self.tracker.reset();
        self.note = None;
    }

    fn listen(&mut self, heard: &Heard, late: usize, count: usize) {
        self.played = heard.played.latest(late, count);
    }
}
