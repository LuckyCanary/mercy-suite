use super::amp::{Amp, AmpSettings};
use super::cabinet::{Cabinet, CabinetSettings};
use super::chorus::{Chorus, ChorusSettings};
use super::compressor::{Compressor, CompressorSettings};
use super::crusher::{Crusher, CrusherSettings};
use super::delay::{Delay, DelaySettings};
use super::delay_line::DelayLine;
use super::drive::{Drive, DriveSettings};
use super::eq::{Eq, EqSettings};
use super::filter::{Filter, FilterSettings};
use super::flanger::{Flanger, FlangerSettings};
use super::gate::{Gate, GateSettings};
use super::glitch::{Glitch, GlitchSettings};
use super::limiter::{Limiter, LimiterSettings};
use super::octaver::{Octaver, OctaverSettings};
use super::phaser::{Phaser, PhaserSettings};
use super::pitch::{PitchSettings, PitchShifter};
use super::pump::{Pump, PumpSettings};
use super::reverb::{Reverb, ReverbSettings};
use super::ring_mod::{RingMod, RingModSettings};
use super::rotary::{Rotary, RotarySettings};
use super::saturation::{Saturation, SaturationSettings};
use super::sequencer::{Sequencer, SequencerSettings};
use super::slot::{Fader, Slot};
use super::smooth::Smooth;
use super::sustainer::{Sustainer, SustainerSettings};
use super::swell::{self, Swell, SwellSettings};
use super::synth_filter::{SynthFilter, SynthFilterSettings};
use super::synth_voice::{SynthVoice, SynthVoiceSettings};
use super::trance_gate::{TranceGate, TranceGateSettings};
use super::tremolo::{Tremolo, TremoloSettings};
use super::vocoder::{Vocoder, VocoderSettings};
use super::wah::{Wah, WahSettings};
use super::width::{Width, WidthSettings};
use super::{BLOCK, Frame, db_to_gain, lerp};

/// Louder input than this (+60 dB) is a fault upstream, and would overflow in the feedback loops.
const LOUDEST_INPUT: f32 = 1000.0;

/// Each effect's switch and settings.
pub struct Settings {
    pub bypass: bool,
    pub input_db: f32,
    pub output_db: f32,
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

/// All effects in their fixed order.
pub struct Chain {
    input: Smooth,
    gate: Slot<Gate>,
    filter: Slot<Filter>,
    eq: Slot<Eq>,
    compressor: Slot<Compressor>,
    sustainer: Slot<Sustainer>,
    octaver: Slot<Octaver>,
    wah: Slot<Wah>,
    drive: Slot<Drive>,
    saturation: Slot<Saturation>,
    crusher: Slot<Crusher>,
    amp: Slot<Amp>,
    cabinet: Slot<Cabinet>,
    pitch: Slot<PitchShifter>,
    sequencer: Slot<Sequencer>,
    synth_voice: Slot<SynthVoice>,
    swell: Slot<Swell>,
    vocoder: Slot<Vocoder>,
    synth_filter: Slot<SynthFilter>,
    ring_mod: Slot<RingMod>,
    chorus: Slot<Chorus>,
    flanger: Slot<Flanger>,
    phaser: Slot<Phaser>,
    tremolo: Slot<Tremolo>,
    rotary: Slot<Rotary>,
    trance_gate: Slot<TranceGate>,
    glitch: Slot<Glitch>,
    delay: Slot<Delay>,
    reverb: Slot<Reverb>,
    pump: Slot<Pump>,
    width: Slot<Width>,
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
    /// The sound on its way into the swell, delayed by its lookahead.
    swell_delay: [DelayLine; 2],
    /// The input in mono, delayed as much as the pitch shifter delays it, for the swell to find
    /// notes by and the synth voice to find their pitch. After compression and drive notes hardly
    /// stand out, and their pitch is harder to tell.
    played: DelayLine,
    /// The sidechain, delayed the same way, for the vocoder.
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
        let pitch = PitchShifter::new(sample_rate);
        let swell_lookahead = swell::lookahead(sample_rate);
        let longest = limiter.latency() + pitch.longest_latency() + swell_lookahead;
        Self {
            input: Smooth::new(sample_rate, 20.0),
            gate: Slot::new(sample_rate, Gate::new(sample_rate)),
            filter: Slot::new(sample_rate, Filter::new(sample_rate)),
            eq: Slot::new(sample_rate, Eq::new(sample_rate)),
            compressor: Slot::new(sample_rate, Compressor::new(sample_rate)),
            sustainer: Slot::new(sample_rate, Sustainer::new(sample_rate)),
            octaver: Slot::new(sample_rate, Octaver::new(sample_rate)),
            wah: Slot::new(sample_rate, Wah::new(sample_rate)),
            drive: Slot::new(sample_rate, Drive::new(sample_rate)),
            saturation: Slot::new(sample_rate, Saturation::new(sample_rate)),
            crusher: Slot::new(sample_rate, Crusher::new(sample_rate)),
            amp: Slot::new(sample_rate, Amp::new(sample_rate)),
            cabinet: Slot::new(sample_rate, Cabinet::new(sample_rate)),
            pitch: Slot::new(sample_rate, pitch),
            sequencer: Slot::new(sample_rate, Sequencer::new(sample_rate)),
            synth_voice: Slot::new(sample_rate, SynthVoice::new(sample_rate)),
            swell: Slot::new(sample_rate, Swell::new(sample_rate)),
            vocoder: Slot::new(sample_rate, Vocoder::new(sample_rate)),
            synth_filter: Slot::new(sample_rate, SynthFilter::new(sample_rate)),
            ring_mod: Slot::new(sample_rate, RingMod::new(sample_rate)),
            chorus: Slot::new(sample_rate, Chorus::new(sample_rate)),
            flanger: Slot::new(sample_rate, Flanger::new(sample_rate)),
            phaser: Slot::new(sample_rate, Phaser::new(sample_rate)),
            tremolo: Slot::new(sample_rate, Tremolo::new(sample_rate)),
            rotary: Slot::new(sample_rate, Rotary::new(sample_rate)),
            trance_gate: Slot::new(sample_rate, TranceGate::new(sample_rate)),
            glitch: Slot::new(sample_rate, Glitch::new(sample_rate)),
            delay: Slot::new(sample_rate, Delay::new(sample_rate)),
            reverb: Slot::new(sample_rate, Reverb::new(sample_rate)),
            pump: Slot::new(sample_rate, Pump::new(sample_rate)),
            width: Slot::new(sample_rate, Width::new(sample_rate)),
            output: Smooth::new(sample_rate, 20.0),
            bypass: Fader::new(sample_rate),
            dry: std::array::from_fn(|_| DelayLine::new(longest)),
            pitch_latency: 0,
            swell_lookahead,
            swell_latency: 0,
            swell_delay: std::array::from_fn(|_| DelayLine::new(swell_lookahead)),
            played: DelayLine::new(longest),
            voice: DelayLine::new(longest),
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
            self.tremolo.effect.align(phase(cycle));
        }
        self.trance_gate.effect.align(phase(cycles.trance_gate));
        self.sequencer.effect.align(phase(cycles.sequencer));
        self.synth_filter.effect.align(phase(cycles.synth_filter));
        self.pump.effect.align(phase(cycles.pump));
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
            if !self.gate.is_off() {
                levels.gate_db = levels.gate_db.max(self.gate.effect.peak_reduction_db);
            }
            if !self.compressor.is_off() {
                let reduction = self.compressor.effect.peak_reduction_db;
                levels.compressor_db = levels.compressor_db.max(reduction);
            }
            levels.limiter_db = levels.limiter_db.max(self.limiter.peak_reduction_db);
        }
        levels
    }

    fn process_block(&mut self, settings: &Settings, frames: &mut [Frame], voice: &[f32; BLOCK]) {
        self.pitch_latency =
            if settings.pitch.0 { self.pitch.effect.latency(&settings.pitch.1) } else { 0 };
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
            self.gate.switch_off();
            self.filter.switch_off();
            self.eq.switch_off();
            self.compressor.switch_off();
            self.sustainer.switch_off();
            self.octaver.switch_off();
            self.wah.switch_off();
            self.drive.switch_off();
            self.saturation.switch_off();
            self.crusher.switch_off();
            self.amp.switch_off();
            self.cabinet.switch_off();
            self.pitch.switch_off();
            self.sequencer.switch_off();
            self.synth_voice.switch_off();
            self.swell.switch_off();
            self.vocoder.switch_off();
            self.synth_filter.switch_off();
            self.ring_mod.switch_off();
            self.chorus.switch_off();
            self.flanger.switch_off();
            self.phaser.switch_off();
            self.tremolo.switch_off();
            self.rotary.switch_off();
            self.trance_gate.switch_off();
            self.glitch.switch_off();
            self.delay.switch_off();
            self.reverb.switch_off();
            self.pump.switch_off();
            self.width.switch_off();
            frames.copy_from_slice(dry);
            return;
        }

        self.input.set(db_to_gain(settings.input_db));
        let mut clean = [0.0; BLOCK];
        let mut played = [0.0; BLOCK];
        let mut delayed_voice = [0.0; BLOCK];
        for ((((frame, clean), played), voice), delayed_voice) in
            frames.iter_mut().zip(&mut clean).zip(&mut played).zip(voice).zip(&mut delayed_voice)
        {
            let gain = self.input.next();
            *frame = frame.map(|sample| sample * gain);
            self.played.push(0.5 * (frame[0] + frame[1]));
            *clean = self.played.read(self.pitch_latency);
            *played = clean.abs();
            self.voice.push(*voice);
            *delayed_voice = self.voice.read(self.pitch_latency + self.swell_latency);
        }
        self.gate.process(settings.gate.0, &settings.gate.1, frames);
        self.filter.process(settings.filter.0, &settings.filter.1, frames);
        self.eq.process(settings.eq.0, &settings.eq.1, frames);
        self.compressor.process(settings.compressor.0, &settings.compressor.1, frames);
        self.sustainer.process(settings.sustainer.0, &settings.sustainer.1, frames);
        self.octaver.process(settings.octaver.0, &settings.octaver.1, frames);
        self.wah.process(settings.wah.0, &settings.wah.1, frames);
        self.drive.process(settings.drive.0, &settings.drive.1, frames);
        self.saturation.process(settings.saturation.0, &settings.saturation.1, frames);
        self.crusher.process(settings.crusher.0, &settings.crusher.1, frames);
        self.amp.process(settings.amp.0, &settings.amp.1, frames);
        self.cabinet.process(settings.cabinet.0, &settings.cabinet.1, frames);
        self.pitch.process(settings.pitch.0, &settings.pitch.1, frames);
        self.sequencer.process(settings.sequencer.0, &settings.sequencer.1, frames);
        self.synth_voice.effect.listen(&clean[..frames.len()]);
        self.synth_voice.process(settings.synth_voice.0, &settings.synth_voice.1, frames);
        // Kept running while the swell is off, so switching it on doesn't start from silence.
        for frame in frames.iter_mut() {
            for (sample, line) in frame.iter_mut().zip(&mut self.swell_delay) {
                line.push(*sample);
                *sample = line.read(self.swell_latency);
            }
        }
        self.swell.effect.listen(&played[..frames.len()]);
        self.swell.process(settings.swell.0, &settings.swell.1, frames);
        self.vocoder.effect.listen(&delayed_voice[..frames.len()]);
        self.vocoder.process(settings.vocoder.0, &settings.vocoder.1, frames);
        self.synth_filter.process(settings.synth_filter.0, &settings.synth_filter.1, frames);
        self.ring_mod.process(settings.ring_mod.0, &settings.ring_mod.1, frames);
        self.chorus.process(settings.chorus.0, &settings.chorus.1, frames);
        self.flanger.process(settings.flanger.0, &settings.flanger.1, frames);
        self.phaser.process(settings.phaser.0, &settings.phaser.1, frames);
        self.tremolo.process(settings.tremolo.0, &settings.tremolo.1, frames);
        self.rotary.process(settings.rotary.0, &settings.rotary.1, frames);
        self.trance_gate.process(settings.trance_gate.0, &settings.trance_gate.1, frames);
        self.glitch.process(settings.glitch.0, &settings.glitch.1, frames);
        self.delay.process(settings.delay.0, &settings.delay.1, frames);
        self.reverb.process(settings.reverb.0, &settings.reverb.1, frames);
        self.pump.process(settings.pump.0, &settings.pump.1, frames);
        self.width.process(settings.width.0, &settings.width.1, frames);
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

    pub fn reset(&mut self) {
        self.input.reset();
        self.gate.reset();
        self.filter.reset();
        self.eq.reset();
        self.compressor.reset();
        self.sustainer.reset();
        self.octaver.reset();
        self.wah.reset();
        self.drive.reset();
        self.saturation.reset();
        self.crusher.reset();
        self.amp.reset();
        self.cabinet.reset();
        self.pitch.reset();
        self.sequencer.reset();
        self.synth_voice.reset();
        self.swell.reset();
        self.vocoder.reset();
        self.synth_filter.reset();
        self.ring_mod.reset();
        self.chorus.reset();
        self.flanger.reset();
        self.phaser.reset();
        self.tremolo.reset();
        self.rotary.reset();
        self.trance_gate.reset();
        self.glitch.reset();
        self.delay.reset();
        self.reverb.reset();
        self.pump.reset();
        self.width.reset();
        self.limiter.reset();
        self.output.reset();
        self.bypass.reset();
        for line in &mut self.dry {
            line.clear();
        }
        for line in &mut self.swell_delay {
            line.clear();
        }
        self.played.clear();
        self.voice.clear();
    }
}
