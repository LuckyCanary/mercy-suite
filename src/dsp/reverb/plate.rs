//! The tank of the plate in Jon Dattorro's "Effect Design, Part 1" (1997): two halves, each an
//! allpass, a delay, another allpass and another delay, feed each other. The output is picked up
//! all over the tank, so it is dense at once. The natural reverb's diffuser goes before it in place
//! of the paper's four allpasses, which ring a little.

use super::{Aim, BLOCK, Frame, Network, Ramp, contain};

const MIN_SCALE: f32 = 0.35;
const MAX_SCALE: f32 = 1.0;

/// The parts of each half in the order the sound passes them, by the loop line they borrow, with
/// their lengths in seconds at scale 1.
const SWAYING: usize = 0;
const FIRST: usize = 1;
const SMEARING: usize = 2;
const SECOND: usize = 3;
const HALVES: [[(usize, f32); 4]; 2] = [
    [(0, 0.022580), (7, 0.149625), (2, 0.060482), (5, 0.124996)],
    [(1, 0.030510), (6, 0.141695), (3, 0.089244), (4, 0.106280)],
];
const SWAYING_GAIN: f32 = 0.7;
const SMEARING_GAIN: f32 = 0.5;

const TAPS: usize = 7;
/// Where each side picks up the sound: the half, its part, how far into it in seconds, and the
/// sign.
const PICKUPS: [[(usize, usize, f32, f32); TAPS]; 2] = [
    [
        (1, FIRST, 0.008938, 1.0),
        (1, FIRST, 0.099929, 1.0),
        (1, SMEARING, 0.064279, -1.0),
        (1, SECOND, 0.067068, 1.0),
        (0, FIRST, 0.066866, -1.0),
        (0, SMEARING, 0.006283, -1.0),
        (0, SECOND, 0.035819, -1.0),
    ],
    [
        (0, FIRST, 0.011861, 1.0),
        (0, FIRST, 0.121871, 1.0),
        (0, SMEARING, 0.041262, -1.0),
        (0, SECOND, 0.089816, 1.0),
        (1, FIRST, 0.070932, -1.0),
        (1, SMEARING, 0.011256, -1.0),
        (1, SECOND, 0.004066, -1.0),
    ],
];

/// Where the pickups are now, and how loud.
#[derive(Default)]
pub struct Tank {
    delays: [[Ramp; TAPS]; 2],
    gains: [[f32; TAPS]; 2],
}

impl Network {
    pub(super) fn aim_plate(&mut self, aim: &Aim) -> f32 {
        let scale = MIN_SCALE * (MAX_SCALE / MIN_SCALE).powf(aim.size);
        let samples = scale * self.sample_rate;
        self.aim_diffusers(1, scale, aim);
        let mut total = 0.0;
        for (half, parts) in HALVES.iter().enumerate() {
            for (part, (line, seconds)) in parts.iter().enumerate() {
                let mut delay = aim.whole(seconds * samples);
                if part == SWAYING || part == SECOND {
                    delay += self.drift(*line, aim);
                }
                let most = if part == SWAYING { SWAYING_GAIN } else { SMEARING_GAIN };
                self.allpass_gains[*line] = aim.allpass_gain(most, seconds * scale);
                self.loops[*line].aim(delay, aim.frames);
                total += seconds * scale;
            }
            for (damper, pair) in parts.chunks(2).enumerate() {
                let seconds = scale * (pair[0].1 + pair[1].1);
                self.dampers[2 * half + damper].aim(seconds, aim.decay_seconds, aim.treble_share);
            }
        }
        for (side, pickups) in PICKUPS.iter().enumerate() {
            for (tap, (.., seconds, sign)) in pickups.iter().enumerate() {
                self.tank.delays[side][tap].aim(aim.whole(seconds * samples), aim.frames);
                // The tank only turns the sound down where its parts meet. Counting the way there
                // makes short decays fade evenly instead of in steps.
                let faded = 10f32.powf(-3.0 * seconds * scale / aim.decay_seconds);
                self.tank.gains[side][tap] = sign * faded;
            }
        }
        aim.level(total / 2.0)
    }

    pub(super) fn play_plate(&mut self, sound: &mut [Frame], shares: &[f32; BLOCK]) {
        for (frame, share) in sound.iter_mut().zip(shares) {
            let crossing: [f32; 2] = std::array::from_fn(|half| {
                let (line, _) = HALVES[half][SECOND];
                let passed = self.loops[line].read();
                self.dampers[2 * half + 1].process(passed, self.damper_follow)
            });
            let risen = self.rise(*share, crossing[0] - crossing[1]);
            let spread = self.diffuse(1, *frame);
            for (half, parts) in HALVES.iter().enumerate() {
                let fresh = 0.5 * spread.iter().skip(half).step_by(2).sum::<f32>();
                let sign = if half == 0 { 1.0 } else { -1.0 };
                let entering = contain(*share, fresh + crossing[1 - half] + sign * risen);
                let gain = self.allpass_gains[parts[SWAYING].0];
                let entering = self.loops[parts[SWAYING].0].allpass(entering, -gain);
                let first = &mut self.loops[parts[FIRST].0];
                let passed = first.read();
                first.line.push(entering);
                let damped = self.dampers[2 * half].process(passed, self.damper_follow);
                let gain = self.allpass_gains[parts[SMEARING].0];
                let smeared = self.loops[parts[SMEARING].0].allpass(damped, gain);
                self.loops[parts[SECOND].0].line.push(smeared);
            }
            for (side, sample) in frame.iter_mut().enumerate() {
                let taps = self.tank.delays[side].iter_mut().zip(&self.tank.gains[side]);
                let pickups = PICKUPS[side].iter().zip(taps);
                *sample = pickups
                    .map(|((half, part, ..), (delay, gain))| {
                        let line = &self.loops[HALVES[*half][*part].0].line;
                        gain * line.read_between(delay.next().max(1.0))
                    })
                    .sum();
            }
        }
    }
}
