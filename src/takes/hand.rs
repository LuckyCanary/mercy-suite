//! What is hard for the hand on the neck, for tabs that should be easy to play in one part of it.
//!
//! The numbers are learned from the same tabs and players as those of [`super::tab`], but with the
//! part of the neck given for each piece. For others, and told the part of the neck, they put 85%
//! of the notes of tabs, 85% of solos and 94% of chords on the string they were written or played
//! on. Without it they guess worse than the rules in `tab`, which have to find it by themselves.

/// How strongly the hand is drawn to the part of the neck that was asked for.
const PULL: f64 = 0.2;
/// After this long, in seconds, the hand has had time to go anywhere.
const PAUSE: f64 = 0.6;
/// Notes closer than this, in seconds, are fast for one finger.
const FAST: f64 = 0.2;

/// A note or chord with the first finger at a fret, which may be over an open string. Its places are
/// the string, from the lowest, and the fret.
#[derive(Clone, Copy)]
pub struct Grip<'a> {
    pub places: &'a [Option<(usize, i32)>],
    pub hand: i32,
}

/// Where a fret is, in decimetres from the nut: they are wider at the low end.
fn along(fret: i32) -> f64 {
    6.5 * (1.0 - (-f64::from(fret) / 12.0).exp2())
}

fn between(a: i32, b: i32) -> f64 {
    (along(a) - along(b)).abs()
}

impl Grip<'_> {
    fn each(&self) -> impl Iterator<Item = (usize, i32)> {
        self.places.iter().flatten().copied()
    }

    /// The place of a single note.
    fn single(&self) -> Option<(usize, i32)> {
        let mut each = self.each();
        each.next().filter(|_| each.next().is_none())
    }

    fn is_open(&self) -> bool {
        self.each().all(|(_, fret)| fret == 0)
    }

    /// The finger on a fret, from zero. The last one reaches a fret further.
    fn finger(&self, fret: i32) -> i32 {
        (fret - self.hand).min(3)
    }

    /// How hard it is to hold, with the first finger wanted near a fret, on so many strings.
    pub fn cost(&self, near: i32, strings: usize) -> f64 {
        const BY_STRING: [f64; 6] = [0.062, 0.006, -0.022, -0.004, -0.044, -0.014];
        let each = self.each().map(|(string, fret)| {
            let usual = match fret {
                0 if self.hand > 4 => 0.247,
                0 => -0.042,
                1..=4 => -0.118,
                5..=7 => -0.099,
                8..=9 => -0.097,
                10..=12 => -0.035,
                13..=15 => 0.003,
                16..=19 => 0.078,
                _ => 0.215,
            };
            let width = between(fret, self.hand);
            let stretch = match fret - self.hand {
                _ if fret == 0 => 0.0,
                1 => 0.046,
                2 => 0.024,
                3 => 0.229 + 0.092 * width,
                4 => 0.373 + 0.268 * width,
                _ => 0.0,
            };
            usual + stretch + BY_STRING[(strings - 1 - string).min(5)]
        });
        let strings = || self.each().map(|(string, _)| string);
        // Strings in between have to be muted.
        let skipped: usize = strings().zip(strings().skip(1)).map(|(a, b)| b - a - 1).sum();
        // One finger can hold the lowest fret on several strings, the others take one each.
        let fingers = self.each().filter(|(_, fret)| *fret > self.hand).count()
            + usize::from(self.each().any(|(_, fret)| fret == self.hand));
        let part = if self.is_open() { 0.086 } else { PULL * between(self.hand, near) };
        each.sum::<f64>() + 0.408 * skipped as f64 + 0.166 * fingers.saturating_sub(4) as f64
            - 0.0098 * f64::from(self.hand)
            + 0.021 * along(self.hand)
            + part
    }

    /// How hard it is to go on to another one, so many seconds later.
    pub fn change(&self, next: &Self, seconds: f64) -> f64 {
        let first = |grip: &Self| grip.each().next().map_or(0, |(string, _)| string);
        let across = first(self).abs_diff(first(next));
        let mut cost = 0.182 * across as f64 - 0.038 * across.saturating_sub(1) as f64;
        let singles = self.single().zip(next.single());
        if let Some((a, b)) = singles
            && a.0 == b.0
            && a.1 != b.1
        {
            cost += 0.050 + if (a.1 - b.1).abs() > 4 { 0.040 } else { 0.0 };
        }
        let fretted = singles.filter(|(a, b)| a.1 > 0 && b.1 > 0);
        let is_same_finger = fretted.is_some_and(|(a, b)| self.finger(a.1) == next.finger(b.1));
        if self.hand == next.hand {
            if is_same_finger && self.places != next.places {
                cost += -0.042 + 0.020 * f64::from(u8::from(across > 1));
                cost += if seconds < FAST { 0.189 } else { 0.0 };
            }
            return cost;
        }
        let far = between(self.hand, next.hand);
        cost += 0.451 + 0.291 * far + 0.007 * far / seconds.clamp(0.08, 1.0);
        // The hand moves while an open string sounds, or in a pause.
        if self.is_open() || seconds > PAUSE {
            cost -= 0.226;
        }
        // A finger that stays on its string leads the way.
        if fretted.is_some_and(|(a, b)| a.0 == b.0 && a.1 - self.hand == b.1 - next.hand) {
            cost -= 0.047;
        }
        cost
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// From one note to the next: the string, the fret and where the first finger is.
    fn go(from: (usize, i32, i32), to: (usize, i32, i32), seconds: f64) -> f64 {
        let (a, b) = ([Some((from.0, from.1))], [Some((to.0, to.1))]);
        let (from, to) = (Grip { places: &a, hand: from.2 }, Grip { places: &b, hand: to.2 });
        from.change(&to, seconds)
    }

    #[test]
    fn hard_things_cost_more() {
        let hold = |fret, hand| Grip { places: &[Some((2, fret))], hand }.cost(5, 6);
        assert!(hold(5, 1) > hold(5, 5), "the last finger stretched is worse than the first");
        let wide = |hand| hold(hand + 4, hand) - hold(hand + 4, hand + 4);
        assert!(wide(1) > wide(5), "a stretch is wider at the low end");
        let shift = |fret, seconds| go((2, fret, 5), (3, 9, 9), seconds);
        assert!(shift(5, 0.1) > shift(5, 0.8), "there is time in a pause");
        assert!(shift(5, 0.3) > shift(0, 0.3), "an open string sounds meanwhile");
        assert!(shift(5, 0.3) > go((2, 5, 5), (3, 6, 5), 0.3), "staying is easier");
        let jump = |seconds| go((2, 5, 5), (3, 5, 5), seconds);
        assert!(jump(0.1) > jump(0.5), "one finger has to jump");
    }
}
