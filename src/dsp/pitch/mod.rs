mod autotune;
mod mono;
mod poly;
pub(super) mod tracker;

use super::delay_line::DelayLine;
use super::slot::{Effect, Fader};
use super::smooth::Smooth;
use super::{Frame, lerp, mix_gains};
pub use autotune::{Autotune, AutotuneSettings};
use mono::Splicer;
use poly::PhaseVocoder;
use tracker::Tracker;

/// The shifted copies played together, for harmonies and organ stops.
pub const VOICES: usize = 3;
/// Two octaves up.
const HIGHEST_RATIO: f32 = 4.0;

#[derive(Clone, Copy)]
pub struct Voice {
    pub semitones: f32,
    /// 0 leaves the voice out.
    pub level: f32,
}

#[derive(Clone)]
pub struct PitchSettings {
    /// Chords as well as single notes, a frame of sound late.
    pub poly: bool,
    pub voices: [Voice; VOICES],
    /// Keeps the voices in a key: each interval is moved by a semitone where the note it lands
    /// on is outside the scale, as a player harmonising in that key would.
    pub scale: Option<Scale>,
    pub mix: f32,
}

#[derive(Clone, Copy)]
pub struct Scale {
    /// The key note, in semitones above C.
    pub key: u8,
    /// Which of the twelve notes above the key are in the scale, the key itself in bit 0.
    pub notes: u16,
}

impl Scale {
    fn has(self, note: i32) -> bool {
        self.notes & (1 << (note - i32::from(self.key)).rem_euclid(12)) != 0
    }

    /// The interval nearest to `semitones` that lands in the scale from `played`. A third stays
    /// a third, major or minor, and a fifth may narrow to the scale's flattened one.
    fn fit(self, played: i32, semitones: i32) -> i32 {
        if self.has(played + semitones) {
            return semitones;
        }
        let octaves = semitones.div_euclid(12) * 12;
        // The other size of the same interval: a minor for a major second, third, sixth or
        // seventh and the other way round, a sharpened fourth, a flattened fifth.
        let other = match semitones.rem_euclid(12) {
            1 => 2,
            2 => 1,
            3 => 4,
            4 => 3,
            5 => 6,
            6 => 7,
            7 => 6,
            8 => 9,
            9 => 8,
            10 => 11,
            11 => 10,
            _ => return semitones,
        };
        if self.has(played + octaves + other) {
            return octaves + other;
        }
        // Scales with wider gaps: the nearest note in them, the lower first.
        for step in [-1, 1, -2, 2] {
            if self.has(played + semitones + step) {
                return semitones + step;
            }
        }
        semitones
    }
}

/// Plays up to three shifted copies of the sound beside the original. Mono follows single notes
/// with no delay; Poly also shifts chords, and delays the plugin by its frame.
pub struct PitchShifter {
    ratios: [Smooth; VOICES],
    levels: [Smooth; VOICES],
    mix: Smooth,
    /// From Mono (0) to Poly (1), so a change of mode fades instead of clicking.
    poly: Fader,
    splicer: Splicer,
    vocoder: PhaseVocoder,
    /// The original sound, delayed as much as Poly's voices.
    dry: [DelayLine; 2],
    /// Whether each mode still holds sound from before it was last left, which it must forget.
    splicer_stale: bool,
    vocoder_stale: bool,
    /// Finds the note played, for keeping the voices in a key.
    tracker: Tracker,
    sample_rate: f32,
    /// The last note heard, as a MIDI note number.
    played: Option<i32>,
}

impl PitchShifter {
    pub fn new(sample_rate: f32) -> Self {
        let vocoder = PhaseVocoder::new(sample_rate);
        Self {
            ratios: std::array::from_fn(|_| Smooth::new(sample_rate, 20.0)),
            levels: std::array::from_fn(|_| Smooth::new(sample_rate, 20.0)),
            mix: Smooth::new(sample_rate, 20.0),
            poly: Fader::new(sample_rate),
            splicer: Splicer::new(sample_rate, Tracker::new(sample_rate)),
            dry: std::array::from_fn(|_| DelayLine::new(vocoder.latency())),
            vocoder,
            splicer_stale: false,
            vocoder_stale: false,
            tracker: Tracker::new(sample_rate),
            sample_rate,
            played: None,
        }
    }
}

impl Effect for PitchShifter {
    type Settings = PitchSettings;
    const REPEATS: bool = true;
    const EVEN_POWER: bool = true;

    fn mix(settings: &mut PitchSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &PitchSettings, frames: &mut [Frame]) {
        if settings.scale.is_some() {
            for frame in frames.iter() {
                self.tracker.push(0.5 * (frame[0] + frame[1]));
            }
            // Chords and silence have no note; the voices stay on the last one.
            if let Some(period) = self.tracker.period() {
                let note = 69.0 + 12.0 * (self.sample_rate / period / 440.0).log2();
                self.played = Some(note.round() as i32);
            }
        }
        for ((ratio, level), voice) in
            self.ratios.iter_mut().zip(&mut self.levels).zip(settings.voices)
        {
            let semitones = match (settings.scale, self.played) {
                (Some(scale), Some(played)) => {
                    let whole = voice.semitones.round();
                    let fine = voice.semitones - whole;
                    scale.fit(played, whole as i32) as f32 + fine
                }
                _ => voice.semitones,
            };
            ratio.set((semitones / 12.0).exp2().min(HIGHEST_RATIO));
            level.set(voice.level);
        }
        self.mix.set(settings.mix);
        self.poly.set(settings.poly);

        for frame in frames {
            let ratios = self.ratios.each_mut().map(Smooth::next);
            let levels = self.levels.each_mut().map(Smooth::next);
            let (dry, wet) = mix_gains(self.mix.next());
            let poly = self.poly.next();

            let mut mono_out = [0.0; 2];
            if poly < 1.0 {
                if self.splicer_stale {
                    self.splicer.reset();
                    self.splicer_stale = false;
                }
                let shifted = self.splicer.process(ratios, levels, *frame);
                for ((out, sample), shifted) in mono_out.iter_mut().zip(*frame).zip(shifted) {
                    *out = dry * sample + wet * shifted;
                }
            } else {
                self.splicer_stale = true;
            }

            let mut poly_out = [0.0; 2];
            if poly > 0.0 {
                if self.vocoder_stale {
                    self.vocoder.reset();
                    for line in &mut self.dry {
                        line.clear();
                    }
                    self.vocoder_stale = false;
                }
                let shifted = self.vocoder.process(ratios, levels, *frame);
                for (((out, line), sample), shifted) in
                    poly_out.iter_mut().zip(&mut self.dry).zip(*frame).zip(shifted)
                {
                    line.push(sample);
                    *out = dry * line.read(self.vocoder.latency()) + wet * shifted;
                }
            } else {
                self.vocoder_stale = true;
            }

            for ((sample, mono), poly_sample) in frame.iter_mut().zip(mono_out).zip(poly_out) {
                *sample = lerp(mono, poly_sample, poly);
            }
        }
    }

    fn reset(&mut self) {
        for smooth in self.ratios.iter_mut().chain(&mut self.levels) {
            smooth.reset();
        }
        self.mix.reset();
        self.poly.reset();
        self.splicer_stale = true;
        self.vocoder_stale = true;
    }

    fn latency(&self, settings: &PitchSettings) -> usize {
        if settings.poly { self.vocoder.latency() } else { 0 }
    }

    fn longest_latency(&self) -> usize {
        self.vocoder.latency()
    }
}
