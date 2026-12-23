use super::amp::AmpSettings;
use super::cabinet::CabinetSettings;
use super::chorus::ChorusSettings;
use super::compressor::CompressorSettings;
use super::crusher::CrusherSettings;
use super::delay::DelaySettings;
use super::delay_line::DelayLine;
use super::drive::DriveSettings;
use super::eq::EqSettings;
use super::filter::FilterSettings;
use super::flanger::FlangerSettings;
use super::gate::GateSettings;
use super::glitch::GlitchSettings;
use super::limiter::{Limiter, LimiterSettings};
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
use super::{BLOCK, Frame, Order, Stage, db_to_gain, lerp};

/// Louder input than this (+60 dB) is a fault upstream, and would overflow in the feedback loops.
const LOUDEST_INPUT: f32 = 1000.0;

/// Each effect's switch and settings.
pub struct Settings {
    pub bypass: bool,
    pub input_db: f32,
    pub output_db: f32,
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
    pub limiter: (bool, LimiterSettings),
}

/// All effects, in an order that can change while they play. The limiter always comes last.
pub struct Chain {
    input: Smooth,
    slots: Slots,
    /// The order now playing, which follows the settings once the effects that move are silent.
    order: Order,
    limiter: Limiter,
    output: Smooth,
    bypass: Fader,
    /// The untouched input, delayed by the plugin's latency so that bypassing causes no jump.
    dry: [DelayLine; 2],
    /// What the pitch shifter adds to the latency with the settings last given.
    pitch_latency: usize,
    /// How far ahead the swell listens, in samples.
    swell_lookahead: usize,
    /// What the swell's lookahead adds to the latency, while it is on.
    swell_latency: usize,
    /// The input in mono, for the swell to find notes by and the synth voice to find their pitch.
    /// After compression and drive notes hardly stand out, and their pitch is harder to tell.
    /// Each reads it as late as the sound that reaches it.
    played: DelayLine,
    /// The sidechain, read the same way by the vocoder.
    voice: DelayLine,
}

/// How many beats each wave that follows the tempo lasts.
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

/// What the meters show for one stretch of audio.
#[derive(Default)]
pub struct Levels {
    pub output_peak: Frame,
    pub gate_db: f32,
    pub compressor_db: f32,
    pub limiter_db: f32,
}

impl Chain {
    pub fn new(sample_rate: f32) -> Self {
        let limiter = Limiter::new(sample_rate);
        let slots = Slots::new(sample_rate);
        let swell_lookahead = swell::lookahead(sample_rate);
        let longest = limiter.latency() + slots.pitch.effect.longest_latency() + swell_lookahead;
        Self {
            input: Smooth::new(sample_rate, 20.0),
            slots,
            order: Stage::ALL,
            output: Smooth::new(sample_rate, 20.0),
            bypass: Fader::new(sample_rate),
            dry: std::array::from_fn(|_| DelayLine::new(longest)),
            pitch_latency: 0,
            swell_lookahead,
            swell_latency: 0,
            played: DelayLine::new(longest + BLOCK),
            voice: DelayLine::new(longest + BLOCK),
            limiter,
        }
    }

    /// In samples, for the settings last given. It changes with the pitch shifter's mode and the
    /// swell.
    pub fn latency(&self) -> usize {
        self.limiter.latency() + self.pitch_latency + self.swell_latency
    }

    /// Puts the waves that follow the tempo where they belong `beats` into the song, for the next
    /// sample.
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

    /// Takes any number of samples, the same for both channels.
    /// The voice for the vocoder comes from the sidechain, when the host sends one.
    pub fn process(
        &mut self,
        settings: &Settings,
        left: &mut [f32],
        right: &mut [f32],
        sidechain: Option<[&[f32]; 2]>,
    ) -> Levels {
        let mut levels = Levels::default();
        for (index, (left, right)) in
            left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)).enumerate()
        {
            let mut frames = [[0.0; 2]; BLOCK];
            let frames = &mut frames[..left.len()];
            for ((frame, left), right) in frames.iter_mut().zip(left.iter()).zip(right.iter()) {
                *frame = [*left, *right];
            }
            let mut voice = [0.0; BLOCK];
            if let Some([key_left, key_right]) = sidechain {
                let start = index * BLOCK;
                let keys = key_left[start..].iter().zip(&key_right[start..]);
                for (voice, (left, right)) in voice[..frames.len()].iter_mut().zip(keys) {
                    *voice = 0.5 * (left + right);
                }
            }
            self.process_block(settings, frames, &voice);
            for ((frame, left), right) in frames.iter().zip(left).zip(right) {
                [*left, *right] = *frame;
                for (peak, sample) in levels.output_peak.iter_mut().zip(frame) {
                    *peak = peak.max(sample.abs());
                }
            }
            if !self.slots.gate.is_off() {
                levels.gate_db = levels.gate_db.max(self.slots.gate.effect.peak_reduction_db);
            }
            if !self.slots.compressor.is_off() {
                let reduction = self.slots.compressor.effect.peak_reduction_db;
                levels.compressor_db = levels.compressor_db.max(reduction);
            }
            levels.limiter_db = levels.limiter_db.max(self.limiter.peak_reduction_db);
        }
        levels
    }

    fn process_block(&mut self, settings: &Settings, frames: &mut [Frame], voice: &[f32; BLOCK]) {
        self.pitch_latency =
            if settings.pitch.0 { self.slots.pitch.effect.latency(&settings.pitch.1) } else { 0 };
        self.swell_latency = if settings.swell.0 { self.swell_lookahead } else { 0 };
        let latency = self.latency();
        let mut dry = [[0.0; 2]; BLOCK];
        let dry = &mut dry[..frames.len()];
        for (delayed, frame) in dry.iter_mut().zip(frames.iter_mut()) {
            for ((delayed, sample), line) in delayed.iter_mut().zip(frame).zip(&mut self.dry) {
                *sample = if sample.is_finite() {
                    sample.clamp(-LOUDEST_INPUT, LOUDEST_INPUT)
                } else {
                    0.0
                };
                line.push(*sample);
                *delayed = line.read(latency);
            }
        }

        self.bypass.set(settings.bypass);
        if self.bypass.is_fully_on() {
            // The limiter keeps its delayed sound current, and the rest starts over with a fade.
            self.limiter.process(false, &settings.limiter.1, frames);
            self.slots.switch_off();
            self.order = settings.order;
            frames.copy_from_slice(dry);
            return;
        }

        self.input.set(db_to_gain(settings.input_db));
        for (frame, voice) in frames.iter_mut().zip(voice) {
            let gain = self.input.next();
            *frame = frame.map(|sample| sample * gain);
            self.played.push(0.5 * (frame[0] + frame[1]));
            self.voice.push(*voice);
        }
        self.run_effects(settings, frames);
        self.limiter.process(settings.limiter.0, &settings.limiter.1, frames);

        self.output.set(db_to_gain(settings.output_db));
        for (frame, dry) in frames.iter_mut().zip(dry) {
            let gain = self.output.next();
            let amount = self.bypass.next();
            for (sample, dry) in frame.iter_mut().zip(dry) {
                *sample = lerp(*sample * gain, *dry, amount);
            }
        }
    }

    /// Runs everything that can move. For a new order, the effects that have to move fade out
    /// where they are and fade in again at their new place, while the others play on.
    fn run_effects(&mut self, settings: &Settings, frames: &mut [Frame]) {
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
                    let played = latest(&self.played, late, count);
                    self.slots.synth_voice.effect.listen(&played[..count]);
                }
                Stage::Swell => {
                    let levels = latest(&self.played, late, count).map(f32::abs);
                    self.slots.swell.effect.listen(&levels[..count]);
                }
                Stage::Vocoder => {
                    let voice = latest(&self.voice, late, count);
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

    pub fn reset(&mut self) {
        self.input.reset();
        self.slots.reset();
        self.limiter.reset();
        self.output.reset();
        self.bypass.reset();
        for line in &mut self.dry {
            line.clear();
        }
        self.played.clear();
        self.voice.clear();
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
