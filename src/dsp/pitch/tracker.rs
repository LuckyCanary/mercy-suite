/// The rate the tracker listens at. Guitar and bass fundamentals sit far below its Nyquist.
const LISTEN_RATE: f32 = 12_000.0;
/// The lowest note it follows, a little under a five-string bass's low B.
pub const LOWEST_HZ: f32 = 28.0;
const HIGHEST_HZ: f32 = 1_600.0;
/// How much sound one estimate compares.
const WINDOW_SECONDS: f32 = 0.02;
const INTERVAL_SECONDS: f32 = 0.008;
/// How unlike itself a wave may be a period later and still count as a note (YIN's threshold).
const APERIODICITY: f32 = 0.2;
/// Quieter sound (-80 dB) is left without a period. Notes fading out are still followed far
/// below where they started.
const QUIETEST_POWER: f32 = 1e-8;

/// Finds the period of the note playing with the YIN method, so the shifter can splice whole
/// waves. Chords and noise have none.
pub struct Tracker {
    factor: usize,
    /// Averages `factor` samples before keeping one, which also removes what would alias.
    sum: f32,
    count: usize,
    smoothed: f32,
    smoothing: f32,
    history: Vec<f32>,
    newest: usize,
    /// The history oldest first, so the comparisons run straight through memory.
    ordered: Vec<f32>,
    window: usize,
    shortest_lag: usize,
    longest_lag: usize,
    interval: usize,
    since: usize,
    difference: Vec<f32>,
    period: Option<f32>,
}

impl Tracker {
    pub fn new(sample_rate: f32) -> Self {
        let factor = ((sample_rate / LISTEN_RATE).round() as usize).max(1);
        let rate = sample_rate / factor as f32;
        let window = (WINDOW_SECONDS * rate) as usize;
        let longest_lag = (rate / LOWEST_HZ).ceil() as usize;
        Self {
            factor,
            sum: 0.0,
            count: 0,
            smoothed: 0.0,
            smoothing: (-std::f32::consts::TAU * 2_000.0 / sample_rate).exp(),
            history: vec![0.0; window + longest_lag + 1],
            ordered: vec![0.0; window + longest_lag + 1],
            newest: 0,
            window,
            shortest_lag: ((rate / HIGHEST_HZ) as usize).max(2),
            longest_lag,
            interval: ((INTERVAL_SECONDS * rate) as usize).max(1),
            since: 0,
            difference: vec![0.0; longest_lag + 2],
            period: None,
        }
    }

    /// In samples at the full rate, while a single note plays.
    pub fn period(&self) -> Option<f32> {
        self.period
    }

    pub fn push(&mut self, sample: f32) {
        self.smoothed = sample + self.smoothing * (self.smoothed - sample);
        self.sum += self.smoothed;
        self.count += 1;
        if self.count < self.factor {
            return;
        }
        self.newest = (self.newest + 1) % self.history.len();
        self.history[self.newest] = self.sum / self.factor as f32;
        self.sum = 0.0;
        self.count = 0;
        self.since += 1;
        if self.since >= self.interval {
            self.since = 0;
            self.period = self.estimate().map(|lag| lag * self.factor as f32);
        }
    }

    pub fn reset(&mut self) {
        self.history.fill(0.0);
        self.sum = 0.0;
        self.count = 0;
        self.smoothed = 0.0;
        self.since = 0;
        self.period = None;
    }

    /// The period in kept samples, between whole lags.
    fn estimate(&mut self) -> Option<f32> {
        let (newer, older) = self.history.split_at(self.newest + 1);
        self.ordered[..older.len()].copy_from_slice(older);
        self.ordered[older.len()..].copy_from_slice(newer);
        let x = &self.ordered;
        let first = &x[..self.window];
        let power = first.iter().map(|x| x * x).sum::<f32>() / self.window as f32;
        if power < QUIETEST_POWER {
            return None;
        }

        // How much the sound differs from itself `lag` samples later, relative to the average
        // difference at shorter lags.
        let mut total = 0.0;
        self.difference[0] = 1.0;
        for lag in 1..=self.longest_lag + 1 {
            let later = &x[lag..lag + self.window];
            let difference: f32 = first.iter().zip(later).map(|(a, b)| (a - b) * (a - b)).sum();
            total += difference;
            self.difference[lag] = if total > 0.0 { difference * lag as f32 / total } else { 1.0 };
        }

        let mut lag = self.shortest_lag;
        while lag < self.longest_lag {
            if self.difference[lag] < APERIODICITY {
                while lag < self.longest_lag && self.difference[lag + 1] < self.difference[lag] {
                    lag += 1;
                }
                let (before, here, after) =
                    (self.difference[lag - 1], self.difference[lag], self.difference[lag + 1]);
                let bend = before - 2.0 * here + after;
                let offset = if bend > 0.0 { 0.5 * (before - after) / bend } else { 0.0 };
                return Some(lag as f32 + offset.clamp(-0.5, 0.5));
            }
            lag += 1;
        }
        None
    }
}
