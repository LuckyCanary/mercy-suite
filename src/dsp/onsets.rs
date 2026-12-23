use super::keep;

/// A new note is a jump of this much (6 dB) above the recent level.
const ONSET_JUMP: f32 = 2.0;
/// Notes closer together than this count as one, so a pick's scrape doesn't start another.
const HOLD_SECONDS: f32 = 0.05;

/// Finds where notes start, in the sound as played.
pub struct Onsets {
    fast: f32,
    slow: f32,
    fast_attack: f32,
    fast_release: f32,
    slow_keep: f32,
    longest_hold: usize,
    hold: usize,
}

impl Onsets {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            fast: 0.0,
            slow: 0.0,
            fast_attack: keep(sample_rate, 0.5),
            fast_release: keep(sample_rate, 15.0),
            slow_keep: keep(sample_rate, 40.0),
            longest_hold: (HOLD_SECONDS * sample_rate) as usize,
            hold: 0,
        }
    }

    /// Whether a note louder than the threshold starts with this sample, of which only the
    /// magnitude is given.
    pub fn hear(&mut self, level: f32, threshold: f32) -> bool {
        let fast_keep = if level > self.fast { self.fast_attack } else { self.fast_release };
        self.fast = level + fast_keep * (self.fast - level);
        self.slow = self.fast + self.slow_keep * (self.slow - self.fast);

        self.hold = self.hold.saturating_sub(1);
        let starts = self.hold == 0 && self.fast > threshold && self.fast > ONSET_JUMP * self.slow;
        if starts {
            self.hold = self.longest_hold;
        }
        starts
    }

    /// How loud it is now. The slow level bridges the dips between the peaks of a low note.
    pub fn level(&self) -> f32 {
        self.fast.max(self.slow)
    }

    pub fn reset(&mut self) {
        self.fast = 0.0;
        self.slow = 0.0;
        self.hold = 0;
    }
}
