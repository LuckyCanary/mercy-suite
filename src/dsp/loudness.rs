//! Evens out how loud two sounds are while they are compared, as the louder one seems better.

use super::smooth::Smooth;
use super::svf::{Coefficients, Svf};
use super::{Frame, db_to_gain, gain_to_db};

/// Input quieter than this is a pause, which says nothing about how loud a sound is.
const PAUSE_DB: f32 = -55.0;
/// After a switch the sound before still rings.
const WAIT_SECONDS: f32 = 0.4;
/// How much has to be played on a side before it counts.
const LEAST_SECONDS: f32 = 0.5;
/// How far back a side is listened to.
const SPAN_SECONDS: f32 = 3.0;
const MOST_DB: f32 = 40.0;

/// Weighs frequencies about as ITU-R BS.1770 does, for one stereo signal.
#[derive(Default)]
pub struct Ear([[Svf; 2]; 2]);

pub fn ear_weights(sample_rate: f32) -> [Coefficients; 2] {
    [
        Coefficients::high_shelf(sample_rate, 1500.0, 0.7, 4.0),
        Coefficients::high_pass(sample_rate, 38.0, 0.5),
    ]
}

impl Ear {
    /// The mean square of a block of frames.
    pub fn hear_frames(&mut self, weights: &[Coefficients; 2], frames: &[Frame]) -> f32 {
        let mut sum = 0.0;
        for frame in frames {
            for (filters, sample) in self.0.iter_mut().zip(frame) {
                let [shelf, high_pass] = filters;
                let heard = high_pass.process(&weights[1], shelf.process(&weights[0], *sample));
                sum += heard * heard;
            }
        }
        sum / (2 * frames.len().max(1)) as f32
    }

    /// The mean square of a block.
    fn hear(&mut self, weights: &[Coefficients; 2], channels: [&[f32]; 2]) -> f32 {
        let mut sum = 0.0;
        for (filters, channel) in self.0.iter_mut().zip(channels) {
            for sample in channel {
                let [shelf, high_pass] = filters;
                let heard = high_pass.process(&weights[1], shelf.process(&weights[0], *sample));
                sum += heard * heard;
            }
        }
        sum / (2 * channels[0].len().max(1)) as f32
    }
}

/// How loud a side was played and heard.
#[derive(Clone, Copy, Default)]
struct Heard {
    input: f32,
    output: f32,
    seconds: f32,
}

impl Heard {
    /// How much louder the sound makes what is played, which doesn't depend on how hard that is.
    fn db(&self) -> Option<f32> {
        let is_enough = self.seconds >= LEAST_SECONDS && self.output > 0.0;
        is_enough.then(|| 0.5 * (gain_to_db(self.output) - gain_to_db(self.input)))
    }
}

pub struct Matcher {
    sample_rate: f32,
    weights: [Coefficients; 2],
    ears: [Ear; 2],
    input: f32,
    /// The layer compared and which of its two sides plays.
    playing: Option<(usize, usize)>,
    wait: f32,
    sides: [Heard; 2],
    gain: Smooth,
}

impl Matcher {
    pub fn new(sample_rate: f32) -> Self {
        let mut gain = Smooth::new(sample_rate, 20.0);
        gain.set(1.0);
        Self {
            sample_rate,
            weights: ear_weights(sample_rate),
            ears: Default::default(),
            input: 0.0,
            playing: None,
            wait: 0.0,
            sides: Default::default(),
            gain,
        }
    }

    /// Belongs before the effects, with what is compared, if anything.
    pub fn before(&mut self, playing: Option<(usize, usize)>, left: &[f32], right: &[f32]) {
        if playing != self.playing {
            if playing.map(|(layer, _)| layer) != self.playing.map(|(layer, _)| layer) {
                self.sides = Default::default();
                self.ears = Default::default();
            }
            self.playing = playing;
            self.wait = WAIT_SECONDS;
        }
        if playing.is_some() {
            self.input = self.ears[0].hear(&self.weights, [left, right]);
        }
    }

    /// Belongs behind everything. Only ever turns the louder side down, so nothing clips. Returns
    /// whether both sides were played for long enough to be evened out.
    pub fn after(&mut self, left: &mut [f32], right: &mut [f32]) -> bool {
        let mut target = 1.0;
        let mut is_matched = false;
        if let Some((_, side)) = self.playing {
            let output = self.ears[1].hear(&self.weights, [left, right]);
            let seconds = left.len() as f32 / self.sample_rate;
            if self.wait > 0.0 {
                self.wait -= seconds;
            } else if 0.5 * gain_to_db(self.input) > PAUSE_DB && output.is_finite() {
                let heard = &mut self.sides[side];
                heard.seconds = (heard.seconds + seconds).min(SPAN_SECONDS);
                let share = (seconds / heard.seconds).min(1.0);
                heard.input += share * (self.input - heard.input);
                heard.output += share * (output - heard.output);
            }
            if let (Some(own), Some(other)) = (self.sides[side].db(), self.sides[1 - side].db()) {
                target = db_to_gain((other - own).clamp(-MOST_DB, 0.0));
                is_matched = true;
            }
        }
        self.gain.set(target);
        if !(self.gain.is_settled() && target == 1.0) {
            for (left, right) in left.iter_mut().zip(right) {
                let gain = self.gain.next();
                *left *= gain;
                *right *= gain;
            }
        }
        is_matched
    }

    pub fn reset(&mut self) {
        self.ears = Default::default();
        self.wait = WAIT_SECONDS;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays noise of a loudness through a sound that only has a gain. Returns the gain of the
    /// whole in the end.
    fn play(matcher: &mut Matcher, playing: Option<(usize, usize)>, input: f32, gain: f32) -> f32 {
        let mut seed = 1u32;
        let mut last = 0.0;
        for _ in 0..200 {
            let block: [f32; 512] = std::array::from_fn(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                input * (seed as f32 / u32::MAX as f32 - 0.5)
            });
            let (mut left, mut right) = (block.map(|x| x * gain), block.map(|x| x * gain));
            matcher.before(playing, &block, &block);
            matcher.after(&mut left, &mut right);
            last = if block[511] == 0.0 { gain } else { left[511] / block[511] };
        }
        last
    }

    #[test]
    fn the_louder_side_comes_down_to_the_other_however_hard_each_is_played() {
        let mut matcher = Matcher::new(48_000.0);
        assert_eq!(play(&mut matcher, Some((0, 0)), 0.5, 2.0), 2.0, "nothing to compare with yet");
        assert_eq!(play(&mut matcher, Some((0, 1)), 0.1, 0.5), 0.5, "the quieter one stays");
        let louder = play(&mut matcher, Some((0, 0)), 0.3, 2.0);
        assert!((louder - 0.5).abs() < 0.01, "{louder}");
        // A pause changes nothing, and neither side does once the comparison is over.
        play(&mut matcher, Some((0, 0)), 0.0, 2.0);
        let louder = play(&mut matcher, Some((0, 0)), 0.3, 2.0);
        assert!((louder - 0.5).abs() < 0.01, "{louder}");
        assert!((play(&mut matcher, None, 0.3, 2.0) - 2.0).abs() < 1e-4);
        let alone = play(&mut matcher, Some((1, 0)), 0.3, 2.0);
        assert!((alone - 2.0).abs() < 1e-3, "another layer starts over, not at {alone}");
    }
}
