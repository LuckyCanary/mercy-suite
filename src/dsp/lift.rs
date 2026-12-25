//! Raises notes that are played softly, and leaves those that are played hard.

use super::onsets::Onsets;
use super::{Frame, db_to_gain, gain_to_db, keep};

/// Notes picked at this peak or harder stay as they are, those at the other or softer get all of
/// it. Set gain by playing puts the hardest picking at -12 dB.
const HARD_DB: f32 = -14.0;
const SOFT_DB: f32 = -32.0;
/// Hum and hiss are below the first of these, and get nothing. From the second on up it is playing.
const NOISE_DB: f32 = -60.0;
const PLAYING_DB: f32 = -48.0;
/// A pick is as loud as it gets within this.
const PICK_SECONDS: f32 = 0.03;
/// How fast a note counts as softer while it rings, in dB per second. Strings fade faster, so a
/// hard note still fades out instead of swelling.
const FADE_DB: f32 = 5.0;
/// A sound that falls by [`CUT`] below what fades this fast was stopped by the hand. What comes next
/// is judged by itself, even if it is too soft to stand out as a pick.
const CUT_FADE_DB: f32 = 40.0;
const CUT: f32 = 0.5;
const GLIDE_MS: f32 = 5.0;
/// How fast the lift comes back without a pick to hide it, in dB per second.
const RISE_DB: f32 = 150.0;

pub struct Lift {
    onsets: Onsets,
    /// How hard the note that sounds was picked, less with time.
    picked: f32,
    /// Samples until the pick is over.
    pick: usize,
    longest_pick: usize,
    fade: f32,
    /// The level, but falling no faster than a string fades.
    ringing: f32,
    ringing_fade: f32,
    /// How much of the lift the note gets, from 0 to 1, and how much more after another sample.
    share: f32,
    rise: f32,
    glide: f32,
    gain: f32,
}

impl Lift {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            onsets: Onsets::new(sample_rate),
            picked: 0.0,
            pick: 0,
            longest_pick: (PICK_SECONDS * sample_rate) as usize,
            fade: db_to_gain(-FADE_DB / sample_rate),
            ringing: 0.0,
            ringing_fade: db_to_gain(-CUT_FADE_DB / sample_rate),
            share: 0.0,
            rise: RISE_DB / sample_rate,
            glide: keep(sample_rate, GLIDE_MS),
            gain: 1.0,
        }
    }

    /// The gain for each frame of a block, by the sound as it is before anything changes it.
    pub fn hear(&mut self, most_db: f32, frames: &[Frame], gains: &mut [f32]) {
        for frame in frames {
            let size = frame[0].abs().max(frame[1].abs());
            if self.onsets.hear(size, db_to_gain(NOISE_DB)) {
                (self.picked, self.pick) = (size, self.longest_pick);
            }
            if self.pick > 0 {
                self.pick -= 1;
            } else {
                self.picked *= self.fade;
            }
            let level = self.onsets.level();
            self.ringing = level.max(self.ringing * self.ringing_fade);
            if level < CUT * self.ringing {
                (self.picked, self.ringing) = (level, level);
            }
            self.picked = self.picked.max(size);
        }
        let between = |db: f32, from: f32, to: f32| ((db - from) / (to - from)).clamp(0.0, 1.0);
        let share = between(gain_to_db(self.picked), HARD_DB, SOFT_DB);
        let risen = self.share + self.rise * frames.len() as f32 / most_db.max(1.0);
        self.share = if self.pick > 0 { share } else { share.min(risen) };
        let is_playing = between(gain_to_db(self.onsets.level()), NOISE_DB, PLAYING_DB);
        let wanted = db_to_gain(most_db * self.share * is_playing);
        for gain in gains {
            self.gain = wanted + self.glide * (self.gain - wanted);
            *gain = self.gain;
        }
    }

    pub fn reset(&mut self) {
        self.onsets.reset();
        (self.picked, self.pick, self.ringing) = (0.0, 0, 0.0);
        (self.share, self.gain) = (0.0, 1.0);
    }
}
