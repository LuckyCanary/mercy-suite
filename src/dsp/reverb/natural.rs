//! A feedback delay network behind a diffuser: the diffuser smears the input into thousands of
//! echoes, the network makes them decay at the requested rate.

use super::{Aim, BLOCK, Frame, LINES, LOOP_SECONDS, MAX_SCALE, Network, contain};

const MIN_SCALE: f32 = 0.25;

impl Network {
    pub(super) fn aim_natural(&mut self, aim: &Aim) -> f32 {
        let scale = MIN_SCALE * (MAX_SCALE / MIN_SCALE).powf(aim.size);
        self.aim_diffusers(0, scale, aim);
        for (index, loop_seconds) in LOOP_SECONDS.into_iter().enumerate() {
            let seconds = loop_seconds * scale;
            let delay = seconds * self.sample_rate + self.drift(index, aim);
            self.loops[index].aim(delay, aim.frames);
            self.dampers[index].aim(seconds, aim.decay_seconds, aim.treble_share);
        }
        aim.level(LOOP_SECONDS.iter().sum::<f32>() / LINES as f32 * scale)
    }

    pub(super) fn play_natural(&mut self, sound: &mut [Frame], shares: &[f32; BLOCK]) {
        for (frame, share) in sound.iter_mut().zip(shares) {
            let spread = self.diffuse(0, *frame);
            // Read before write, so the loops are one sample longer than their delay.
            let mut tails = [0.0; LINES];
            for ((tail, line), damper) in
                tails.iter_mut().zip(&mut self.loops).zip(&mut self.dampers)
            {
                *tail = damper.process(line.read(), self.damper_follow);
            }
            let shared = tails.iter().sum::<f32>() * 2.0 / LINES as f32;
            let risen = self.rise(*share, (tails[0] - tails[1] + tails[2] - tails[3]) * 0.5);
            for (index, ((line, tail), fresh)) in
                self.loops.iter_mut().zip(&tails).zip(&spread).enumerate()
            {
                let sign = if index % 2 == 0 { 1.0 } else { -1.0 };
                line.line.push(contain(*share, fresh + tail - shared + sign * risen));
            }
            *frame = [
                tails[0] - tails[2] + tails[4] - tails[6],
                tails[1] - tails[3] + tails[5] - tails[7],
            ];
        }
    }
}
