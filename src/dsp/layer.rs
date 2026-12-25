use std::mem::swap;
use std::sync::Arc;

use super::acoustic::AcousticSettings;
use super::amp::AmpSettings;
use super::cabinet::CabinetSettings;
use super::compressor::CompressorSettings;
use super::copies::{EffectCopy, Key, LayerPlan, Place};
use super::crusher::CrusherSettings;
use super::delay::DelaySettings;
use super::delay_line::{DelayLine, Tap};
use super::drive::DriveSettings;
use super::eq::EqSettings;
use super::gate::GateSettings;
use super::glitch::GlitchSettings;
use super::modulation::{MACROS, MovedKnobs, SourceSettings, Sources, Values, layer_presence};
use super::modulator::ModulatorSettings;
use super::pitch::{AutotuneSettings, PitchSettings};
use super::reverb::ReverbSettings;
use super::ring_mod::RingModSettings;
use super::run::{EffectId, Move, Node, find_moves};
use super::sequencer::SequencerSettings;
use super::slot::{AnySlot, Fader};
use super::smooth::Smooth;
use super::split::{ReturnSettings, SplitSettings};
use super::stages::{CopySlot, EffectSettings, Slots};
use super::subchain::Group;
use super::sustainer::SustainerSettings;
use super::swell::SwellSettings;
use super::synth_voice::SynthVoiceSettings;
use super::tremolo::TremoloSettings;
use super::triggers::{Sight, TRIGGERS};
use super::vocoder::VocoderSettings;
use super::wah::WahSettings;
use super::width::WidthSettings;
use super::{BLOCK, Frame, Order, Range, Stage, db_to_gain};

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
    /// What it hears of the input.
    pub range: Range,
    pub order: Order,
    pub sources: SourceSettings,
    /// How much of it its triggers let through, from 0 to 1.
    pub presence: f32,
    pub gate: (bool, GateSettings),
    pub eq: (bool, EqSettings),
    pub compressor: (bool, CompressorSettings),
    pub sustainer: (bool, SustainerSettings),
    pub wah: (bool, WahSettings),
    pub drive: (bool, DriveSettings),
    pub crusher: (bool, CrusherSettings),
    pub amp: (bool, AmpSettings),
    pub cabinet: (bool, CabinetSettings),
    pub pitch: (bool, PitchSettings),
    pub sequencer: (bool, SequencerSettings),
    pub synth_voice: (bool, SynthVoiceSettings),
    pub swell: (bool, SwellSettings),
    pub vocoder: (bool, VocoderSettings),
    pub ring_mod: (bool, RingModSettings),
    pub modulator: (bool, ModulatorSettings),
    pub tremolo: (bool, TremoloSettings),
    pub glitch: (bool, GlitchSettings),
    pub delay: (bool, DelaySettings),
    pub reverb: (bool, ReverbSettings),
    pub width: (bool, WidthSettings),
    pub split: (bool, SplitSettings),
    pub rejoin: (bool, ReturnSettings),
    pub autotune: (bool, AutotuneSettings),
    pub acoustic: (bool, AcousticSettings),
}

/// How many beats the wave of the first of each effect lasts, by [`Stage::ALL`]. None for those
/// that don't follow the tempo.
pub type Cycles = [Option<f64>; Stage::ALL.len()];

/// How far a layer's effects turned the sound down, at most.
#[derive(Clone, Copy, Default)]
pub struct Reduction {
    pub gate_db: f32,
    pub compressor_db: f32,
    /// The loudest sample the gate listened to.
    pub gate_heard: f32,
}

/// What every layer hears.
pub struct Heard<'a> {
    /// What the layer hears, by its range.
    pub frames: &'a [Frame],
    /// The input in mono, for the swell to find notes by and the synth voice to find their pitch.
    /// After compression and drive notes hardly stand out, and their pitch is harder to tell.
    /// Each reads it as late as the sound that reaches it.
    pub played: &'a DelayLine,
    /// The sidechain, read the same way by the vocoder, the compressor and the tremolo.
    pub voice: &'a DelayLine,
}

/// One chain of effects, in an order that can change while they play, and its place in the mix.
/// It costs nothing while it is off.
pub struct Layer {
    /// The first of each effect.
    slots: Slots,
    copies: Vec<EffectCopy>,
    /// Which copies there should be, and where.
    places: Vec<Place>,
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
    moved: Vec<(EffectId, Arc<dyn MovedKnobs>)>,
    /// The effects that hold subchains, or did.
    groups: Vec<Group>,
    /// Those that wait to be freed elsewhere.
    old_groups: Vec<Group>,
    sources: Sources,
    /// Whether copies taken over last are not all in place yet, or those they replace not gone.
    settling: bool,
    /// What the effects add to the latency with the settings last given.
    latency: usize,
    /// How much of the guitar comes in.
    fader: Fader,
    /// How much of the layer is heard. Follows `fader`, but stays up while its echoes ring out.
    heard: Fader,
    gains: [Smooth; 2],
    wait: Tap,
    /// The loudest sample of the last run of frames, as it went into the mix.
    pub peak: f32,
}

impl Layer {
    pub fn new(sample_rate: f32) -> Self {
        let nodes = || Vec::with_capacity(Stage::ALL.len());
        let mut playing = nodes();
        playing.extend(Stage::ALL.map(Node::first));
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
            groups: Vec::new(),
            old_groups: Vec::new(),
            sources: Sources::new(sample_rate),
            settling: false,
            latency: 0,
            fader: Fader::new(sample_rate),
            heard: Fader::new(sample_rate),
            gains: std::array::from_fn(|_| Smooth::new(sample_rate, 20.0)),
            wait: Tap::new(sample_rate),
            peak: 0.0,
        }
    }

    /// The most [`prepare`](Self::prepare) can return without any copies.
    pub fn longest_latency(&self) -> usize {
        self.longest_latencies().iter().sum()
    }

    /// Of the first of each effect.
    pub fn longest_latencies(&self) -> [usize; Stage::ALL.len()] {
        Stage::ALL.map(|stage| self.slots.get(stage).longest_latency())
    }

    /// Takes over the copies in the plan and leaves there what they replace, except for those
    /// that must fade out first: see [`hand_back`](Self::hand_back).
    pub fn take_over(&mut self, plan: &mut LayerPlan) {
        if !self.heard.is_off() {
            for copy in &mut plan.copies {
                copy.slot.get_mut().switch_off();
            }
        } else {
            plan.groups.iter_mut().for_each(Group::reset);
        }
        // Handed back empty with the last plan.
        swap(&mut self.old_groups, &mut plan.old_groups);
        for mut group in self.groups.drain(..) {
            match plan.groups.iter_mut().find(|newer| newer.holder == group.holder) {
                Some(newer) => {
                    group.renew(newer);
                    swap(&mut group, newer);
                    self.old_groups.push(group);
                }
                None => plan.groups.push(group),
            }
        }
        swap(&mut self.groups, &mut plan.groups);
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
            swap(&mut self.old_groups, &mut plan.old_groups);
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

    pub fn source_values(&self) -> Values {
        self.sources.now()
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
        if !(watched || self.is_moved(settings)) || (!settings.on && self.heard.is_off()) {
            return;
        }
        let values = self.sources.advance(&settings.sources, macros, input, tempo, watched);
        settings.presence = layer_presence(&settings.sources, &values);
        for (id, knobs) in &self.moved {
            let (on, moved) = knobs.read(&values, tempo);
            match id {
                EffectId::First(_) => settings.set(on, moved),
                EffectId::Copy(key) => {
                    if let Some(copy) = self.copies.iter_mut().find(|copy| copy.key == *key) {
                        (copy.on, copy.settings) = (on, moved);
                    }
                }
            }
        }
    }

    /// Takes over what decides the latency, and returns it in samples.
    pub fn prepare(&mut self, settings: &LayerSettings) -> usize {
        if !settings.on {
            // What it rings out with stays where it was.
            return self.latency;
        }
        // Those on their way out no longer count, just like effects that are switched off.
        // Neither does a subchain whose holder is off.
        self.update_wanted(&settings.order);
        let on = |node: &Node| is_on(&self.copies, settings, node.id);
        let latency = |node: &Node| match node.id {
            EffectId::First(stage) => self.slots.latency(stage, settings),
            EffectId::Copy(key) => find(&self.copies, key).map_or(0, EffectCopy::latency),
        };
        let mut late = 0;
        for (index, node) in
            self.wanted.iter().enumerate().filter(|(_, node)| node.holder.is_none())
        {
            let members = || {
                let following = self.wanted[index + 1..].iter();
                let members = following.take_while(|member| member.holder == Some(node.id));
                members.map(latency).sum::<usize>()
            };
            let group = self.groups.iter_mut().find(|group| group.holder == node.id);
            if let Some(path) = group.and_then(|group| group.path.as_mut()) {
                path.open = on(node).then_some(index);
                path.late = late + members();
                continue;
            }
            late += latency(node) + if on(node) { members() } else { 0 };
            if let Some(last_only) =
                brings_back(&self.copies, settings, node.id).filter(|_| on(node))
            {
                while let Some(group) = last_open(&self.groups, |_| true) {
                    late = late.max(close(&mut self.groups[group]));
                    if last_only {
                        break;
                    }
                }
            }
        }
        while let Some(group) = last_open(&self.groups, |_| true) {
            late = late.max(close(&mut self.groups[group]));
        }
        self.latency = late;
        self.latency
    }

    /// Whether an effect that can sound on forever is on, or a source may switch one on.
    pub fn rings(&self, settings: &LayerSettings) -> bool {
        let starts = |copy: &EffectCopy| copy.on && echoes(copy.knobs.stage());
        let is_on = settings.delay.0 || settings.reverb.0 || self.copies.iter().any(starts);
        (settings.on && (is_on || self.is_moved(settings))) || self.has_echoes()
    }

    /// Whether echoes are heard, or may be any moment.
    fn has_echoes(&self) -> bool {
        let sounds = |copy: &EffectCopy| echoes(copy.knobs.stage()) && !copy.slot.get().is_off();
        !self.slots.delay.is_off() || !self.slots.reverb.is_off() || self.copies.iter().any(sounds)
    }

    /// The settings to ring out with after the layer was switched off: the echoes are switched off
    /// too, which lets them end by themselves, and so is what comes before them and gets nothing
    /// any more. What comes after them goes on, or they would sound different all of a sudden.
    fn ring_out(&mut self, settings: &mut LayerSettings) {
        let mut is_behind = false;
        for node in &self.playing {
            let Some(stage) = stage_of(&self.copies, node.id) else { continue };
            is_behind |= echoes(stage)
                && match node.id {
                    EffectId::First(stage) => !self.slots.get(stage).is_off(),
                    EffectId::Copy(key) => {
                        find(&self.copies, key).is_some_and(|copy| !copy.slot.get().is_off())
                    }
                };
            // The echoes may come from in there.
            let holds = matches!(stage, Stage::Split | Stage::Return)
                || self.groups.iter().any(|group| group.holder == node.id);
            // The synth plays by the guitar itself, whatever reaches it.
            let goes_on = (is_behind && stage != Stage::SynthVoice) || holds;
            if goes_on && !echoes(stage) {
                continue;
            }
            match node.id {
                EffectId::First(stage) => settings.switch_off(stage),
                EffectId::Copy(key) => {
                    let copy = self.copies.iter_mut().find(|copy| copy.key == key);
                    copy.into_iter().for_each(|copy| copy.on = false);
                }
            }
        }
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
        for (id, knobs) in &self.moved {
            let Some(cycle) = knobs.cycle(tempo) else { continue };
            let slot = match id {
                EffectId::First(stage) => self.slots.get_mut(*stage),
                EffectId::Copy(key) => match self.copies.iter_mut().find(|copy| copy.key == *key) {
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
    /// sound until the slowest layer has caught up. One that is switched off lets its echoes end.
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
        self.heard.set(settings.on || self.has_echoes());
        if self.heard.is_off() {
            self.switch_off(settings, waiting);
            return;
        }

        let mut frames = [[0.0; 2]; BLOCK];
        let frames = &mut frames[..heard.frames.len()];
        frames.copy_from_slice(heard.frames);
        for frame in frames.iter_mut() {
            let amount = self.fader.next();
            *frame = frame.map(|sample| sample * amount);
        }
        if self.fader.is_off() {
            let mut settings = settings.clone();
            self.ring_out(&mut settings);
            self.run_effects(&settings, heard, frames);
        } else {
            self.run_effects(settings, heard, frames);
        }

        let level = if audible { db_to_gain(settings.level_db) } else { 0.0 };
        let level = level * settings.presence;
        // The middle leaves both sides as they are.
        let sides = [(1.0 - settings.pan).min(1.0), (1.0 + settings.pan).min(1.0)];
        for (gain, side) in self.gains.iter_mut().zip(sides) {
            gain.set(level * side);
        }
        // A layer that is fading out no longer counts towards the latency.
        let wait = latency.saturating_sub(self.latency);
        self.peak = 0.0;
        for (frame, mix) in frames.iter().zip(mix) {
            let amount = self.heard.next();
            self.wait.advance(wait);
            let channels = waiting.iter_mut().zip(&mut self.gains);
            for ((sample, mix), (line, gain)) in frame.iter().zip(mix).zip(channels) {
                // Fading only what comes out would let the sound start with a click after the wait.
                line.push(sample * amount);
                let sound = self.wait.read(line) * amount * gain.next();
                self.peak = self.peak.max(sound.abs());
                *mix += sound;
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
            let is_on = |node: Node| is_on(&self.copies, settings, node.id);
            find_moves(&self.playing, &self.wanted, is_on, &mut self.moves);
            let is_off = |node: &Node| match node.id {
                EffectId::First(stage) => self.slots.get(stage).is_off(),
                EffectId::Copy(key) => {
                    find(&self.copies, key).is_none_or(|copy| copy.slot.get().is_off())
                }
            };
            moving =
                self.playing.iter().zip(&self.moves).any(|(node, to)| to.held && !is_off(node));
        }
        if !moving {
            self.settle();
        }

        self.route(settings, moving);

        // How far the sound has fallen behind the input by the time it reaches an effect.
        let mut late = 0;
        let mut index = 0;
        while index < self.playing.len() {
            let id = self.playing[index].id;
            let following = self.playing[index + 1..].iter();
            let members = following.take_while(|node| node.holder == Some(id)).count();
            if brings_back(&self.copies, settings, id).is_some() {
                late = self.rejoin(Some(id), settings, late, frames);
            }
            late += match self.groups.iter().position(|group| group.holder == id) {
                Some(group) if self.groups[group].path.is_some() => {
                    self.run_path(group, index, members, moving, settings, heard, late, frames);
                    0
                }
                Some(group) => {
                    self.run_group(group, index, members, moving, settings, heard, late, frames)
                }
                None => self.run_node(index, moving, false, settings, heard, late, frames),
            };
            index += 1 + members;
        }
        self.rejoin(None, settings, late, frames);
    }

    /// Finds the return each path comes back at. Where that changes, the path falls silent first.
    fn route(&mut self, settings: &LayerSettings, moving: bool) {
        for group in &mut self.groups {
            let Some(path) = &group.path else { continue };
            let place = self.playing.iter().position(|node| node.id == group.holder);
            let plays = |index: usize| {
                let is_held = moving && self.moves[index].held;
                is_on(&self.copies, settings, self.playing[index].id) && !is_held
            };
            let mut on = false;
            if let Some(place) = place {
                // Those split off later come back first.
                let mut later = 0;
                let mut joins = None;
                for (index, node) in self.playing.iter().enumerate().skip(place + 1) {
                    if node.holder.is_some() || !plays(index) {
                        continue;
                    }
                    if stage_of(&self.copies, node.id) == Some(Stage::Split) {
                        later += 1;
                    } else if let Some(last_only) = brings_back(&self.copies, settings, node.id) {
                        if !last_only || later == 0 {
                            joins = Some(node.id);
                            break;
                        }
                        later -= 1;
                    }
                }
                on = plays(place);
                if path.joins != joins {
                    if group.is_off()
                        && let Some(path) = &mut group.path
                    {
                        path.joins = joins;
                    } else {
                        on = false;
                    }
                }
            }
            group.switch(on);
        }
    }

    /// Sends the sound at a split down its path as well.
    #[expect(clippy::too_many_arguments, reason = "the state of one block")]
    fn run_path(
        &mut self,
        group: usize,
        index: usize,
        members: usize,
        moving: bool,
        settings: &LayerSettings,
        heard: &Heard,
        late: usize,
        frames: &mut [Frame],
    ) {
        // Only its switch, for the order to know when it has fallen silent.
        self.run_node(index, moving, false, settings, heard, late, frames);
        let subchain = index + 1..index + 1 + members;
        let is_off = self.groups[group].is_off();
        let mut sent = [[0.0; 2]; BLOCK];
        let sent = &mut sent[..frames.len()];
        sent.copy_from_slice(frames);
        let mut path_late = late;
        if is_off {
            self.silence(subchain);
        } else {
            for index in subchain {
                path_late += self.run_node(index, moving, false, settings, heard, path_late, sent);
            }
        }
        if let Some(path) = &mut self.groups[group].path {
            if is_off {
                path.forget();
            }
            path.frames[..sent.len()].copy_from_slice(sent);
            path.late = path_late;
            path.open = Some(index);
        }
    }

    /// Adds up the paths that come back at this return, or at the end all that are left. Returns
    /// how late the sound is then.
    fn rejoin(
        &mut self,
        at: Option<EffectId>,
        settings: &LayerSettings,
        mut late: usize,
        frames: &mut [Frame],
    ) -> usize {
        while let Some(group) = last_open(&self.groups, |joins| at.is_none() || joins == at) {
            let own = match self.groups[group].holder {
                EffectId::First(_) => &settings.split.1,
                EffectId::Copy(key) => match find(&self.copies, key).map(|copy| &copy.settings) {
                    Some(EffectSettings::Split(own)) => own,
                    _ => &settings.split.1,
                },
            };
            late = self.groups[group].rejoin(own, late, frames);
        }
        late
    }

    /// Stops the effects of a subchain that isn't heard.
    fn silence(&mut self, subchain: std::ops::Range<usize>) {
        for node in &self.playing[subchain] {
            if let EffectId::Copy(key) = node.id
                && let Some(copy) = self.copies.iter_mut().find(|copy| copy.key == key)
            {
                copy.slot.get_mut().switch_off();
            }
        }
    }

    /// Runs an effect with its subchain, the nodes that follow it. Returns the delay both add.
    #[expect(clippy::too_many_arguments, reason = "the state of one block")]
    fn run_group(
        &mut self,
        group: usize,
        index: usize,
        members: usize,
        moving: bool,
        settings: &LayerSettings,
        heard: &Heard,
        late: usize,
        frames: &mut [Frame],
    ) -> usize {
        let id = self.playing[index].id;
        let held = moving && self.moves[index].held;
        let subchain = index + 1..index + 1 + members;
        if !self.groups[group].switch(is_on(&self.copies, settings, id) && !held) {
            self.groups[group].pass(frames);
            self.silence(subchain);
            // The holder's own slot has faded along, and starts over the next time.
            return self.run_node(index, moving, false, settings, heard, late, frames);
        }
        let mut before = [[0.0; 2]; BLOCK];
        let before = &mut before[..frames.len()];
        before.copy_from_slice(frames);
        let is_empty = members == 0;
        let mut latency = self.run_node(index, moving, !is_empty, settings, heard, late, frames);
        for index in subchain {
            let late = late + latency;
            latency += self.run_node(index, moving, false, settings, heard, late, frames);
        }
        let mix = match id {
            EffectId::First(stage) => settings.mix(stage),
            EffectId::Copy(key) => find(&self.copies, key).and_then(|copy| copy.settings.mix()),
        };
        self.groups[group].blend(is_empty, mix, latency, before, frames);
        latency
    }

    /// Runs one effect, `alone` without its own mix. Returns the delay it adds.
    #[expect(clippy::too_many_arguments, reason = "the state of one block")]
    fn run_node(
        &mut self,
        index: usize,
        moving: bool,
        alone: bool,
        settings: &LayerSettings,
        heard: &Heard,
        late: usize,
        frames: &mut [Frame],
    ) -> usize {
        let held = moving && self.moves[index].held;
        match self.playing[index].id {
            EffectId::First(stage) => {
                self.slots.get_mut(stage).listen(heard, late, frames.len());
                self.slots.process(stage, held, alone, settings, frames);
                self.slots.latency(stage, settings)
            }
            EffectId::Copy(key) => {
                let Some(copy) = self.copies.iter_mut().find(|copy| copy.key == key) else {
                    return 0;
                };
                copy.slot.get_mut().listen(heard, late, frames.len());
                copy.slot.process(copy.on, held, alone, &copy.settings, frames);
                if is_placed(&self.places, key) { copy.latency() } else { 0 }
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
            let behind =
                self.places.iter().filter(|place| place.holder.is_none() && place.after == stage);
            let first = stage.map(EffectId::First).into_iter();
            for id in first.chain(behind.map(|place| EffectId::Copy(place.key))) {
                self.wanted.push(Node { id, holder: None });
                let held = self.places.iter().filter(|place| place.holder == Some(id));
                self.wanted.extend(
                    held.map(|place| Node { id: EffectId::Copy(place.key), holder: place.holder }),
                );
            }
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
            let gone = |group: &mut Group| match group.holder {
                EffectId::First(_) => false,
                EffectId::Copy(key) => !is_placed(&self.places, key),
            };
            self.old_groups.extend(self.groups.extract_if(.., gone));
            self.settling = false;
        }
    }

    /// Raises `most` to what the last run of frames was turned down by. Copies keep it themselves.
    pub fn measure(&self, most: &mut Reduction) {
        if !self.slots.gate.is_off() {
            let gate = self.slots.gate.effect();
            most.gate_db = most.gate_db.max(gate.peak_reduction_db);
            most.gate_heard = most.gate_heard.max(gate.heard);
        }
        if !self.slots.compressor.is_off() {
            let reduction = self.slots.compressor.effect().peak_reduction_db;
            most.compressor_db = most.compressor_db.max(reduction);
        }
        for copy in &self.copies {
            let reduction = match &copy.slot {
                CopySlot::Gate(slot) if !slot.is_off() => {
                    copy.knobs.show_heard(slot.effect().heard);
                    slot.effect().peak_reduction_db
                }
                CopySlot::Compressor(slot) if !slot.is_off() => slot.effect().peak_reduction_db,
                _ => continue,
            };
            copy.knobs.show_reduction(reduction);
        }
    }

    /// Lets the echoes of the sound it plays ring out as they are once another one arrives.
    pub fn change_sound(&mut self) {
        self.each_slot(|slot| slot.change_sound());
    }

    /// Stops at once and forgets all sound. The layer starts over with a fade.
    pub fn switch_off(&mut self, settings: &LayerSettings, waiting: &mut [DelayLine; 2]) {
        self.each_slot(|slot| slot.switch_off());
        self.groups.iter_mut().for_each(Group::switch_off);
        self.update_wanted(&settings.order);
        self.settle();
        self.fader.switch_off();
        self.heard.switch_off();
        self.sources.reset();
        self.forget(waiting);
        self.peak = 0.0;
    }

    pub fn reset(&mut self, waiting: &mut [DelayLine; 2]) {
        self.each_slot(|slot| slot.reset());
        self.groups.iter_mut().for_each(Group::reset);
        self.fader.reset();
        self.heard.reset();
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

/// Whether an effect goes on after the sound that came in.
fn echoes(stage: Stage) -> bool {
    matches!(stage, Stage::Delay | Stage::Reverb)
}

fn stage_of(copies: &[EffectCopy], id: EffectId) -> Option<Stage> {
    match id {
        EffectId::First(stage) => Some(stage),
        EffectId::Copy(key) => find(copies, key).map(|copy| copy.knobs.stage()),
    }
}

/// Whether an effect is a return, and if so, whether it only brings back the last path.
fn brings_back(copies: &[EffectCopy], settings: &LayerSettings, id: EffectId) -> Option<bool> {
    match id {
        EffectId::First(Stage::Return) => Some(settings.rejoin.1.last_only),
        EffectId::First(_) => None,
        EffectId::Copy(key) => match &find(copies, key)?.settings {
            EffectSettings::Return(own) => Some(own.last_only),
            _ => None,
        },
    }
}

/// The path split off last of those still on their way that come back at the right place.
fn last_open(groups: &[Group], is_wanted: impl Fn(Option<EffectId>) -> bool) -> Option<usize> {
    let open = groups.iter().enumerate().filter_map(|(index, group)| {
        let path = group.path.as_ref().filter(|path| is_wanted(path.joins))?;
        path.open.map(|place| (place, index))
    });
    open.max().map(|(_, index)| index)
}

/// Marks a path as back, and returns how late it is.
fn close(group: &mut Group) -> usize {
    group.path.as_mut().map_or(0, |path| {
        path.open = None;
        path.late
    })
}

fn is_placed(places: &[Place], key: Key) -> bool {
    places.iter().any(|place| place.key == key)
}

fn is_on(copies: &[EffectCopy], settings: &LayerSettings, id: EffectId) -> bool {
    match id {
        EffectId::First(stage) => settings.is_on(stage),
        EffectId::Copy(key) => find(copies, key).is_some_and(|copy| copy.on),
    }
}
