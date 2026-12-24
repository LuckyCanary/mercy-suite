/// The rate the tracker listens at. Guitar and bass fundamentals sit far below its Nyquist.
const LISTEN_RATE: f32 = 12_000.0;
/// The lowest note it follows, a little under a five-string bass's low B.
pub const LOWEST_HZ: f32 = 28.0;
const HIGHEST_HZ: f32 = 1_600.0;
/// How much sound one estimate compares.
const WINDOW_SECONDS: f32 = 0.02;
const INTERVAL_SECONDS: f32 = 0.008;
const PROMPT_INTERVAL_SECONDS: f32 = 0.004;
/// How unlike itself a wave may be a period later and still count as a note (YIN's threshold).
const APERIODICITY: f32 = 0.2;
/// Quieter sound (-80 dB) is left without a period. Notes fading out are still followed far
/// below where they started.
const QUIETEST_POWER: f32 = 1e-8;
/// A ringing note briefly looks unlike itself, at a pick or as strings beat, so its period is
/// kept through this many estimates (48 ms) without one while the sound is still loud enough.
const HOLD_ESTIMATES: usize = 6;
/// An estimate an octave or two from the note is far more often a harmonic or the wave's own
/// pattern repeating than a new note, so it takes this many in a row (24 ms) to move there.
const CONFIRM_ESTIMATES: usize = 3;
/// How close (in semitones) to a whole octave a jump must be to need confirming.
const OCTAVE_TOLERANCE: f32 = 0.8;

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
    /// The history in the order it is compared, so that runs straight through memory.
    ordered: Vec<f32>,
    /// Whether the newest sound is compared with what came before it, not the oldest with what
    /// came after.
    prompt: bool,
    /// Estimates that a note is kept without one, and that an octave takes to be believed.
    hold: usize,
    confirm: usize,
    window: usize,
    shortest_lag: usize,
    longest_lag: usize,
    interval: usize,
    since: usize,
    difference: Vec<f32>,
    period: Option<f32>,
    /// Whether the last estimate found the sound too quiet to have a period.
    quiet: bool,
    /// Estimates in a row without a period while a note is kept.
    missing: usize,
    /// An octave jump waiting to be confirmed, and how many estimates in a row agree with it.
    candidate: Option<f32>,
    agreeing: usize,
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
            prompt: false,
            hold: HOLD_ESTIMATES,
            confirm: CONFIRM_ESTIMATES,
            newest: 0,
            window,
            shortest_lag: ((rate / HIGHEST_HZ) as usize).max(2),
            longest_lag,
            interval: ((INTERVAL_SECONDS * rate) as usize).max(1),
            since: 0,
            difference: vec![0.0; longest_lag + 2],
            period: None,
            quiet: true,
            missing: 0,
            candidate: None,
            agreeing: 0,
        }
    }

    /// Follows a pitch that never stands still, as voices do: about 15 ms behind instead of 45.
    pub fn prompt(sample_rate: f32) -> Self {
        let tracker = Self::new(sample_rate);
        let rate = sample_rate / tracker.factor as f32;
        let faster = (INTERVAL_SECONDS / PROMPT_INTERVAL_SECONDS).round() as usize;
        Self {
            prompt: true,
            interval: ((PROMPT_INTERVAL_SECONDS * rate) as usize).max(1),
            hold: faster * HOLD_ESTIMATES,
            confirm: faster * CONFIRM_ESTIMATES,
            ..tracker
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
            let estimate = self.estimate().map(|lag| lag * self.factor as f32);
            self.period = self.steady(estimate);
        }
    }

    /// Keeps the note through brief doubt, and moves an octave only once sure.
    fn steady(&mut self, estimate: Option<f32>) -> Option<f32> {
        let Some(current) = self.period else {
            self.candidate = None;
            self.missing = 0;
            return estimate;
        };
        let Some(new) = estimate else {
            self.missing += 1;
            return (!self.quiet && self.missing <= self.hold).then_some(current);
        };
        self.missing = 0;
        let semitones = 12.0 * (current / new).log2().abs();
        let octaves = semitones / 12.0;
        if octaves.round() < 1.0 || (semitones - 12.0 * octaves.round()).abs() > OCTAVE_TOLERANCE {
            self.candidate = None;
            return Some(new);
        }
        let agrees = self
            .candidate
            .is_some_and(|candidate| 12.0 * (candidate / new).log2().abs() < OCTAVE_TOLERANCE);
        self.agreeing = if agrees { self.agreeing + 1 } else { 1 };
        self.candidate = Some(new);
        if self.agreeing >= self.confirm {
            self.candidate = None;
            Some(new)
        } else {
            Some(current)
        }
    }

    pub fn reset(&mut self) {
        self.history.fill(0.0);
        self.sum = 0.0;
        self.count = 0;
        self.smoothed = 0.0;
        self.since = 0;
        self.period = None;
        self.quiet = true;
        self.missing = 0;
        self.candidate = None;
    }

    /// The period in kept samples, between whole lags.
    fn estimate(&mut self) -> Option<f32> {
        let (newer, older) = self.history.split_at(self.newest + 1);
        self.ordered[..older.len()].copy_from_slice(older);
        self.ordered[older.len()..].copy_from_slice(newer);
        if self.prompt {
            self.ordered.reverse();
        }
        let x = &self.ordered;
        let first = &x[..self.window];
        let power = first.iter().map(|x| x * x).sum::<f32>() / self.window as f32;
        self.quiet = power < QUIETEST_POWER;
        if self.quiet {
            return None;
        }

        // How much the sound differs from itself `lag` samples later, relative to the average
        // difference at shorter lags. The period is at the bottom of the first deep dip, and
        // nothing beyond it needs working out.
        let mut total = 0.0;
        let mut dips = false;
        self.difference[0] = 1.0;
        for lag in 1..=self.longest_lag + 1 {
            let later = &x[lag..lag + self.window];
            let difference: f32 = first.iter().zip(later).map(|(a, b)| (a - b) * (a - b)).sum();
            total += difference;
            let after = if total > 0.0 { difference * lag as f32 / total } else { 1.0 };
            self.difference[lag] = after;
            let bottom = lag - 1;
            if bottom < self.shortest_lag {
                continue;
            }
            let here = self.difference[bottom];
            dips |= bottom < self.longest_lag && here < APERIODICITY;
            if dips && (bottom == self.longest_lag || after >= here) {
                let before = self.difference[bottom - 1];
                let bend = before - 2.0 * here + after;
                let offset = if bend > 0.0 { 0.5 * (before - after) / bend } else { 0.0 };
                return Some(bottom as f32 + offset.clamp(-0.5, 0.5));
            }
        }
        None
    }
}
