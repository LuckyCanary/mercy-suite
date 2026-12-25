//! The filter of analog synthesizers: four stages in a row, fed back around all of them.

use std::f32::consts::PI;

use super::oversample::Times4;
use super::{Frame, flush, lerp};

/// How hard sound at full level presses on the loop's clipping without drive. Guitars play far
/// below that, so notes only begin to round it.
const PRESSURE: f32 = 2.5;
/// Close to 4, where it would sing on its own.
const MOST_FEEDBACK: f32 = 3.85;
/// Resonance takes lows away, as in the real circuit. This much of what is lost comes back.
const KEPT_LOWS: f32 = 0.6;

#[derive(Clone, Copy, Default)]
struct Tuning {
    /// How far each stage goes to its input in a step.
    step: f32,
    feedback: f32,
}

/// The clipping sits inside the loop, so the harder it is driven, the more the resonance gives way
/// and growls instead of whistling. It runs at four times the rate, which keeps what the clipping
/// adds from folding back.
pub struct Ladder {
    sample_rate: f32,
    stages: [[f32; 4]; 2],
    oversampled: [Times4; 2],
    now: Option<Tuning>,
}

impl Ladder {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            stages: Default::default(),
            oversampled: std::array::from_fn(|_| Times4::new(sample_rate)),
            now: None,
        }
    }

    /// `resonance` counts as the Q of the other filters does, and `drive` is a gain.
    pub fn process(&mut self, hz: f32, resonance: f32, drive: f32, frames: &mut [Frame]) {
        let warped = (PI * hz / (4.0 * self.sample_rate)).tan();
        let target = Tuning {
            step: warped / (1.0 + warped),
            feedback: MOST_FEEDBACK * (1.0 - (-(resonance - 0.5).max(0.0) / 2.6).exp()),
        };
        let from = self.now.replace(target).unwrap_or(target);
        let count = frames.len() as f32;
        let pressure = PRESSURE * drive;
        for (index, frame) in frames.iter_mut().enumerate() {
            let share = (index + 1) as f32 / count;
            let step = lerp(from.step, target.step, share);
            let feedback = lerp(from.feedback, target.feedback, share);
            let level = (1.0 + KEPT_LOWS * feedback) / (PRESSURE * drive.sqrt());
            let through = step.powi(4);
            let sides = self.stages.iter_mut().zip(&mut self.oversampled);
            for (sample, (stages, oversampled)) in frame.iter_mut().zip(sides) {
                *sample = level
                    * oversampled.process(pressure * *sample, |input| {
                        // What the last stage puts out without any new input, by which the loop
                        // can be worked out within the step instead of a step late.
                        let rest =
                            stages.iter().fold(0.0, |sum, stage| step * sum + (1.0 - step) * stage);
                        let mut sound = (input - feedback * rest) / (1.0 + feedback * through);
                        sound = sound.tanh();
                        for stage in stages.iter_mut() {
                            let change = step * (sound - *stage);
                            sound = *stage + change;
                            *stage = flush(sound + change);
                        }
                        sound
                    });
            }
        }
    }

    pub fn reset(&mut self) {
        self.stages = Default::default();
        self.oversampled.iter_mut().for_each(Times4::reset);
        self.now = None;
    }
}
