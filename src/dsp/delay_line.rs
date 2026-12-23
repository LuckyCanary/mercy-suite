use super::{BLOCK, lerp};

/// A delay buffer. A delay of 0 is the sample pushed last.
pub struct DelayLine {
    samples: Vec<f32>,
    newest: usize,
    /// Samples pushed since the last clear. Reads beyond it are silent, which makes clearing free.
    filled: usize,
}

impl DelayLine {
    pub fn new(max_delay: usize) -> Self {
        // Interpolation looks two samples past the delay it is asked for.
        let length = (max_delay + 4).next_power_of_two();
        Self { samples: vec![0.0; length], newest: 0, filled: 0 }
    }

    pub fn push(&mut self, sample: f32) {
        self.newest = (self.newest + 1) & (self.samples.len() - 1);
        self.samples[self.newest] = sample;
        self.filled = (self.filled + 1).min(self.samples.len());
    }

    pub fn read(&self, delay: usize) -> f32 {
        if delay >= self.filled {
            return 0.0;
        }
        self.samples[self.newest.wrapping_sub(delay) & (self.samples.len() - 1)]
    }

    /// Cubic interpolation between samples. The delay must be at least 1.
    pub fn read_between(&self, delay: f32) -> f32 {
        let whole = delay as usize;
        let t = delay - whole as f32;
        let b = self.read(whole);
        if t == 0.0 {
            return b;
        }
        let a = self.read(whole - 1);
        let c = self.read(whole + 1);
        let d = self.read(whole + 2);
        let slope_b = 0.5 * (c - a);
        let slope_c = 0.5 * (d - b);
        let bend = b - c;
        let cubic = slope_b + slope_c + 2.0 * bend;
        let square = -3.0 * bend - 2.0 * slope_b - slope_c;
        ((cubic * t + square) * t + slope_b) * t + b
    }

    /// The last `count` samples pushed, or as many from `late` samples before.
    pub fn latest(&self, late: usize, count: usize) -> [f32; BLOCK] {
        let mut samples = [0.0; BLOCK];
        for (index, sample) in samples[..count].iter_mut().enumerate() {
            *sample = self.read(late + count - 1 - index);
        }
        samples
    }

    /// Goes on in a line at least as long without losing any sound, and leaves the old one there.
    pub fn move_into(&mut self, longer: &mut Self) {
        let length = self.samples.len();
        let (recent, oldest) = self.samples.split_at(self.newest + 1);
        longer.samples[..oldest.len()].copy_from_slice(oldest);
        longer.samples[oldest.len()..length].copy_from_slice(recent);
        longer.newest = length - 1;
        longer.filled = self.filled;
        std::mem::swap(self, longer);
    }

    pub fn clear(&mut self) {
        self.filled = 0;
    }
}

/// Reads a delay time that can change without bending the pitch, by fading to the new time.
pub struct Tap {
    from: usize,
    to: usize,
    fade: f32,
    step: f32,
    primed: bool,
}

impl Tap {
    pub fn new(sample_rate: f32) -> Self {
        Self { from: 0, to: 0, fade: 1.0, step: 1000.0 / (50.0 * sample_rate), primed: false }
    }

    /// Call once per frame. While a fade is running, a newer time waits for it to finish.
    pub fn advance(&mut self, delay: usize) {
        if !self.primed {
            self.to = delay;
            self.fade = 1.0;
            self.primed = true;
        }
        if self.fade < 1.0 {
            self.fade = (self.fade + self.step).min(1.0);
        } else if self.to != delay {
            self.from = self.to;
            self.to = delay;
            self.fade = 0.0;
        }
    }

    pub fn read(&self, line: &DelayLine) -> f32 {
        self.read_further(line, 0.0)
    }

    /// Reads `extra` samples further back, between samples when that is not a whole number.
    pub fn read_further(&self, line: &DelayLine, extra: f32) -> f32 {
        let at = |delay: usize| {
            if extra > 0.0 {
                line.read_between((delay as f32 + extra).max(1.0))
            } else {
                line.read(delay)
            }
        };
        let new = at(self.to);
        if self.fade >= 1.0 { new } else { lerp(at(self.from), new, self.fade) }
    }

    pub fn reset(&mut self) {
        self.primed = false;
    }
}
