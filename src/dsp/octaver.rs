use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::{Frame, keep};

/// The input is narrowed to its fundamental before its crossings are counted, so higher
/// harmonics can't add crossings of their own.
const LISTEN_HZ: f32 = 500.0;
/// A crossing counts only once the wave has swung this share of its level past zero, so noise
/// near zero doesn't flip the divider back and forth.
const HYSTERESIS: f32 = 0.15;
const ENVELOPE_ATTACK_MS: f32 = 2.0;
const ENVELOPE_RELEASE_MS: f32 = 60.0;
/// Quieter than this (-55 dB) the octaves stay silent instead of buzzing on noise.
const FLOOR: f32 = 0.002;

pub struct OctaverSettings {
    /// The octave below, from 0 to 1.
    pub first: f32,
    /// Two octaves below.
    pub second: f32,
    pub dry: f32,
    pub tone_hz: f32,
}

/// An analog octave divider: each wave of the note flips a switch, so the switch makes a square
/// an octave down, and a second switch flipped by the first makes one two octaves down. The
/// squares follow the note's level and are rounded by a tone filter. Single notes only, as with
/// the pedals it copies.
pub struct Octaver {
    listen: Coefficients,
    listen_filters: [Svf; 2],
    envelope: f32,
    attack: f32,
    release: f32,
    /// Whether the wave was last above or below zero, and the two dividers.
    above: bool,
    first_up: bool,
    second_up: bool,
    tone: Glide,
    sample_rate: f32,
    tone_filters: [[Svf; 2]; 2],
    levels: [Smooth; 3],
}

impl Octaver {
    pub fn new(sample_rate: f32) -> Self {
        let smooth = || Smooth::new(sample_rate, 20.0);
        Self {
            listen: Coefficients::low_pass(sample_rate, LISTEN_HZ, BUTTERWORTH_Q),
            listen_filters: Default::default(),
            envelope: 0.0,
            attack: keep(sample_rate, ENVELOPE_ATTACK_MS),
            release: keep(sample_rate, ENVELOPE_RELEASE_MS),
            above: false,
            first_up: false,
            second_up: false,
            tone: Glide::default(),
            sample_rate,
            tone_filters: Default::default(),
            levels: [smooth(), smooth(), smooth()],
        }
    }
}

impl Effect for Octaver {
    type Settings = OctaverSettings;

    fn process(&mut self, settings: &OctaverSettings, frames: &mut [Frame]) {
        let tone = Coefficients::low_pass(self.sample_rate, settings.tone_hz, BUTTERWORTH_Q);
        self.tone.aim(tone, frames.len());
        for (level, target) in
            self.levels.iter_mut().zip([settings.first, settings.second, settings.dry])
        {
            level.set(target);
        }

        for frame in frames {
            let mono = 0.5 * (frame[0] + frame[1]);
            let [one, two] = &mut self.listen_filters;
            let narrowed = two.process(&self.listen, one.process(&self.listen, mono));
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
            let tone = self.tone.next();
            let [first_level, second_level, dry_level] = self.levels.each_mut().map(Smooth::next);
            let [first, second] = [self.first_up, self.second_up].map(square);
            let [[a, b], [c, d]] = &mut self.tone_filters;
            let first = b.process(&tone, a.process(&tone, first));
            let second = d.process(&tone, c.process(&tone, second));
            let octaves = first_level * first + second_level * second;
            for sample in frame.iter_mut() {
                *sample = dry_level * *sample + octaves;
            }
        }
    }

    fn reset(&mut self) {
        self.listen_filters = Default::default();
        self.envelope = 0.0;
        self.above = false;
        self.first_up = false;
        self.second_up = false;
        self.tone.reset();
        self.tone_filters = Default::default();
        for level in &mut self.levels {
            level.reset();
        }
    }
}
