use super::amp::AmpSettings;
use super::cabinet::CabinetSettings;
use super::chorus::ChorusSettings;
use super::compressor::CompressorSettings;
use super::crusher::CrusherSettings;
use super::delay::DelaySettings;
use super::delay_line::{DelayLine, Tap};
use super::drive::DriveSettings;
use super::eq::EqSettings;
use super::filter::FilterSettings;
use super::flanger::FlangerSettings;
use super::gate::GateSettings;
use super::glitch::GlitchSettings;
use super::octaver::OctaverSettings;
use super::phaser::PhaserSettings;
use super::pitch::PitchSettings;
use super::pump::PumpSettings;
use super::reverb::ReverbSettings;
use super::ring_mod::RingModSettings;
use super::rotary::RotarySettings;
use super::saturation::SaturationSettings;
use super::sequencer::SequencerSettings;
use super::slot::Fader;
use super::smooth::Smooth;
use super::stages::{Slots, moving};
use super::sustainer::SustainerSettings;
use super::swell::{self, SwellSettings};
use super::synth_filter::SynthFilterSettings;
use super::synth_voice::SynthVoiceSettings;
use super::trance_gate::TranceGateSettings;
use super::tremolo::TremoloSettings;
use super::vocoder::VocoderSettings;
use super::wah::WahSettings;
use super::width::WidthSettings;
use super::{BLOCK, Frame, Order, Stage, db_to_gain};

/// How a layer sits in the mix, and each of its effects' switch and settings.
pub struct LayerSettings {
    pub on: bool,
    pub level_db: f32,
    /// From -1 (left) to 1 (right).
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub order: Order,
    pub gate: (bool, GateSettings),
    pub filter: (bool, FilterSettings),
    pub eq: (bool, EqSettings),
    pub compressor: (bool, CompressorSettings),
    pub sustainer: (bool, SustainerSettings),
    pub octaver: (bool, OctaverSettings),
    pub wah: (bool, WahSettings),
    pub drive: (bool, DriveSettings),
    pub saturation: (bool, SaturationSettings),
    pub crusher: (bool, CrusherSettings),
    pub amp: (bool, AmpSettings),
    pub cabinet: (bool, CabinetSettings),
    pub pitch: (bool, PitchSettings),
    pub sequencer: (bool, SequencerSettings),
    pub synth_voice: (bool, SynthVoiceSettings),
    pub swell: (bool, SwellSettings),
    pub vocoder: (bool, VocoderSettings),
    pub synth_filter: (bool, SynthFilterSettings),
    pub ring_mod: (bool, RingModSettings),
    pub chorus: (bool, ChorusSettings),
    pub flanger: (bool, FlangerSettings),
    pub phaser: (bool, PhaserSettings),
    pub tremolo: (bool, TremoloSettings),
    pub rotary: (bool, RotarySettings),
    pub trance_gate: (bool, TranceGateSettings),
    pub glitch: (bool, GlitchSettings),
    pub delay: (bool, DelaySettings),
    pub reverb: (bool, ReverbSettings),
    pub pump: (bool, PumpSettings),
    pub width: (bool, WidthSettings),
}

/// How many beats each wave that follows the tempo lasts.
#[derive(Clone, Copy)]
pub struct Cycles {
    /// None while the tremolo keeps its own speed.
    pub tremolo: Option<f64>,
    /// The whole pattern, not one step.
    pub trance_gate: f64,
    /// The whole sequence, not one step.
    pub sequencer: f64,
    /// One sweep of the synth filter.
    pub synth_filter: f64,
    pub pump: f64,
}

/// How far a layer's effects turned the sound down, at most.
#[derive(Clone, Copy, Default)]
pub struct Reduction {
    pub gate_db: f32,
    pub compressor_db: f32,
}

/// What every layer hears.
pub struct Heard<'a> {
    pub frames: &'a [Frame],
    /// The input in mono, for the swell to find notes by and the synth voice to find their pitch.
    /// After compression and drive notes hardly stand out, and their pitch is harder to tell.
    /// Each reads it as late as the sound that reaches it.
    pub played: &'a DelayLine,
    /// The sidechain, read the same way by the vocoder.
    pub voice: &'a DelayLine,
}

/// One chain of effects, in an order that can change while they play, and its place in the mix.
/// It costs nothing while it is off.
pub struct Layer {
    slots: Slots,
    /// The order now playing, which follows the settings once the effects that move are silent.
    order: Order,
    /// What the pitch shifter adds to the latency with the settings last given.
    pitch_latency: usize,
    /// How far ahead the swell listens, in samples.
    swell_lookahead: usize,
    /// What the swell's lookahead adds to the latency, while it is on.
    swell_latency: usize,
    fader: Fader,
    gains: [Smooth; 2],
    /// Keeps the sound until the slowest layer has caught up.
    waiting: [DelayLine; 2],
    wait: Tap,
}

impl Layer {
    pub fn new(sample_rate: f32) -> Self {
        let slots = Slots::new(sample_rate);
        let swell_lookahead = swell::lookahead(sample_rate);
        let longest = slots.pitch.effect.longest_latency() + swell_lookahead;
        Self {
            slots,
            order: Stage::ALL,
            pitch_latency: 0,
            swell_lookahead,
            swell_latency: 0,
            fader: Fader::new(sample_rate),
            gains: std::array::from_fn(|_| Smooth::new(sample_rate, 20.0)),
            waiting: std::array::from_fn(|_| DelayLine::new(longest)),
            wait: Tap::new(sample_rate),
        }
    }

    /// The most [`prepare`](Self::prepare) can return.
    pub fn longest_latency(&self) -> usize {
        self.slots.pitch.effect.longest_latency() + self.swell_lookahead
    }

    /// Takes over what decides the latency, and returns it in samples. It changes with the pitch
    /// shifter's mode and the swell.
    pub fn prepare(&mut self, settings: &LayerSettings) -> usize {
        self.pitch_latency =
            if settings.pitch.0 { self.slots.pitch.effect.latency(&settings.pitch.1) } else { 0 };
        self.swell_latency = if settings.swell.0 { self.swell_lookahead } else { 0 };
        self.pitch_latency + self.swell_latency
    }

    /// See [`Chain::align`](super::chain::Chain::align).
    pub fn align(&mut self, cycles: &Cycles, beats: f64) {
        let phase = |cycle: f64| (beats / cycle).rem_euclid(1.0) as f32;
        if let Some(cycle) = cycles.tremolo {
            self.slots.tremolo.effect.align(phase(cycle));
        }
        self.slots.trance_gate.effect.align(phase(cycles.trance_gate));
        self.slots.sequencer.effect.align(phase(cycles.sequencer));
        self.slots.synth_filter.effect.align(phase(cycles.synth_filter));
        self.slots.pump.effect.align(phase(cycles.pump));
    }

    /// Adds the layer to the mix, `latency` samples behind the input. An inaudible layer plays on
    /// in silence, so it comes back with its echoes and at the same latency.
    pub fn process(
        &mut self,
        settings: &LayerSettings,
        audible: bool,
        latency: usize,
        heard: &Heard,
        mix: &mut [Frame],
    ) {
        self.fader.set(settings.on);
        if self.fader.is_off() {
            self.switch_off(settings);
            return;
        }

        let mut frames = [[0.0; 2]; BLOCK];
        let frames = &mut frames[..heard.frames.len()];
        frames.copy_from_slice(heard.frames);
        self.run_effects(settings, heard, frames);

        let level = if audible { db_to_gain(settings.level_db) } else { 0.0 };
        // The middle leaves both sides as they are.
        let sides = [(1.0 - settings.pan).min(1.0), (1.0 + settings.pan).min(1.0)];
        for (gain, side) in self.gains.iter_mut().zip(sides) {
            gain.set(level * side);
        }
        // A layer that is fading out no longer counts towards the latency.
        let wait = latency.saturating_sub(self.pitch_latency + self.swell_latency);
        for (frame, mix) in frames.iter().zip(mix) {
            let amount = self.fader.next();
            self.wait.advance(wait);
            let channels = self.waiting.iter_mut().zip(&mut self.gains);
            for ((sample, mix), (line, gain)) in frame.iter().zip(mix).zip(channels) {
                // Fading only what comes out would let the sound start with a click after the wait.
                line.push(sample * amount);
                *mix += self.wait.read(line) * amount * gain.next();
            }
        }
    }

    /// Runs everything that can move. For a new order, the effects that have to move fade out
    /// where they are and fade in again at their new place, while the others play on.
    fn run_effects(&mut self, settings: &LayerSettings, heard: &Heard, frames: &mut [Frame]) {
        let mut held = [false; Stage::ALL.len()];
        if self.order != settings.order {
            held = moving(&self.order, &settings.order, settings);
            let silent = |stage: &Stage| !held[*stage as usize] || self.slots.is_off(*stage);
            if self.order.iter().all(silent) {
                self.order = settings.order;
                held.fill(false);
            }
        }

        // How far the sound has fallen behind the input by the time it reaches an effect.
        let mut late = 0;
        let count = frames.len();
        for stage in self.order {
            match stage {
                Stage::SynthVoice => {
                    let played = latest(heard.played, late, count);
                    self.slots.synth_voice.effect.listen(&played[..count]);
                }
                Stage::Swell => {
                    let levels = latest(heard.played, late, count).map(f32::abs);
                    self.slots.swell.effect.listen(&levels[..count]);
                }
                Stage::Vocoder => {
                    let voice = latest(heard.voice, late, count);
                    self.slots.vocoder.effect.listen(&voice[..count]);
                }
                _ => {}
            }
            self.slots.process(stage, held[stage as usize], settings, frames);
            late += match stage {
                Stage::Pitch => self.pitch_latency,
                Stage::Swell => self.swell_latency,
                _ => 0,
            };
        }
    }

    /// Raises `most` to what the last run of frames was turned down by.
    pub fn measure(&self, most: &mut Reduction) {
        if !self.slots.gate.is_off() {
            most.gate_db = most.gate_db.max(self.slots.gate.effect.peak_reduction_db);
        }
        if !self.slots.compressor.is_off() {
            let reduction = self.slots.compressor.effect.peak_reduction_db;
            most.compressor_db = most.compressor_db.max(reduction);
        }
    }

    /// Stops at once and forgets all sound. The layer starts over with a fade.
    pub fn switch_off(&mut self, settings: &LayerSettings) {
        self.slots.switch_off();
        self.order = settings.order;
        self.fader.switch_off();
        self.forget();
    }

    pub fn reset(&mut self) {
        self.slots.reset();
        self.fader.reset();
        self.forget();
    }

    fn forget(&mut self) {
        for gain in &mut self.gains {
            gain.reset();
        }
        for line in &mut self.waiting {
            line.clear();
        }
        self.wait.reset();
    }
}

/// The last `count` samples pushed, or as many from `late` samples before.
fn latest(line: &DelayLine, late: usize, count: usize) -> [f32; BLOCK] {
    let mut samples = [0.0; BLOCK];
    for (index, sample) in samples[..count].iter_mut().enumerate() {
        *sample = line.read(late + count - 1 - index);
    }
    samples
}
