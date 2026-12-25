use super::super::smooth::Smooth;
use super::super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::super::{Frame, keep};
use super::tracker::Tracker;

/// The input is narrowed to its fundamental before its crossings are counted, so higher
/// harmonics can't add crossings of their own: a steep low-pass this far above the note the
/// tracker hears. A bridge pickup's second harmonic is often louder than the note, and a fixed
/// filter would let it double the crossings.
const LISTEN_ABOVE: f32 = 1.3;
/// Where the filter sits before the first note is heard.
const LISTEN_HZ: f32 = 500.0;
const LISTEN_STAGES: usize = 3;
/// A crossing counts only once the wave has swung this share of its level past zero, so noise
/// near zero doesn't flip the divider back and forth.
const HYSTERESIS: f32 = 0.15;
const ENVELOPE_ATTACK_MS: f32 = 2.0;
const ENVELOPE_RELEASE_MS: f32 = 60.0;
/// Quieter than this (-70 dB) the octaves stay silent instead of buzzing on noise.
const FLOOR: f32 = 3e-4;

/// An analog octave divider: each wave of the note flips a switch, so the switch makes a square
/// an octave down, and a second switch flipped by the first makes one two octaves down. The
/// squares follow the note's level. Single notes only, as with the pedals it copies.
pub struct Divider {
    tracker: Tracker,
    /// Where the narrowing filter sits, in octaves above 1 Hz.
    listen_target: f32,
    listen_pitch: Smooth,
    listen: Glide,
    listen_filters: [Svf; LISTEN_STAGES],
    envelope: f32,
    attack: f32,
    release: f32,
    /// Whether the wave was last above or below zero, and the two dividers.
    above: bool,
    first_up: bool,
    second_up: bool,
    sample_rate: f32,
}

impl Divider {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            tracker: Tracker::new(sample_rate),
            listen_target: LISTEN_HZ.log2(),
            listen_pitch: Smooth::new(sample_rate, 10.0),
            listen: Glide::default(),
            listen_filters: Default::default(),
            envelope: 0.0,
            attack: keep(sample_rate, ENVELOPE_ATTACK_MS),
            release: keep(sample_rate, ENVELOPE_RELEASE_MS),
            above: false,
            first_up: false,
            second_up: false,
            sample_rate,
        }
    }

    /// Hears which note the next frames hold. They are to be [`process`](Self::process)ed after it.
    pub fn listen(&mut self, frames: &[Frame]) {
        for frame in frames.iter() {
            self.tracker.push(0.5 * (frame[0] + frame[1]));
        }
        // Chords and silence have no period; the filter stays where the last note put it.
        if let Some(period) = self.tracker.period() {
            self.listen_target = (LISTEN_ABOVE * self.sample_rate / period).log2();
        }
        self.listen_pitch.set(self.listen_target);
        let listen_hz = self.listen_pitch.advance(frames.len()).exp2().min(0.4 * self.sample_rate);
        let listen = Coefficients::low_pass(self.sample_rate, listen_hz, BUTTERWORTH_Q);
        self.listen.aim(listen, frames.len());
    }

    /// The squares one and two octaves below.
    pub fn process(&mut self, mono: f32) -> [f32; 2] {
        let listen = self.listen.next();
        let narrowed = self
            .listen_filters
            .iter_mut()
            .fold(mono, |sound, filter| filter.process(&listen, sound));
        let level = narrowed.abs();
        let keep = if level > self.envelope { self.attack } else { self.release };
        self.envelope = level + keep * (self.envelope - level);

        let margin = HYSTERESIS * self.envelope;
        if !self.above && narrowed > margin {
            self.above = true;
            self.first_up = !self.first_up;
            if self.first_up {
                self.second_up = !self.second_up;
            }
        } else if self.above && narrowed < -margin {
            self.above = false;
        }

        let sounding = if self.envelope > FLOOR { self.envelope } else { 0.0 };
        let square = |up: bool| if up { sounding } else { -sounding };
        [self.first_up, self.second_up].map(square)
    }

    pub fn reset(&mut self) {
        self.listen_filters = Default::default();
        self.tracker.reset();
        self.listen_pitch.reset();
        self.listen_target = LISTEN_HZ.log2();
        self.listen.reset();
        self.envelope = 0.0;
        self.above = false;
        self.first_up = false;
        self.second_up = false;
    }
}
