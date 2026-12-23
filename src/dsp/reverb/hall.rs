//! A larger network than the natural one: each loop is longer and has an allpass inside, so the
//! echoes multiply on every pass, and the tail builds up slowly instead of starting at its loudest.

use super::{Aim, BLOCK, Frame, LINES, LOOP_SECONDS, Network, contain, hadamard};

const MIN_SCALE: f32 = 0.7;
/// A little short of the longest the lines can take, which leaves room for the wider drift.
const MAX_SCALE: f32 = 1.95;
/// Spreads the input over the first diffuser's lines, which are free: the hall leaves out that
/// stage. The longest loops get the shortest, or the loops would differ too much in length.
const ALLPASS_SECONDS: [f32; LINES] =
    [0.0353, 0.0297, 0.0271, 0.0193, 0.0161, 0.0137, 0.0056, 0.0029];
const ALLPASS_GAIN: f32 = 0.5;
/// The sway reaches this many times as far as in the natural reverb. Longer loops pass it less
/// often, and a large space can take more.
const DRIFT: f32 = 1.6;
/// Makes it as loud as the natural reverb.
const LEVEL: f32 = 0.9;

impl Network {
    pub(super) fn aim_hall(&mut self, aim: &Aim) -> f32 {
        let scale = MIN_SCALE * (MAX_SCALE / MIN_SCALE).powf(aim.size);
        self.aim_diffusers(1, scale, aim);
        let mut total = 0.0;
        for index in 0..LINES {
            let line = LOOP_SECONDS[index] * scale;
            let delay = line * self.sample_rate + DRIFT * self.drift(index, aim);
            self.loops[index].aim(delay, aim.frames);
            let allpass = ALLPASS_SECONDS[index] * scale;
            let delay = aim.whole(allpass * self.sample_rate).max(1.0);
            self.diffusers[0][LINES - 1 - index].aim(delay, aim.frames);
            self.allpass_gains[index] = aim.allpass_gain(ALLPASS_GAIN, allpass);
            self.dampers[index].aim(line + allpass, aim.decay_seconds, aim.treble_share);
            total += line + allpass;
        }
        LEVEL * aim.level(total / LINES as f32)
    }

    pub(super) fn play_hall(&mut self, sound: &mut [Frame], shares: &[f32; BLOCK]) {
        for (frame, share) in sound.iter_mut().zip(shares) {
            let spread = self.diffuse(1, *frame);
            let mut tails = [0.0; LINES];
            for (index, tail) in tails.iter_mut().enumerate() {
                let passed = self.loops[index].read();
                let gain = self.allpass_gains[index];
                *tail = self.diffusers[0][LINES - 1 - index].allpass(passed, gain);
            }
            // Heard before it is damped, or the first echoes would be lost in short decays.
            *frame = [
                tails[0] - tails[2] + tails[4] - tails[6],
                tails[1] - tails[3] + tails[5] - tails[7],
            ];
            for (tail, damper) in tails.iter_mut().zip(&mut self.dampers) {
                *tail = damper.process(*tail, self.damper_follow);
            }
            let risen = self.rise(*share, (tails[0] - tails[1] + tails[2] - tails[3]) * 0.5);
            let mixed = hadamard(tails);
            for (index, line) in self.loops.iter_mut().enumerate() {
                let sign = if index % 2 == 0 { 1.0 } else { -1.0 };
                line.line.push(contain(*share, spread[index] + mixed[index] + sign * risen));
            }
        }
    }
}
