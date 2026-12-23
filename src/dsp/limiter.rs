use std::collections::VecDeque;

use super::delay_line::DelayLine;
use super::slot::Fader;
use super::smooth::Smooth;
use super::{Frame, db_to_gain, gain_to_db, keep, lerp};

const LOOKAHEAD_SECONDS: f32 = 0.0015;

#[derive(Clone)]
pub struct LimiterSettings {
    pub gain_db: f32,
    pub ceiling_db: f32,
    pub release_ms: f32,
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
    /// The lowest gains of the last `window` frames, rising, each with its frame number.
    lowest: VecDeque<(u64, f32)>,
    frame: u64,
    envelope: f32,
    /// The last `window` envelope values. Their average is the gain that gets applied.
    recent: Vec<f32>,
    recent_sum: f64,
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
            lowest: VecDeque::with_capacity(window + 1),
            frame: 0,
            envelope: 1.0,
            recent: vec![1.0; window],
            recent_sum: window as f64,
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

        for frame in frames {
            let gain = self.gain.next();
            let ceiling = self.ceiling.next();
            let peak = gain * frame[0].abs().max(frame[1].abs());
            let reduction = self.next_reduction(ceiling / peak.max(ceiling), release);
            let amount = self.fader.next();
            lowest_gain = lowest_gain.min(lerp(1.0, reduction, amount));

            for (sample, line) in frame.iter_mut().zip(&mut self.lines) {
                line.push(*sample);
                let dry = line.read(self.window - 1);
                // The clamp only catches rounding, and samples still under way when Gain or
                // Ceiling moves.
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

    pub fn reset(&mut self) {
        self.gain.reset();
        self.ceiling.reset();
        self.fader.reset();
        for line in &mut self.lines {
            line.clear();
        }
        self.lowest.clear();
        self.envelope = 1.0;
        self.recent.fill(1.0);
        self.recent_sum = self.window as f64;
        self.peak_reduction_db = 0.0;
    }
}
