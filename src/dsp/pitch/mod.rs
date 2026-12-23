mod mono;
mod poly;
pub(super) mod tracker;

use super::delay_line::DelayLine;
use super::slot::{Effect, Fader};
use super::smooth::Smooth;
use super::{Frame, lerp, mix_gains};
use mono::Splicer;
use poly::PhaseVocoder;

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

pub struct PitchSettings {
    /// Chords as well as single notes, a frame of sound late.
    pub poly: bool,
    pub voices: [Voice; VOICES],
    pub mix: f32,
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
}

impl PitchShifter {
    pub fn new(sample_rate: f32) -> Self {
        let vocoder = PhaseVocoder::new(sample_rate);
        Self {
            ratios: std::array::from_fn(|_| Smooth::new(sample_rate, 20.0)),
            levels: std::array::from_fn(|_| Smooth::new(sample_rate, 20.0)),
            mix: Smooth::new(sample_rate, 20.0),
            poly: Fader::new(sample_rate),
            splicer: Splicer::new(sample_rate),
            dry: std::array::from_fn(|_| DelayLine::new(vocoder.latency())),
            vocoder,
            splicer_stale: false,
            vocoder_stale: false,
        }
    }

    /// The delay these settings add, in samples.
    pub fn latency(&self, settings: &PitchSettings) -> usize {
        if settings.poly { self.vocoder.latency() } else { 0 }
    }

    pub fn longest_latency(&self) -> usize {
        self.vocoder.latency()
    }
}

impl Effect for PitchShifter {
    type Settings = PitchSettings;
    const REPEATS: bool = true;

    fn process(&mut self, settings: &PitchSettings, frames: &mut [Frame]) {
        for ((ratio, level), voice) in
            self.ratios.iter_mut().zip(&mut self.levels).zip(settings.voices)
        {
            ratio.set((voice.semitones / 12.0).exp2().min(HIGHEST_RATIO));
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
}
