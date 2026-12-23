use std::f32::consts::TAU;

use super::delay_line::DelayLine;
use super::slot::Effect;
use super::smooth::Smooth;
use super::{Frame, mix_gains};

const CENTRE_SECONDS: f32 = 0.012;
const MAX_SWING_SECONDS: f32 = 0.005;
/// Fast rates get a smaller swing, so full Depth never detunes by more than about a third of a
/// semitone.
const MAX_DETUNE: f32 = 0.02;
/// Two voices per side, spread around the cycle so left and right never move together.
const PHASES: [[f32; 2]; 2] = [[0.0, 0.5], [0.25, 0.75]];

#[derive(Clone)]
pub struct ChorusSettings {
    pub rate_hz: f32,
    pub depth: f32,
    pub mix: f32,
}

pub struct Chorus {
    sample_rate: f32,
    phase: f32,
    swing: Smooth,
    mix: Smooth,
    lines: [DelayLine; 2],
}

impl Chorus {
    pub fn new(sample_rate: f32) -> Self {
        let longest = ((CENTRE_SECONDS + MAX_SWING_SECONDS) * sample_rate) as usize + 1;
        Self {
            sample_rate,
            phase: 0.0,
            swing: Smooth::new(sample_rate, 50.0),
            mix: Smooth::new(sample_rate, 20.0),
            lines: std::array::from_fn(|_| DelayLine::new(longest)),
        }
    }
}

impl Effect for Chorus {
    type Settings = ChorusSettings;
    const REPEATS: bool = true;
    const EVEN_POWER: bool = true;

    fn mix(settings: &mut ChorusSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &ChorusSettings, frames: &mut [Frame]) {
        let swing_seconds = MAX_SWING_SECONDS.min(MAX_DETUNE / (TAU * settings.rate_hz));
        self.swing.set(settings.depth * swing_seconds * self.sample_rate);
        self.mix.set(settings.mix);

        for frame in frames {
            self.phase = (self.phase + settings.rate_hz / self.sample_rate).fract();
            let swing = self.swing.next();
            let (dry, wet) = mix_gains(self.mix.next());
            for ((sample, line), phases) in frame.iter_mut().zip(&mut self.lines).zip(PHASES) {
                line.push(*sample);
                let voices: f32 = phases
                    .iter()
                    .map(|offset| {
                        let sway = ((self.phase + offset) * TAU).sin();
                        line.read_between(CENTRE_SECONDS * self.sample_rate + swing * sway)
                    })
                    .sum();
                *sample = dry * *sample + wet * std::f32::consts::FRAC_1_SQRT_2 * voices;
            }
        }
    }

    fn reset(&mut self) {
        self.swing.reset();
        self.mix.reset();
        for line in &mut self.lines {
            line.clear();
        }
    }
}
