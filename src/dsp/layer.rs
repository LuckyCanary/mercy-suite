use std::mem::swap;
use std::sync::Arc;

use super::amp::AmpSettings;
use super::cabinet::CabinetSettings;
use super::chorus::ChorusSettings;
use super::compressor::CompressorSettings;
use super::copies::{EffectCopy, Key, LayerPlan};
use super::crusher::CrusherSettings;
use super::delay::DelaySettings;
use super::delay_line::{DelayLine, Tap};
use super::drive::DriveSettings;
use super::eq::EqSettings;
use super::filter::FilterSettings;
use super::flanger::FlangerSettings;
use super::gate::GateSettings;
use super::glitch::GlitchSettings;
use super::modulation::{MACROS, MovedKnobs, SourceSettings, Sources, layer_presence};
use super::octaver::OctaverSettings;
use super::phaser::PhaserSettings;
use super::pitch::PitchSettings;
use super::pump::PumpSettings;
use super::reverb::ReverbSettings;
use super::ring_mod::RingModSettings;
use super::rotary::RotarySettings;
use super::run::{Move, Node, find_moves};
use super::saturation::SaturationSettings;
use super::sequencer::SequencerSettings;
use super::slot::{AnySlot, Fader};
use super::smooth::Smooth;
use super::stages::{CopySlot, Slots};
use super::sustainer::SustainerSettings;
use super::swell::SwellSettings;
use super::synth_filter::SynthFilterSettings;
use super::synth_voice::SynthVoiceSettings;
use super::trance_gate::TranceGateSettings;
use super::tremolo::TremoloSettings;
use super::triggers::{Sight, TRIGGERS};
use super::vocoder::VocoderSettings;
use super::wah::WahSettings;
use super::width::WidthSettings;
use super::{BLOCK, Frame, Order, Stage, db_to_gain};

/// How a layer sits in the mix, and the switch and settings of the first of each effect. Its
/// copies have their own [`Knobs`](super::copies::Knobs).
#[derive(Clone)]
pub struct LayerSettings {
    pub on: bool,
    pub level_db: f32,
    /// From -1 (left) to 1 (right).
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub order: Order,
    pub sources: SourceSettings,
    /// How much of it its triggers let through, from 0 to 1.
    pub presence: f32,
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

/// How many beats the wave of the first of each effect lasts, by [`Stage::ALL`]. None for those
/// that don't follow the tempo.
pub type Cycles = [Option<f64>; Stage::ALL.len()];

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
    /// The first of each effect.
    slots: Slots,
    copies: Vec<EffectCopy>,
    /// Which copies there should be, and where.
    places: Vec<(Key, Option<Stage>)>,
    /// Copies that have fallen silent and wait to be freed elsewhere.
    leaving: Vec<EffectCopy>,
    /// The order now playing, which follows the wanted one once the effects that move are silent.
    playing: Vec<Node>,
    wanted: Vec<Node>,
    moves: Vec<Move>,
    /// The order of the first effects that the wanted one was made from. None once the copies
    /// have changed since.
    order: Option<Order>,
    /// The effects some of whose knobs the sources move.
    moved: Vec<(Node, Arc<dyn MovedKnobs>)>,
    sources: Sources,
    /// Whether copies taken over last are not all in place yet, or those they replace not gone.
    settling: bool,
    /// What the effects add to the latency with the settings last given.
    latency: usize,
    fader: Fader,
    gains: [Smooth; 2],
    wait: Tap,
}

impl Layer {
    pub fn new(sample_rate: f32) -> Self {
        let nodes = || Vec::with_capacity(Stage::ALL.len());
        let mut playing = nodes();
        playing.extend(Stage::ALL.map(Node::First));
        Self {
            slots: Slots::new(sample_rate),
            copies: Vec::new(),
            places: Vec::new(),
            leaving: Vec::new(),
            playing,
            wanted: nodes(),
            moves: Vec::with_capacity(Stage::ALL.len()),
            order: None,
            moved: Vec::new(),
            sources: Sources::new(sample_rate),
            settling: false,
            latency: 0,
            fader: Fader::new(sample_rate),
            gains: std::array::from_fn(|_| Smooth::new(sample_rate, 20.0)),
            wait: Tap::new(sample_rate),
        }
    }

    /// The most [`prepare`](Self::prepare) can return without any copies.
    pub fn longest_latency(&self) -> usize {
        Stage::ALL.iter().map(|stage| self.slots.get(*stage).longest_latency()).sum()
    }

    /// Takes over the copies in the plan and leaves there what they replace, except for those
    /// that must fade out first: see [`hand_back`](Self::hand_back).
    pub fn take_over(&mut self, plan: &mut LayerPlan) {
        if !self.fader.is_off() {
            for copy in &mut plan.copies {
                copy.slot.get_mut().switch_off();
            }
        }
        plan.copies.append(&mut self.copies);
        plan.playing.append(&mut self.playing);
        swap(&mut self.copies, &mut plan.copies);
        swap(&mut self.playing, &mut plan.playing);
        swap(&mut self.places, &mut plan.places);
        swap(&mut self.leaving, &mut plan.leaving);
        swap(&mut self.wanted, &mut plan.wanted);
        swap(&mut self.moves, &mut plan.moves);
        swap(&mut self.moved, &mut plan.moved);
        self.sources.run_only(|source| self.moved.iter().any(|(_, knobs)| knobs.uses(source)));
        self.order = None;
        self.settling = true;
    }

    /// Moves the copies that are gone into the plan they left with. False while some still fade.
    pub fn hand_back(&mut self, plan: &mut LayerPlan) -> bool {
        if !self.settling {
            plan.leaving.append(&mut self.leaving);
        }
        !self.settling
    }

    /// Reads the knobs of the copies, once per buffer.
    pub fn read_copies(&mut self, tempo: f32) {
        for copy in &mut self.copies {
            (copy.on, copy.settings) = copy.knobs.read(tempo);
        }
    }

    /// Whether its sources move knobs, or its triggers the layer itself.
    pub fn is_moved(&self, settings: &LayerSettings) -> bool {
        !self.moved.is_empty() || settings.sources.switch_the_layer()
    }

    pub fn sights(&self, settings: &LayerSettings) -> [Sight; TRIGGERS] {
        self.sources.sights(&settings.sources)
    }

    /// Moves the sources on by the block of input about to be processed, in mono, and puts the
    /// knobs where they pull them: those of the first effects in the settings given.
    pub fn move_knobs(
        &mut self,
        settings: &mut LayerSettings,
        macros: &[f32; MACROS],
        input: &[f32],
        tempo: f32,
        watched: bool,
    ) {
        if !(watched || self.is_moved(settings)) || (!settings.on && self.fader.is_off()) {
            return;
        }
        let values = self.sources.advance(&settings.sources, macros, input, tempo, watched);
        settings.presence = layer_presence(&settings.sources, &values);
        for (node, knobs) in &self.moved {
            let (on, moved) = knobs.read(&values, tempo);
            match node {
                Node::First(_) => settings.set(on, moved),
                Node::Copy(key) => {
                    if let Some(copy) = self.copies.iter_mut().find(|copy| copy.key == *key) {
                        (copy.on, copy.settings) = (on, moved);
                    }
                }
            }
        }
    }

    /// Takes over what decides the latency, and returns it in samples.
    pub fn prepare(&mut self, settings: &LayerSettings) -> usize {
        let first = Stage::ALL.iter().map(|stage| self.slots.latency(*stage, settings));
        // Those on their way out no longer count, just like effects that are switched off.
        let staying = self.copies.iter().filter(|copy| is_placed(&self.places, copy.key));
        self.latency = first.sum::<usize>() + staying.map(EffectCopy::latency).sum::<usize>();
        self.latency
    }

    /// Whether an effect that can sound on forever is on, or a source may switch one on.
    pub fn rings(&self, settings: &LayerSettings) -> bool {
        let endless = |copy: &EffectCopy| {
            copy.on && matches!(copy.knobs.stage(), Stage::Delay | Stage::Reverb)
        };
        settings.on
            && (settings.delay.0
                || settings.reverb.0
                || self.is_moved(settings)
                || self.copies.iter().any(endless))
    }

    /// See [`Chain::align`](super::chain::Chain::align).
    pub fn align(&mut self, cycles: &Cycles, tempo: f32, beats: f64) {
        let phase = |cycle: f64| (beats / cycle).rem_euclid(1.0) as f32;
        for (stage, cycle) in Stage::ALL.into_iter().zip(cycles) {
            if let Some(cycle) = cycle {
                self.slots.get_mut(stage).align(phase(*cycle));
            }
        }
        for copy in &mut self.copies {
            if let Some(cycle) = copy.knobs.cycle(tempo) {
                copy.slot.get_mut().align(phase(cycle));
            }
        }
        for (node, knobs) in &self.moved {
            let Some(cycle) = knobs.cycle(tempo) else { continue };
            let slot = match node {
                Node::First(stage) => self.slots.get_mut(*stage),
                Node::Copy(key) => match self.copies.iter_mut().find(|copy| copy.key == *key) {
                    Some(copy) => copy.slot.get_mut(),
                    None => continue,
                },
            };
            slot.align(phase(cycle));
        }
        self.sources.align(beats);
    }

    /// Adds the layer to the mix, `latency` samples behind the input. An inaudible layer plays on
    /// in silence, so it comes back with its echoes and at the same latency. `waiting` keeps its
    /// sound until the slowest layer has caught up.
    pub fn process(
        &mut self,
        settings: &LayerSettings,
        audible: bool,
        latency: usize,
        heard: &Heard,
        waiting: &mut [DelayLine; 2],
        mix: &mut [Frame],
    ) {
        self.fader.set(settings.on);
        if self.fader.is_off() {
            self.switch_off(settings, waiting);
            return;
        }

        let mut frames = [[0.0; 2]; BLOCK];
        let frames = &mut frames[..heard.frames.len()];
        frames.copy_from_slice(heard.frames);
        self.run_effects(settings, heard, frames);

        let level = if audible { db_to_gain(settings.level_db) } else { 0.0 };
        let level = level * settings.presence;
        // The middle leaves both sides as they are.
        let sides = [(1.0 - settings.pan).min(1.0), (1.0 + settings.pan).min(1.0)];
        for (gain, side) in self.gains.iter_mut().zip(sides) {
            gain.set(level * side);
        }
        // A layer that is fading out no longer counts towards the latency.
        let wait = latency.saturating_sub(self.latency);
        for (frame, mix) in frames.iter().zip(mix) {
            let amount = self.fader.next();
            self.wait.advance(wait);
            let channels = waiting.iter_mut().zip(&mut self.gains);
            for ((sample, mix), (line, gain)) in frame.iter().zip(mix).zip(channels) {
                // Fading only what comes out would let the sound start with a click after the wait.
                line.push(sample * amount);
                *mix += self.wait.read(line) * amount * gain.next();
            }
        }
    }

    /// Runs everything that can move. For a new order, the effects that have to move fade out
    /// where they are and fade in again at their new place, while the others play on. So do copies
    /// that come or go.
    fn run_effects(&mut self, settings: &LayerSettings, heard: &Heard, frames: &mut [Frame]) {
        self.update_wanted(&settings.order);
        let mut moving = self.playing != self.wanted;
        if moving {
            let is_on = |node| match node {
                Node::First(stage) => settings.is_on(stage),
                Node::Copy(key) => find(&self.copies, key).is_some_and(|copy| copy.on),
            };
            find_moves(&self.playing, &self.wanted, is_on, &mut self.moves);
            let is_off = |node: &Node| match node {
                Node::First(stage) => self.slots.get(*stage).is_off(),
                Node::Copy(key) => find(&self.copies, *key).is_none_or(|c| c.slot.get().is_off()),
            };
            moving =
                self.playing.iter().zip(&self.moves).any(|(node, to)| to.held && !is_off(node));
        }
        if !moving {
            self.settle();
        }

        // How far the sound has fallen behind the input by the time it reaches an effect.
        let mut late = 0;
        for (index, node) in self.playing.iter().enumerate() {
            let held = moving && self.moves[index].held;
            match node {
                Node::First(stage) => {
                    self.slots.get_mut(*stage).listen(heard, late, frames.len());
                    self.slots.process(*stage, held, settings, frames);
                    late += self.slots.latency(*stage, settings);
                }
                Node::Copy(key) => {
                    let Some(copy) = self.copies.iter_mut().find(|copy| copy.key == *key) else {
                        continue;
                    };
                    copy.slot.get_mut().listen(heard, late, frames.len());
                    copy.slot.process(copy.on && !held, &copy.settings, frames);
                    if is_placed(&self.places, *key) {
                        late += copy.latency();
                    }
                }
            }
        }
    }

    /// Puts the copies behind the first effects they belong to.
    fn update_wanted(&mut self, order: &Order) {
        if self.order.as_ref() == Some(order) {
            return;
        }
        self.wanted.clear();
        for stage in std::iter::once(None).chain(order.iter().copied().map(Some)) {
            self.wanted.extend(stage.map(Node::First));
            let behind = self.places.iter().filter(|(_, after)| *after == stage);
            self.wanted.extend(behind.map(|(key, _)| Node::Copy(*key)));
        }
        self.order = Some(*order);
    }

    /// Starts the wanted order. Everything that moves must be silent.
    fn settle(&mut self) {
        self.playing.clear();
        self.playing.extend_from_slice(&self.wanted);
        if self.settling {
            let gone = |copy: &mut EffectCopy| !is_placed(&self.places, copy.key);
            self.leaving.extend(self.copies.extract_if(.., gone));
            self.settling = false;
        }
    }

    /// Raises `most` to what the last run of frames was turned down by. Copies keep it themselves.
    pub fn measure(&self, most: &mut Reduction) {
        if !self.slots.gate.is_off() {
            most.gate_db = most.gate_db.max(self.slots.gate.effect.peak_reduction_db);
        }
        if !self.slots.compressor.is_off() {
            let reduction = self.slots.compressor.effect.peak_reduction_db;
            most.compressor_db = most.compressor_db.max(reduction);
        }
        for copy in &self.copies {
            let reduction = match &copy.slot {
                CopySlot::Gate(slot) if !slot.is_off() => slot.effect.peak_reduction_db,
                CopySlot::Compressor(slot) if !slot.is_off() => slot.effect.peak_reduction_db,
                _ => continue,
            };
            copy.knobs.show_reduction(reduction);
        }
    }

    /// Stops at once and forgets all sound. The layer starts over with a fade.
    pub fn switch_off(&mut self, settings: &LayerSettings, waiting: &mut [DelayLine; 2]) {
        self.each_slot(|slot| slot.switch_off());
        self.update_wanted(&settings.order);
        self.settle();
        self.fader.switch_off();
        self.sources.reset();
        self.forget(waiting);
    }

    pub fn reset(&mut self, waiting: &mut [DelayLine; 2]) {
        self.each_slot(|slot| slot.reset());
        self.fader.reset();
        self.sources.reset();
        self.forget(waiting);
    }

    fn each_slot(&mut self, change: impl Fn(&mut dyn AnySlot)) {
        for stage in Stage::ALL {
            change(self.slots.get_mut(stage));
        }
        for copy in &mut self.copies {
            change(copy.slot.get_mut());
        }
    }

    fn forget(&mut self, waiting: &mut [DelayLine; 2]) {
        for gain in &mut self.gains {
            gain.reset();
        }
        for line in waiting {
            line.clear();
        }
        self.wait.reset();
    }
}

fn find(copies: &[EffectCopy], key: Key) -> Option<&EffectCopy> {
    copies.iter().find(|copy| copy.key == key)
}

fn is_placed(places: &[(Key, Option<Stage>)], key: Key) -> bool {
    places.iter().any(|(placed, _)| *placed == key)
}
