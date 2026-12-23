use std::f32::consts::PI;

use super::delay_line::DelayLine;
use super::slot::Effect;
use super::{Frame, lerp};

/// The longest slice it can repeat: a half note at 60 BPM.
pub const LONGEST_SLICE_SECONDS: f32 = 2.0;
/// Each repeat fades in and out over this long, so its edges don't click.
const EDGE_SECONDS: f32 = 0.003;
/// How long switching between the effect and the live sound takes.
const SWITCH_SECONDS: f32 = 0.005;
/// Released, a stopped tape spins back up this many times faster than it stopped.
const SPIN_UP: f32 = 4.0;

#[derive(Clone, Copy, PartialEq)]
pub enum GlitchMode {
    /// Repeats the last slice while held.
    Stutter,
    /// Plays the last slice backwards, over and over, while held.
    Reverse,
    /// Slows to a stop while held, and spins back up when let go.
    TapeStop,
}

#[derive(Clone)]
pub struct GlitchSettings {
    pub mode: GlitchMode,
    /// Held down, the effect plays; let go, the live sound returns.
    pub hold: bool,
    pub slice_seconds: f32,
    pub stop_seconds: f32,
}

/// Stutter, reverse and tape stop, played by holding a switch, for breaks and endings.
pub struct Glitch {
    sample_rate: f32,
    history: [DelayLine; 2],
    /// The slice caught when the switch went down.
    slices: [Vec<f32>; 2],
    length: usize,
    position: usize,
    held: bool,
    /// From 0 (live) to 1 (the effect).
    amount: f32,
    /// The tape's speed, and how far its playback has fallen behind the live sound.
    speed: f32,
    behind: f32,
}

impl Glitch {
    pub fn new(sample_rate: f32) -> Self {
        let longest = (LONGEST_SLICE_SECONDS * sample_rate) as usize;
        Self {
            sample_rate,
            // A tape stopping over the longest time falls behind by half of it, then spins back.
            history: std::array::from_fn(|_| DelayLine::new(2 * longest)),
            slices: std::array::from_fn(|_| vec![0.0; longest]),
            length: 1,
            position: 0,
            held: false,
            amount: 0.0,
            speed: 1.0,
            behind: 0.0,
        }
    }

    fn catch(&mut self, length: usize) {
        self.length = length.clamp(1, self.slices[0].len());
        for (slice, line) in self.slices.iter_mut().zip(&self.history) {
            for (i, sample) in slice[..self.length].iter_mut().enumerate() {
                *sample = line.read(self.length - 1 - i);
            }
        }
        self.position = 0;
    }

    /// The slice at the position, faded at its ends.
    fn slice(&self, channel: usize, backwards: bool) -> f32 {
        let edge = (EDGE_SECONDS * self.sample_rate).max(1.0);
        let from_end = (self.length - 1 - self.position) as f32;
        let fade = (self.position as f32 / edge).min(from_end / edge).min(1.0);
        let at = if backwards { self.length - 1 - self.position } else { self.position };
        let gain = (0.5 * PI * fade).sin();
        gain * gain * self.slices[channel][at]
    }
}

impl Effect for Glitch {
    type Settings = GlitchSettings;

    fn process(&mut self, settings: &GlitchSettings, frames: &mut [Frame]) {
        let switch = 1.0 / (SWITCH_SECONDS * self.sample_rate);
        let slow = 1.0 / (settings.stop_seconds * self.sample_rate);
        let longest = (self.slices[0].len() - 1) as f32;
        for frame in frames {
            // The slice ends just before the switch went down.
            if settings.hold && !self.held {
                self.catch((settings.slice_seconds * self.sample_rate) as usize);
            }
            self.held = settings.hold;
            for (line, sample) in self.history.iter_mut().zip(*frame) {
                line.push(sample);
            }

            let wet: Frame = match settings.mode {
                GlitchMode::Stutter | GlitchMode::Reverse => {
                    let backwards = settings.mode == GlitchMode::Reverse;
                    let wet = [self.slice(0, backwards), self.slice(1, backwards)];
                    self.position = (self.position + 1) % self.length;
                    wet
                }
                GlitchMode::TapeStop => {
                    self.speed = if settings.hold {
                        (self.speed - slow).max(0.0)
                    } else {
                        (self.speed + SPIN_UP * slow).min(1.0)
                    };
                    self.behind = (self.behind + 1.0 - self.speed).min(longest);
                    let delay = 1.0 + self.behind;
                    [self.history[0].read_between(delay), self.history[1].read_between(delay)]
                }
            };

            // Tape stop plays until it has spun back up, then jumps back to the live sound.
            let playing = match settings.mode {
                GlitchMode::TapeStop => settings.hold || self.speed < 1.0,
                _ => settings.hold,
            };
            self.amount = if playing {
                (self.amount + switch).min(1.0)
            } else {
                (self.amount - switch).max(0.0)
            };
            if self.amount == 0.0 {
                self.behind = 0.0;
            }
            for (sample, wet) in frame.iter_mut().zip(wet) {
                *sample = lerp(*sample, wet, self.amount);
            }
        }
    }

    fn reset(&mut self) {
        for line in &mut self.history {
            line.clear();
        }
        self.held = false;
        self.amount = 0.0;
        self.speed = 1.0;
        self.behind = 0.0;
    }
}
