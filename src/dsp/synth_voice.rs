use std::f32::consts::TAU;

use super::pitch::tracker::Tracker;
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{Coefficients, Svf};
use super::{BLOCK, Frame, keep, lerp};

/// Vibrato speed, in the 5 to 7 a second that string and brass players use.
const VIBRATO_HZ: f32 = 5.5;
/// How long after a new note the vibrato takes to come in, as a player's does.
const VIBRATO_ONSET_SECONDS: f32 = 0.35;
/// A pitch change this large (in semitones) is a new note.
const NEW_NOTE_SEMITONES: f32 = 0.7;
/// The breath or bow noise is centred here.
const BREATH_HZ: f32 = 2_500.0;
/// Without a period for this long while the guitar is still this loud (-50 dB), something other
/// than a note is playing, a chord perhaps, and the voice fades out. Quieter, a missing period is
/// only the note fading, and the voice follows its level down.
const LOST_SECONDS: f32 = 0.08;
const CHORD_FLOOR: f32 = 0.003;
/// The playing level is followed this quickly when the note gets louder.
const LEVEL_ATTACK_MS: f32 = 1.0;
/// After a pick the voice waits this long for the tracker to hear the new note, so it doesn't
/// start on the last one.
const LISTEN_SECONDS: f32 = 0.015;
/// A pick is a jump of this much (6 dB) above the recent level, no closer than the hold.
const ONSET_JUMP: f32 = 2.0;
const ONSET_HOLD_SECONDS: f32 = 0.05;
/// Quieter than this (-60 dB) is no pick.
const ONSET_FLOOR: f32 = 1e-3;

#[derive(Clone, Copy, PartialEq)]
pub enum Wave {
    Saw,
    Square,
    /// A quarter-wide pulse, nasal like a reed.
    Pulse,
    Sine,
}

pub struct SynthVoiceSettings {
    pub wave: Wave,
    /// Octaves above (or below) the note played.
    pub octave: f32,
    /// A square an octave below, from 0 to 1.
    pub sub: f32,
    /// A second oscillator this many cents sharp, for a thicker sound. 0 leaves it out.
    pub detune_cents: f32,
    pub glide_ms: f32,
    pub vibrato_cents: f32,
    /// Breath or bow noise along with the tone, from 0 to 1.
    pub breath: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub mix: f32,
}

/// A synthesizer oscillator that plays the note you play, as loud as you play it, which turns
/// single-note lines into synth leads, brass, strings and bass. It follows the pitch of the sound
/// as played and the level of the sound as it reaches it, so a compressor in front sustains it.
pub struct SynthVoice {
    sample_rate: f32,
    tracker: Tracker,
    /// The sound as played, for the frames about to be processed.
    played: [f32; BLOCK],
    /// The note being played, in octaves above 1 Hz, gliding to the tracked one.
    pitch: f32,
    target: Option<f32>,
    /// How long the tracker has had no period, in samples.
    lost: usize,
    /// Seconds since the last new note, for the vibrato's onset.
    since_note: f32,
    /// Fast and slow followers of the level as played, which find picks.
    fast: f32,
    slow: f32,
    /// Samples left until the voice may sound after a pick, then until another pick counts.
    listening: usize,
    hold: usize,
    phases: [f32; 3],
    vibrato_phase: f32,
    level: f32,
    /// The voice's loudness, following the level with the attack and release.
    amplitude: f32,
    breath_filter: Svf,
    breath_band: Coefficients,
    noise: u32,
    mix: Smooth,
}

impl SynthVoice {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            tracker: Tracker::new(sample_rate),
            played: [0.0; BLOCK],
            pitch: 0.0,
            target: None,
            lost: usize::MAX,
            since_note: 0.0,
            fast: 0.0,
            slow: 0.0,
            listening: 0,
            hold: 0,
            phases: [0.0; 3],
            vibrato_phase: 0.0,
            level: 0.0,
            amplitude: 0.0,
            breath_filter: Svf::default(),
            breath_band: Coefficients::band_pass(sample_rate, BREATH_HZ, 0.8),
            noise: 0x9e37_79b9,
            mix: Smooth::new(sample_rate, 20.0),
        }
    }

    /// Pitch is found in the sound as played, before drive muddies it.
    pub fn listen(&mut self, played: &[f32]) {
        self.played[..played.len()].copy_from_slice(played);
    }

    fn next_noise(&mut self) -> f32 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        self.noise as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// Rounds off the jump in a wave at phase 0, so it doesn't alias (PolyBLEP).
fn blep(phase: f32, step: f32) -> f32 {
    if phase < step {
        let x = phase / step;
        2.0 * x - x * x - 1.0
    } else if phase > 1.0 - step {
        let x = (phase - 1.0) / step;
        x * x + 2.0 * x + 1.0
    } else {
        0.0
    }
}

/// Each wave scaled to the loudness (RMS) of a sine of the same peak, so changing waves keeps
/// the level.
fn oscillator(wave: Wave, phase: f32, step: f32) -> f32 {
    let pulse = |width: f32| {
        let high = if phase < width { 1.0 } else { -1.0 };
        high + blep(phase, step) - blep((phase + 1.0 - width).fract(), step)
    };
    match wave {
        Wave::Saw => 1.225 * (2.0 * phase - 1.0 - blep(phase, step)),
        Wave::Square => 0.707 * pulse(0.5),
        // Its average isn't zero; taking it off keeps the wave centred.
        Wave::Pulse => 0.816 * (pulse(0.25) + 0.5),
        Wave::Sine => (phase * TAU).sin(),
    }
}

impl Effect for SynthVoice {
    type Settings = SynthVoiceSettings;

    fn process(&mut self, settings: &SynthVoiceSettings, frames: &mut [Frame]) {
        let glide = keep(self.sample_rate, settings.glide_ms.max(0.1));
        let attack = keep(self.sample_rate, settings.attack_ms);
        let release = keep(self.sample_rate, settings.release_ms);
        let level_attack = keep(self.sample_rate, LEVEL_ATTACK_MS);
        let level_release = keep(self.sample_rate, 30.0);
        let fast_attack = keep(self.sample_rate, 0.5);
        let fast_release = keep(self.sample_rate, 15.0);
        let slow_keep = keep(self.sample_rate, 40.0);
        let lost_after = (LOST_SECONDS * self.sample_rate) as usize;
        let detune = (settings.detune_cents / 1200.0).exp2();
        self.mix.set(settings.mix);

        for (index, frame) in frames.iter_mut().enumerate() {
            self.tracker.push(self.played[index]);
            let played = self.played[index].abs();
            let keep = if played > self.fast { fast_attack } else { fast_release };
            self.fast = played + keep * (self.fast - played);
            self.slow = self.fast + slow_keep * (self.slow - self.fast);
            self.hold = self.hold.saturating_sub(1);
            self.listening = self.listening.saturating_sub(1);
            if self.hold == 0 && self.fast > ONSET_FLOOR && self.fast > ONSET_JUMP * self.slow {
                self.hold = (ONSET_HOLD_SECONDS * self.sample_rate) as usize;
                self.listening = (LISTEN_SECONDS * self.sample_rate) as usize;
            }
            match self.tracker.period() {
                Some(period) => {
                    let pitch = (self.sample_rate / period).log2() + settings.octave;
                    if self.target.is_none_or(|old| 12.0 * (pitch - old).abs() > NEW_NOTE_SEMITONES)
                    {
                        self.since_note = 0.0;
                    }
                    // From silence the voice starts on the note instead of sliding up to it.
                    if self.lost > lost_after {
                        self.pitch = pitch;
                    }
                    self.target = Some(pitch);
                    self.lost = 0;
                }
                None if self.fast > CHORD_FLOOR => self.lost = self.lost.saturating_add(1),
                None => {}
            }
            let sounding = self.target.is_some() && self.lost <= lost_after;
            if let Some(target) = self.target {
                self.pitch = target + glide * (self.pitch - target);
            }

            let input = frame[0].abs().max(frame[1].abs());
            let keep = if input > self.level { level_attack } else { level_release };
            self.level = input + keep * (self.level - input);
            let wanted = if sounding && self.listening == 0 { self.level } else { 0.0 };
            let keep = if wanted > self.amplitude { attack } else { release };
            self.amplitude = wanted + keep * (self.amplitude - wanted);

            self.since_note += 1.0 / self.sample_rate;
            self.vibrato_phase = (self.vibrato_phase + VIBRATO_HZ / self.sample_rate).fract();
            let onset = (self.since_note / VIBRATO_ONSET_SECONDS).min(1.0);
            let vibrato =
                settings.vibrato_cents / 1200.0 * onset * (self.vibrato_phase * TAU).sin();
            let hz = (self.pitch + vibrato).exp2().min(0.45 * self.sample_rate);

            let mut tone = 0.0;
            let steps = [hz, hz * detune, 0.5 * hz].map(|hz| hz / self.sample_rate);
            for (phase, step) in self.phases.iter_mut().zip(steps) {
                *phase = (*phase + step).fract();
            }
            let main = oscillator(settings.wave, self.phases[0], steps[0]);
            if settings.detune_cents > 0.0 {
                let second = oscillator(settings.wave, self.phases[1], steps[1]);
                tone += std::f32::consts::FRAC_1_SQRT_2 * (main + second);
            } else {
                tone += main;
            }
            tone += settings.sub * oscillator(Wave::Square, self.phases[2], steps[2]);
            let noise = self.next_noise();
            tone += settings.breath * 2.0 * self.breath_filter.process(&self.breath_band, noise);

            let synth = tone * self.amplitude;
            let mix = self.mix.next();
            for sample in frame.iter_mut() {
                *sample = lerp(*sample, synth, mix);
            }
        }
    }

    fn reset(&mut self) {
        self.tracker.reset();
        self.target = None;
        self.lost = usize::MAX;
        self.amplitude = 0.0;
        self.fast = 0.0;
        self.slow = 0.0;
        self.listening = 0;
        self.hold = 0;
        self.level = 0.0;
        self.breath_filter = Svf::default();
        self.mix.reset();
    }
}
