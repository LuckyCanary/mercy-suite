use super::pitch::tracker::{LOWEST_HZ, Tracker};

/// How much sound the full-rate comparison takes.
const WINDOW_SECONDS: f32 = 0.03;
/// How far from the tracker's period the comparison looks, a little over a quarter tone.
const SEARCH: f32 = 0.02;

/// Follows the note coming in, before any effect, for the tuner in the window. The tracker
/// listens at a low rate, which leaves high notes a cent or so out, so its period is only the
/// starting point for a closer look at the full rate.
pub struct Tuner {
    tracker: Tracker,
    sample_rate: f32,
    history: Vec<f32>,
    newest: usize,
    /// The history oldest first.
    ordered: Vec<f32>,
    window: usize,
}

impl Tuner {
    pub fn new(sample_rate: f32) -> Self {
        let window = (WINDOW_SECONDS * sample_rate) as usize;
        let longest_lag = (sample_rate / LOWEST_HZ * (1.0 + SEARCH)) as usize + 2;
        Self {
            tracker: Tracker::new(sample_rate),
            sample_rate,
            history: vec![0.0; window + longest_lag],
            newest: 0,
            ordered: vec![0.0; window + longest_lag],
            window,
        }
    }

    /// The frequency of the note at the end of the sound, while a single note plays.
    pub fn listen(&mut self, left: &[f32], right: &[f32]) -> Option<f32> {
        for (left, right) in left.iter().zip(right) {
            let sample = 0.5 * (left + right);
            self.tracker.push(sample);
            self.newest = (self.newest + 1) % self.history.len();
            self.history[self.newest] = sample;
        }
        let period = self.tracker.period()?;
        Some(self.sample_rate / self.refine(period))
    }

    pub fn reset(&mut self) {
        self.tracker.reset();
        self.history.fill(0.0);
    }

    /// The lag near `period` at which the latest sound best repeats what came before.
    fn refine(&mut self, period: f32) -> f32 {
        let (newer, older) = self.history.split_at(self.newest + 1);
        self.ordered[..older.len()].copy_from_slice(older);
        self.ordered[older.len()..].copy_from_slice(newer);
        let x = &self.ordered;
        let end = x.len();
        let latest = &x[end - self.window..];
        let difference = |lag: usize| -> f32 {
            let earlier = &x[end - self.window - lag..end - lag];
            latest.iter().zip(earlier).map(|(a, b)| (a - b) * (a - b)).sum()
        };

        let longest = end - self.window - 1;
        let first = ((period * (1.0 - SEARCH)) as usize).max(2);
        let last = ((period * (1.0 + SEARCH)).ceil() as usize).min(longest - 1);
        let Some(best) = (first..=last).min_by(|a, b| difference(*a).total_cmp(&difference(*b)))
        else {
            return period;
        };
        let (before, here, after) = (difference(best - 1), difference(best), difference(best + 1));
        let bend = before - 2.0 * here + after;
        let offset = if bend > 0.0 { 0.5 * (before - after) / bend } else { 0.0 };
        best as f32 + offset.clamp(-0.5, 0.5)
    }
}
