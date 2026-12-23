use std::f32::consts::TAU;

use super::delay_line::DelayLine;
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Svf};
use super::{Frame, keep, lerp};

/// Below this the drum plays, above it the horn.
const CROSSOVER_HZ: f32 = 800.0;
/// Turns a second, slow (chorale) and fast (tremolo), for the horn and the drum.
const HORN_HZ: [f32; 2] = [0.83, 6.7];
const DRUM_HZ: [f32; 2] = [0.7, 5.9];
/// How long each takes to change speed: the light horn quickly, the heavy drum slowly.
const HORN_RAMP_MS: f32 = 700.0;
const DRUM_RAMP_MS: f32 = 3_500.0;
/// At full depth: how far the horn's mouth swings towards and away from a microphone, in seconds
/// of sound travel, and how much louder and quieter it gets.
const HORN_SWING_SECONDS: f32 = 0.000_5;
const HORN_LOUDNESS: f32 = 0.6;
const DRUM_SWING_SECONDS: f32 = 0.000_2;
const DRUM_LOUDNESS: f32 = 0.35;
/// The delay the swing moves around, so it never reaches zero.
const CENTRE_SECONDS: f32 = 0.002;

#[derive(Clone)]
pub struct RotarySettings {
    pub fast: bool,
    pub depth: f32,
    pub mix: f32,
}

/// One spinning speaker heard by two microphones on opposite sides of it.
struct Rotor {
    line: DelayLine,
    phase: f32,
    speed: f32,
}

impl Rotor {
    fn new(sample_rate: f32) -> Self {
        let longest = (CENTRE_SECONDS + HORN_SWING_SECONDS) * sample_rate + 2.0;
        Self { line: DelayLine::new(longest as usize), phase: 0.0, speed: 0.0 }
    }

    /// Left and right, for one sample of input.
    fn process(&mut self, input: f32, sample_rate: f32, swing: f32, loudness: f32) -> Frame {
        self.line.push(input);
        self.phase = (self.phase + self.speed / sample_rate).fract();
        let angle = self.phase * TAU;
        let centre = CENTRE_SECONDS * sample_rate;
        // Facing one microphone it is nearer and louder, and so farther from the other.
        [angle.sin(), -angle.sin()].map(|facing| {
            let delay = centre - swing * sample_rate * facing;
            let gain = 1.0 + loudness * facing;
            gain * self.line.read_between(delay)
        })
    }
}

/// A rotating speaker cabinet: a horn for the highs and a drum for the lows, each spinning, which
/// sweeps the pitch a little and the loudness a lot, and moves the sound from side to side.
pub struct Rotary {
    sample_rate: f32,
    crossover: Coefficients,
    filter: Svf,
    horn: Rotor,
    drum: Rotor,
    horn_ramp: f32,
    drum_ramp: f32,
    depth: Smooth,
    mix: Smooth,
    started: bool,
}

impl Rotary {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            crossover: Coefficients::low_pass(sample_rate, CROSSOVER_HZ, BUTTERWORTH_Q),
            filter: Svf::default(),
            horn: Rotor::new(sample_rate),
            drum: Rotor::new(sample_rate),
            horn_ramp: keep(sample_rate, HORN_RAMP_MS),
            drum_ramp: keep(sample_rate, DRUM_RAMP_MS),
            depth: Smooth::new(sample_rate, 50.0),
            mix: Smooth::new(sample_rate, 20.0),
            started: false,
        }
    }
}

impl Effect for Rotary {
    type Settings = RotarySettings;

    fn mix(settings: &mut RotarySettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &RotarySettings, frames: &mut [Frame]) {
        let speed = usize::from(settings.fast);
        let (horn_target, drum_target) = (HORN_HZ[speed], DRUM_HZ[speed]);
        // Switched on, it is already turning at the chosen speed.
        if !self.started {
            self.horn.speed = horn_target;
            self.drum.speed = drum_target;
            self.started = true;
        }
        self.depth.set(settings.depth);
        self.mix.set(settings.mix);

        for frame in frames {
            self.horn.speed = horn_target + self.horn_ramp * (self.horn.speed - horn_target);
            self.drum.speed = drum_target + self.drum_ramp * (self.drum.speed - drum_target);
            let depth = self.depth.next();
            let mix = self.mix.next();
            let mono = 0.5 * (frame[0] + frame[1]);
            let low = self.filter.process(&self.crossover, mono);
            let high = mono - low;
            let rate = self.sample_rate;
            let horn =
                self.horn.process(high, rate, depth * HORN_SWING_SECONDS, depth * HORN_LOUDNESS);
            let drum =
                self.drum.process(low, rate, depth * DRUM_SWING_SECONDS, depth * DRUM_LOUDNESS);
            for ((sample, horn), drum) in frame.iter_mut().zip(horn).zip(drum) {
                *sample = lerp(*sample, horn + drum, mix);
            }
        }
    }

    fn reset(&mut self) {
        self.filter = Svf::default();
        self.horn.line.clear();
        self.drum.line.clear();
        self.started = false;
        self.depth.reset();
        self.mix.reset();
    }
}
