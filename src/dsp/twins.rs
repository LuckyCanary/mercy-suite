//! Spares the heavy effects the second channel while both carry the same sound, as a guitar does
//! up to the first stereo effect.

use super::Frame;

/// How long both channels must get the same before what they remember of other sound is gone.
const SETTLE_SECONDS: f32 = 1.0;

pub struct Twins {
    settle: usize,
    /// How many frames of the same sound it still takes until the channels are alike.
    apart: usize,
}

impl Twins {
    pub fn new(sample_rate: f32) -> Self {
        Self { settle: (SETTLE_SECONDS * sample_rate) as usize, apart: 0 }
    }

    /// How many of the channels have to process these frames. If it is one, the second gets the
    /// same result.
    pub fn count<C: Clone>(&mut self, frames: &[Frame], channels: &mut [C; 2]) -> usize {
        let was_apart = self.apart > 0;
        if frames.iter().any(|[left, right]| left != right) {
            if !was_apart {
                channels[1] = channels[0].clone();
            }
            self.apart = self.settle;
            return 2;
        }
        self.apart = self.apart.saturating_sub(frames.len());
        if was_apart { 2 } else { 1 }
    }

    /// For when both channels are cleared.
    pub fn reset(&mut self) {
        self.apart = 0;
    }
}
