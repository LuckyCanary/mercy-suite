use super::delay_line::DelayLine;
use super::layer::Heard;
use super::slot::Effect;
use super::{BLOCK, Frame, db_to_gain, keep};

/// A new note is a jump of this much (6 dB) above the recent level.
const ONSET_JUMP: f32 = 2.0;
/// Notes closer together than this count as one, so a pick's scrape doesn't restart the swell.
const HOLD_SECONDS: f32 = 0.05;
/// The sound is delayed this much behind what the swell listens to, so the last note has faded
/// out before the next pick arrives. Cutting it any faster clicks.
const LOOKAHEAD_SECONDS: f32 = 0.005;
/// How quickly the last note fades before the next one swells in. Within the lookahead.
const DROP_SECONDS: f32 = 0.004;
/// Sound this far (6 dB) under the threshold is noise between notes, and fades out.
const CLOSE_BELOW: f32 = 0.5;
/// How quickly the noise between notes fades out.
const CLOSE_SECONDS: f32 = 0.15;

/// How many samples the swell delays the sound by.
pub fn lookahead(sample_rate: f32) -> usize {
    (LOOKAHEAD_SECONDS * sample_rate) as usize
}

pub struct SwellSettings {
    pub threshold_db: f32,
    pub attack_ms: f32,
}

/// Fades every new note in from silence, like a volume pedal rolled up after each pick, which
/// takes away the pluck and leaves a bowed or synth-like swell. Between notes it stays shut, so
/// string and pick noise raised by the effects before it isn't heard.
pub struct Swell {
    sample_rate: f32,
    fast: f32,
    slow: f32,
    fast_attack: f32,
    fast_release: f32,
    slow_keep: f32,
    /// From 0 to 1 over a note's swell.
    progress: f32,
    dropping: bool,
    hold: usize,
    /// The level of the sound as played, for the frames about to be processed, `lookahead`
    /// samples ahead of them.
    played: [f32; BLOCK],
    lookahead: usize,
    /// The sound waiting for its lookahead to pass.
    waiting: [DelayLine; 2],
}

impl Swell {
    pub fn new(sample_rate: f32) -> Self {
        let lookahead = lookahead(sample_rate);
        Self {
            sample_rate,
            fast: 0.0,
            slow: 0.0,
            fast_attack: keep(sample_rate, 0.5),
            fast_release: keep(sample_rate, 15.0),
            slow_keep: keep(sample_rate, 40.0),
            progress: 0.0,
            dropping: false,
            hold: 0,
            played: [0.0; BLOCK],
            lookahead,
            waiting: std::array::from_fn(|_| DelayLine::new(lookahead)),
        }
    }
}

impl Effect for Swell {
    type Settings = SwellSettings;
    const REPEATS: bool = true;

    fn process(&mut self, settings: &SwellSettings, frames: &mut [Frame]) {
        let threshold = db_to_gain(settings.threshold_db);
        let rise = 1000.0 / (settings.attack_ms * self.sample_rate);
        let drop = 1.0 / (DROP_SECONDS * self.sample_rate);
        let close = 1.0 / (CLOSE_SECONDS * self.sample_rate);
        for (frame, &level) in frames.iter_mut().zip(&self.played) {
            let fast_keep = if level > self.fast { self.fast_attack } else { self.fast_release };
            self.fast = level + fast_keep * (self.fast - level);
            self.slow = self.fast + self.slow_keep * (self.slow - self.fast);

            self.hold = self.hold.saturating_sub(1);
            if self.hold == 0 && self.fast > threshold && self.fast > ONSET_JUMP * self.slow {
                self.dropping = true;
                self.hold = (HOLD_SECONDS * self.sample_rate) as usize;
            }
            if self.dropping {
                self.progress -= drop;
                if self.progress <= 0.0 {
                    self.progress = 0.0;
                    self.dropping = false;
                }
            } else if self.fast.max(self.slow) < CLOSE_BELOW * threshold {
                // The slow level bridges the dips between the peaks of a low note.
                self.progress = (self.progress - close).max(0.0);
            } else {
                self.progress = (self.progress + rise).min(1.0);
            }
            // Squared, the swell starts gently, as a pedal sounds.
            let gain = self.progress * self.progress;
            for (sample, line) in frame.iter_mut().zip(&mut self.waiting) {
                line.push(*sample);
                *sample = line.read(self.lookahead) * gain;
            }
        }
    }

    fn reset(&mut self) {
        self.fast = 0.0;
        self.slow = 0.0;
        self.progress = 0.0;
        self.dropping = false;
        self.hold = 0;
        for line in &mut self.waiting {
            line.clear();
        }
    }

    fn latency(&self, _settings: &SwellSettings) -> usize {
        self.lookahead
    }

    fn longest_latency(&self) -> usize {
        self.lookahead
    }

    /// Notes are found in the sound as played, before other effects even out its level.
    fn listen(&mut self, heard: &Heard, late: usize, count: usize) {
        self.played = heard.played.latest(late, count).map(f32::abs);
    }
}
