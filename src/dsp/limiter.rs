use std::collections::VecDeque;
use std::f32::consts::PI;

use super::delay_line::DelayLine;
use super::slot::Fader;
use super::smooth::Smooth;
use super::{Frame, db_to_gain, gain_to_db, keep, lerp};

const LOOKAHEAD_SECONDS: f32 = 0.0015;
/// The wave between two samples is worked out from this many samples on either side.
const REACH: usize = 12;
/// How many points between two samples, for four times the rate.
const BETWEEN: usize = 3;
/// How sharply the filter that finds them fades towards its ends.
const TAPER: f32 = 5.0;

#[derive(Clone)]
pub struct LimiterSettings {
    pub gain_db: f32,
    pub ceiling_db: f32,
    pub release_ms: f32,
    /// Also keeps the wave between the samples under the ceiling, which a converter or a lossy
    /// format brings out.
    pub true_peak: bool,
}

/// Finds the wave between samples. The filter is symmetric around each point, so unlike the one
/// for oversampling it doesn't shift phases, which would move the peaks.
struct Interpolator([[f32; 2 * REACH]; BETWEEN]);

impl Interpolator {
    fn new() -> Self {
        Self(std::array::from_fn(|point| {
            let offset = REACH as f32 - (point + 1) as f32 / (BETWEEN + 1) as f32;
            let taps: [f32; 2 * REACH] = std::array::from_fn(|delay| {
                let distance = delay as f32 - offset;
                let share = distance / REACH as f32;
                let window = bessel(TAPER * (1.0 - share * share).max(0.0).sqrt());
                window * (PI * distance).sin() / (PI * distance)
            });
            let sum: f32 = taps.iter().sum();
            taps.map(|tap| tap / sum)
        }))
    }

    /// The loudest point between the two samples [`REACH`] and one fewer ago.
    fn peak(&self, line: &DelayLine) -> f32 {
        let recent: [f32; 2 * REACH] = std::array::from_fn(|delay| line.read(delay));
        self.0.iter().fold(0.0, |most, taps| {
            let point: f32 = taps.iter().zip(&recent).map(|(tap, sample)| tap * sample).sum();
            most.max(point.abs())
        })
    }
}

/// The modified Bessel function of order 0, which shapes the Kaiser window.
fn bessel(x: f32) -> f32 {
    let mut term = 1.0;
    let terms = (1..20).map(|n| {
        term *= (0.5 * x / n as f32).powi(2);
        term
    });
    1.0 + terms.sum::<f32>()
}

/// Turns peaks down before they arrive. It delays the sound by [`latency`](Self::latency) even
/// while it is off: a latency that changes makes the host's timing jump.
pub struct Limiter {
    sample_rate: f32,
    window: usize,
    gain: Smooth,
    ceiling: Smooth,
    fader: Fader,
    lines: [DelayLine; 2],
    /// The gain and the ceiling each delayed frame was measured with. With newer ones the
    /// reduction would no longer fit it, and moving either would clip.
    measured: [DelayLine; 2],
    /// The lowest gains of the last `window` frames, rising, each with its frame number.
    lowest: VecDeque<(u64, f32)>,
    frame: u64,
    envelope: f32,
    /// The last `window` envelope values. Their average is the gain that gets applied.
    recent: Vec<f32>,
    recent_sum: f64,
    interpolator: Interpolator,
    true_peak: Fader,
    /// The sum of all but the oldest [`REACH`] of `recent`, while true peaks count. They are found
    /// that much later than those of samples, so the gain has to come down in less time.
    late_sum: f64,
    /// Deepest gain reduction in the last run of frames, for the meter.
    pub peak_reduction_db: f32,
}

impl Limiter {
    pub fn new(sample_rate: f32) -> Self {
        let window = (LOOKAHEAD_SECONDS * sample_rate).ceil() as usize + 1;
        Self {
            sample_rate,
            window,
            gain: Smooth::new(sample_rate, 20.0),
            ceiling: Smooth::new(sample_rate, 20.0),
            fader: Fader::new(sample_rate),
            lines: std::array::from_fn(|_| DelayLine::new(window)),
            measured: std::array::from_fn(|_| DelayLine::new(window)),
            lowest: VecDeque::with_capacity(window + 1),
            frame: 0,
            envelope: 1.0,
            recent: vec![1.0; window],
            recent_sum: window as f64,
            interpolator: Interpolator::new(),
            true_peak: Fader::new(sample_rate),
            late_sum: 0.0,
            peak_reduction_db: 0.0,
        }
    }

    pub fn latency(&self) -> usize {
        self.window - 1
    }

    pub fn process(&mut self, on: bool, settings: &LimiterSettings, frames: &mut [Frame]) {
        self.fader.set(on);
        self.gain.set(db_to_gain(settings.gain_db));
        self.ceiling.set(db_to_gain(settings.ceiling_db));
        let release = keep(self.sample_rate, settings.release_ms);
        let mut lowest_gain = 1.0f32;
        let was_off = self.true_peak.is_off();
        self.true_peak.set(on && settings.true_peak);
        let true_peak = !self.true_peak.is_off();
        if true_peak && was_off {
            self.late_sum = (0..self.late_window()).map(|age| self.envelope_before(age)).sum();
        }

        for frame in frames {
            for (sample, line) in frame.iter().zip(&mut self.lines) {
                line.push(*sample);
            }
            let gain = self.gain.next();
            let ceiling = self.ceiling.next();
            for (line, value) in self.measured.iter_mut().zip([gain, ceiling]) {
                line.push(value);
            }
            let mut peak = gain * frame[0].abs().max(frame[1].abs());
            if true_peak {
                let between = self.lines.each_ref().map(|line| self.interpolator.peak(line));
                peak = peak.max(gain * between[0].max(between[1]));
            }
            let mut reduction = self.next_reduction(ceiling / peak.max(ceiling), release);
            if true_peak {
                let late = self.next_late_reduction();
                reduction = lerp(reduction, late, self.true_peak.next());
            }
            let amount = self.fader.next();
            lowest_gain = lowest_gain.min(lerp(1.0, reduction, amount));

            let [gain, ceiling] = self.measured.each_ref().map(|line| line.read(self.window - 1));
            for (sample, line) in frame.iter_mut().zip(&self.lines) {
                let dry = line.read(self.window - 1);
                // The clamp only catches rounding.
                let limited = (dry * gain * reduction).clamp(-ceiling, ceiling);
                *sample = lerp(dry, limited, amount);
            }
        }
        self.peak_reduction_db = -gain_to_db(lowest_gain);
    }

    /// Averaging over the lookahead window ramps the gain down smoothly, and since every averaged
    /// value already is low enough for the peak that is about to come out, so is the average.
    fn next_reduction(&mut self, wanted: f32, release: f32) -> f32 {
        self.frame += 1;
        while self.lowest.back().is_some_and(|(_, gain)| *gain >= wanted) {
            self.lowest.pop_back();
        }
        self.lowest.push_back((self.frame, wanted));
        if self.lowest[0].0 + self.window as u64 <= self.frame {
            self.lowest.pop_front();
        }
        let lowest = self.lowest[0].1;
        self.envelope = lowest.min(lowest + (self.envelope - lowest) * release);

        let slot = &mut self.recent[(self.frame % self.window as u64) as usize];
        self.recent_sum += f64::from(self.envelope) - f64::from(*slot);
        *slot = self.envelope;
        (self.recent_sum / self.window as f64) as f32
    }

    /// Over how many envelope values the gain is averaged when true peaks count.
    fn late_window(&self) -> usize {
        self.window.saturating_sub(REACH).max(1)
    }

    /// The envelope `age` frames ago, less than a window.
    fn envelope_before(&self, age: usize) -> f64 {
        let window = self.window as u64;
        f64::from(self.recent[((self.frame + window - age as u64) % window) as usize])
    }

    /// The gain with true peaks, after [`next_reduction`](Self::next_reduction). The envelope stays
    /// down for a whole window, so also the shorter average covers both samples around a peak.
    fn next_late_reduction(&mut self) -> f32 {
        let window = self.late_window();
        self.late_sum += self.envelope_before(0) - self.envelope_before(window);
        (self.late_sum / window as f64) as f32
    }

    pub fn reset(&mut self) {
        self.gain.reset();
        self.ceiling.reset();
        self.fader.reset();
        self.true_peak.reset();
        for line in self.lines.iter_mut().chain(&mut self.measured) {
            line.clear();
        }
        self.lowest.clear();
        self.envelope = 1.0;
        self.recent.fill(1.0);
        self.recent_sum = self.window as f64;
        self.peak_reduction_db = 0.0;
    }
}
