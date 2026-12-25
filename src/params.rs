use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

use nice_plug::plugin::ParamValue;
use nice_plug::prelude::*;

use crate::dsp::auto_level::{AutoLevelSettings, Found};
use crate::dsp::catch::CatchControl;
use crate::dsp::chain::Settings;
use crate::dsp::copies::{Knobs, Moved, Owner, Placed, Publisher, Within};
use crate::dsp::looper::{LoopControl, LooperSettings};
use crate::dsp::modulation::{MovedKnobs, Source};
use crate::dsp::report::ReportControl;
use crate::dsp::resample::resample_loop;
use crate::dsp::subchain::Amount;
use crate::dsp::{
    AcousticKind, AcousticSettings, AmpKind, AmpSettings, AutotuneSettings, Bell, BodyKind,
    CabinetKind, CabinetSettings, Capture, ChorusKind, ChorusSettings, CompressorKind,
    CompressorSettings, Convolver, CrusherSettings, Cut, Cycles, DelayKind, DelaySettings,
    DriveKind, DriveSettings, EffectSettings, EqSettings, FlangerKind, FlangerSettings,
    GateSettings, GlitchMode, GlitchSettings, HIGHEST_CUT, HIGHEST_CUT_HZ, Handover, Harmonic,
    LAYERS, LONGEST_DOUBLE_MS, LOWEST_CUT, LayerSettings, LimiterSettings, MAX_DELAY_SECONDS,
    MOST_ALIGN_MS, Mic, MicKind, ModulatorSettings, OctaveSettings, Order, PhaserKind,
    PhaserSettings, PitchKind, PitchSettings, Range, Restart, ReturnSettings, ReverbKind,
    ReverbSettings, RingModSettings, RingMode, RotarySettings, RotarySpeed, STEPS, Scale,
    SequencerSettings, Shifting, SplitSettings, Stage, Steps, SustainerSettings, SwellSettings,
    SynthVoiceSettings, TremoloKind, TremoloSettings, VocoderSettings, Voice, WahKind, WahMover,
    WahSettings, Wave, WidthKind, WidthSettings, convolver, on_heap,
};
use crate::files::{self, FileSlot};
use crate::mix::Track;
use crate::modulation::{
    Assignment, KnobMoves, LfoLength, MacroParams, MovedEffect, SourceParams, Target, copy_number,
    read_assignments, write_assignments,
};
use crate::pedal::PedalParams;
use crate::triggers::TriggersParams;
use crate::wav;

/// The ids are stored in projects and presets: changing one loses that setting for existing users.
/// New settings must default to how the plugin sounded without them, so old projects stay the same.
pub struct EightfoldParams {
    pub bypass: BoolParam,
    pub trim: TrimParams,
    pub auto_level: AutoLevelParams,
    /// Its place in Mercy Mix.
    pub track: Arc<Track>,
    pub catch: Arc<CatchControl>,
    /// What was wrong with the last take.
    pub report: ReportControl,
    /// Whether nobody did anything with it yet. Projects from before this was kept aren't new.
    pub is_new: AtomicBool,
    pub limiter: LimiterParams,
    pub looper: LooperParams,
    pub tempo: TempoParams,
    pub pedal: PedalParams,
    pub macros: MacroParams,
    /// Shared with the effects whose knobs are moved.
    pub layers: Arc<[LayerParams; LAYERS]>,
    /// The sound each layer was last given, by name, or empty. Only the window uses it.
    sounds: Mutex<[String; LAYERS]>,
    copies: Mutex<Copies>,
    /// Which first effects each layer's chain shows, one bit each. Those that are only switched off
    /// for now stay in it. Only the window uses it.
    shown: [AtomicU64; LAYERS],
    /// Moves whenever the window changes what the host doesn't know, so that it saves the state for
    /// its undo. Changes nothing by itself. Hidden, it would be read-only like the places.
    pub edits: IntParam,
    /// The threads that load files. None may outlive the plugin, whose code they run.
    loading: Mutex<Vec<JoinHandle<()>>>,
}

/// How far [`EightfoldParams::edits`] counts before it starts over.
pub const EDITS: i32 = 1_000;

/// Any one effect of a layer: the first of its kind, or a copy.
#[derive(Clone)]
pub enum Link {
    First(Stage),
    Copy(Arc<EffectParams>),
}

impl PartialEq for Link {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::First(a), Self::First(b)) => a == b,
            (Self::Copy(a), Self::Copy(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl Link {
    /// Switched on, with its knobs at their defaults.
    pub fn new_copy(stage: Stage) -> Self {
        let knobs = EffectParams::new(stage);
        // SAFETY: the knobs were just made, and nothing else uses them yet.
        unsafe { knobs.switch().as_ptr()._internal_set_normalized_value(1.0) };
        Self::Copy(Arc::new(knobs))
    }

    /// A copy with the same settings and files.
    pub fn duplicate(&self, layer: &LayerParams) -> Self {
        let copy = Self::new_copy(self.stage());
        let all = |link: &Self| {
            let switch = link.switch(layer).as_ptr();
            link.knobs(layer).into_iter().map(|(_, param)| param).chain([switch]).collect()
        };
        let (to, from): (Vec<ParamPtr>, Vec<ParamPtr>) = (all(&copy), all(self));
        for (to, from) in to.into_iter().zip(from) {
            // SAFETY: both effects are alive, and nothing else uses the new one yet.
            unsafe { to._internal_set_normalized_value(from.unmodulated_normalized_value()) };
        }
        for (to, from) in copy.files(layer).iter().zip(self.files(layer)) {
            to.choose(&from.path());
        }
        copy
    }

    pub fn stage(&self) -> Stage {
        match self {
            Self::First(stage) => *stage,
            Self::Copy(knobs) => knobs.stage(),
        }
    }

    pub fn is_copy(&self) -> bool {
        matches!(self, Self::Copy(_))
    }

    pub fn switch<'a>(&'a self, layer: &'a LayerParams) -> &'a BoolParam {
        match self {
            Self::First(stage) => layer.switch(*stage),
            Self::Copy(knobs) => knobs.switch(),
        }
    }

    pub fn files(&self, layer: &LayerParams) -> Vec<Arc<FileSlot>> {
        match self {
            Self::First(stage) => layer.files_of(*stage),
            Self::Copy(knobs) => knobs.files(),
        }
    }

    /// Its settings but for the switch, by the ids of the first layer.
    pub fn knobs(&self, layer: &LayerParams) -> Vec<(String, ParamPtr)> {
        let prefix = stage_prefix(self.stage());
        let map = match self {
            Self::First(_) => layer.param_map(),
            Self::Copy(knobs) => knobs.params().param_map(),
        };
        map.into_iter()
            .filter(|(id, ..)| {
                id.strip_prefix(prefix).is_some_and(|rest| rest != "on" && rest != "pl")
            })
            .map(|(id, param, _)| (id, param))
            .collect()
    }
}

/// An effect beyond the first of its kind, and what it comes after: the first of an effect, or
/// the start of the layer.
#[derive(Clone)]
pub struct CopyParams {
    pub knobs: Arc<EffectParams>,
    pub after: Option<Stage>,
    /// The subchain it is in, instead of a place of its own in the layer.
    pub within: Option<Subchain>,
    /// Which copy of the layer this is, wherever it goes. Assignments and saved states know it by
    /// that.
    number: u32,
}

/// The subchain of an effect: copies that work on nothing but its sound, in the order they are
/// listed in. An effect in a subchain has none itself.
#[derive(Clone)]
pub struct Subchain {
    pub holder: Link,
    /// How much of it is heard, for holders without a mix of their own. All in it share this one.
    pub blend: Arc<FloatParam>,
}

impl Subchain {
    pub fn new(holder: Link, blend: f32) -> Self {
        let param = percent("Subchain Mix", 1.0);
        let blend = param.preview_normalized(blend);
        // SAFETY: it was just made, and nothing else uses it yet.
        unsafe { param.as_ptr()._internal_set_normalized_value(blend) };
        Self { holder, blend: Arc::new(param) }
    }
}

impl Amount for FloatParam {
    fn get(&self) -> f32 {
        self.value()
    }
}

/// What a copy has for a number until [`EightfoldParams::set_copies`] gives it one.
const UNNUMBERED: u32 = u32::MAX;

impl CopyParams {
    pub fn new(knobs: Arc<EffectParams>, after: Option<Stage>) -> Self {
        Self { knobs, after, within: None, number: UNNUMBERED }
    }

    pub fn new_within(knobs: Arc<EffectParams>, subchain: Subchain) -> Self {
        Self { within: Some(subchain), ..Self::new(knobs, None) }
    }

    /// The same copy for another layer or beside those there, where it gets a new number.
    pub fn unnumbered(self) -> Self {
        Self { number: UNNUMBERED, ..self }
    }

    pub fn is_within(&self, holder: &Link) -> bool {
        self.within.as_ref().is_some_and(|within| within.holder == *holder)
    }

    pub fn number(&self) -> u32 {
        self.number
    }

    pub fn stage(&self) -> Stage {
        self.knobs.stage()
    }
}

/// The moved knobs of an effect, by the copy it is, if it is one.
type MovedParams = (Option<u32>, Arc<EffectParams>);

/// The most copies that play in one layer, and in all of them. That is far more than a processor
/// core has time for if they are heavy, and light ones stay useful up to here. All of them take
/// under 200 MB at 48 kHz, even if every one is the effect that needs the most.
const MOST_IN_LAYER: usize = 32;
const MOST_COPIES: usize = 64;
/// The most captures loaded at once. Half of these keep a core busy.
const MOST_CAPTURES: usize = 8;

/// What is saved besides the host parameters, and how the audio thread gets it.
#[derive(Default)]
struct Copies {
    layers: [Vec<CopyParams>; LAYERS],
    /// Also those to copies that are gone, which may be brought back.
    assignments: [Vec<Assignment>; LAYERS],
    /// What the effects with assignments play with.
    moved: [Vec<MovedParams>; LAYERS],
    /// None until the plugin is ready to play.
    publisher: Option<Publisher>,
}

impl Copies {
    fn publish(&mut self, layers: &Arc<[LayerParams; LAYERS]>) {
        if self.publisher.is_none() {
            return;
        }
        let moved = std::array::from_fn(|layer| self.move_knobs(layers, layer));
        let copies = std::array::from_fn(|layer| {
            let playing = self.playing(layer);
            let owner = |link: &Link| match link {
                Link::First(stage) => Some(Owner::First(*stage)),
                Link::Copy(knobs) => {
                    let index = playing.iter().position(|copy| Arc::ptr_eq(&copy.knobs, knobs));
                    index.map(Owner::Copy)
                }
            };
            let placed = |copy: &CopyParams| Placed {
                knobs: copy.knobs.clone(),
                after: copy.after,
                within: copy.within.as_ref().and_then(|within| {
                    Some(Within { holder: owner(&within.holder)?, blend: within.blend.clone() })
                }),
            };
            playing.iter().map(placed).collect()
        });
        if let Some(publisher) = &mut self.publisher {
            publisher.publish(&copies, moved);
        }
    }

    /// The copies of a layer without those beyond the limits. Saved projects and sounds may have
    /// more, which stay in the chain, silent, so that nothing gets lost.
    fn playing(&self, layer: usize) -> Vec<CopyParams> {
        let count =
            |copies: &Vec<CopyParams>, room: usize| copies.len().min(MOST_IN_LAYER).min(room);
        let room = self.layers[..layer]
            .iter()
            .fold(MOST_COPIES, |room, copies| room - count(copies, room));
        let mut playing = self.layers[layer][..count(&self.layers[layer], room)].to_vec();
        // Nothing goes into the subchain of one that doesn't play.
        let there: Vec<Link> = playing.iter().map(|copy| Link::Copy(copy.knobs.clone())).collect();
        playing.retain(|copy| {
            let holder = copy.within.as_ref().map(|within| &within.holder);
            holder.is_none_or(|holder| !holder.is_copy() || there.contains(holder))
        });
        playing
    }

    /// Prepares the effects of a layer that have assignments, and leaves out those that aren't
    /// there.
    fn move_knobs(&mut self, layers: &Arc<[LayerParams; LAYERS]>, layer: usize) -> Vec<Moved> {
        let before = std::mem::take(&mut self.moved[layer]);
        let assignments = &self.assignments[layer];
        let mut all = Vec::new();
        let mut kept = Vec::new();
        let firsts = Stage::ALL.map(|stage| (None, stage));
        let copies = self.playing(layer);
        let copied = copies.iter().map(|copy| (Some(copy.number), copy.stage()));
        for (index, (copy, stage)) in firsts.into_iter().chain(copied).enumerate() {
            let own = assignments.iter().filter(|assignment| assignment.target.copy == copy);
            let own = own.filter(|assignment| assignment.target.stage() == Some(stage));
            if own.clone().next().is_none() {
                continue;
            }
            let files = match index.checked_sub(Stage::ALL.len()) {
                None => layers[layer].files_of(stage),
                Some(index) => copies[index].knobs.files(),
            };
            // Those known already are kept, so the window goes on showing where they are, unless
            // they followed another copy that had the same number.
            let known = before.iter().find(|(of, knobs)| {
                let same = |(a, b): (&Arc<FileSlot>, &Arc<FileSlot>)| Arc::ptr_eq(a, b);
                *of == copy && knobs.stage() == stage && knobs.files().iter().zip(&files).all(same)
            });
            let follower = || match index.checked_sub(Stage::ALL.len()) {
                None => Arc::new(layers[layer].follower(stage)),
                Some(index) => Arc::new(copies[index].knobs.follower()),
            };
            let knobs = known.map_or_else(follower, |(_, knobs)| knobs.clone());
            let (owner, moved) = match index.checked_sub(Stage::ALL.len()) {
                None => {
                    let set = layers[layer].effect(stage);
                    let moved = MovedEffect::new(set, layers.clone(), knobs.clone(), own);
                    (Owner::First(stage), moved)
                }
                Some(index) => {
                    let set = copies[index].knobs.clone();
                    let moved = MovedEffect::new(set.params(), set.clone(), knobs.clone(), own);
                    (Owner::Copy(index), moved)
                }
            };
            if let Some(moved) = moved {
                if known.is_none() {
                    // Where the knobs are set, until the audio thread moves them.
                    moved.read(&[0.0; Source::ALL.len()], 120.0);
                }
                kept.push((copy, knobs));
                all.push(Moved { owner, knobs: Arc::new(moved) });
            }
        }
        self.moved[layer] = kept;
        all
    }

    /// Has the files of all copies that weren't there before loaded for them.
    fn prepare_files(&self, copies: &mut [CopyParams], before: &[CopyParams]) {
        for index in 0..copies.len() {
            let copy = &mut copies[index];
            if before.iter().any(|old| Arc::ptr_eq(&old.knobs, &copy.knobs)) {
                continue;
            }
            // One that was removed may still fade out, and would take what is meant for this one.
            if copy.knobs.files().iter().any(|file| file.is_in_use()) {
                let within = copy.within.take();
                let fresh = read_copies(&write_copies(std::slice::from_ref(copy))).remove(0);
                let old = std::mem::replace(copy, CopyParams { within, ..fresh });
                let new = copy.knobs.clone();
                hand_over(copies, &old.knobs, &new);
            }
            let copy = &copies[index];
            if let Some(publisher) = &self.publisher {
                copy.knobs.files().iter().for_each(|file| file.renew(publisher.sample_rate()));
            }
        }
    }

    /// The number of a copy, or none for the first of an effect. Nothing if it isn't there.
    fn number(&self, layer: usize, link: &Link) -> Option<Option<u32>> {
        match link {
            Link::First(_) => Some(None),
            Link::Copy(knobs) => {
                let copy = self.layers[layer].iter().find(|copy| Arc::ptr_eq(&copy.knobs, knobs));
                copy.map(|copy| Some(copy.number))
            }
        }
    }

    /// Gives a layer these copies, and a number of its own to each that has none yet, or that of
    /// one that was there before, as when it was made from what that one saves.
    fn set(&mut self, layer: usize, mut copies: Vec<CopyParams>) {
        for index in 0..copies.len() {
            let Some(Subchain { holder, .. }) = &copies[index].within else { continue };
            // A holder has a place of its own, or else what is in its subchain gets one.
            let is_there = match holder {
                Link::First(_) => true,
                Link::Copy(knobs) => copies
                    .iter()
                    .any(|copy| Arc::ptr_eq(&copy.knobs, knobs) && copy.within.is_none()),
            };
            let first = copies.iter().find(|copy| copy.is_within(holder));
            copies[index].within = first.filter(|_| is_there).and_then(|copy| copy.within.clone());
        }
        let before = &self.layers[layer];
        let was_there = |copy: &CopyParams| {
            before
                .iter()
                .any(|old| old.number == copy.number && Arc::ptr_eq(&old.knobs, &copy.knobs))
        };
        let mut taken: Vec<u32> =
            copies.iter().filter(|copy| was_there(copy)).map(|copy| copy.number).collect();
        let used = before.iter().chain(&copies).map(|copy| copy.number);
        let assigned = self.assignments[layer].iter().filter_map(|other| other.target.copy);
        let highest = used.chain(assigned).filter(|number| *number != UNNUMBERED).max();
        let mut next = highest.map_or(0, |highest| highest + 1);
        for copy in &mut copies {
            if was_there(copy) {
                continue;
            }
            if copy.number == UNNUMBERED || taken.contains(&copy.number) {
                copy.number = next;
                next += 1;
            }
            taken.push(copy.number);
        }
        self.layers[layer] = copies;
    }
}

impl EightfoldParams {
    pub fn sound_name(&self, layer: usize) -> String {
        self.sounds.lock().unwrap_or_else(|error| error.into_inner())[layer].clone()
    }

    pub fn set_sound_name(&self, layer: usize, name: String) {
        self.sounds.lock().unwrap_or_else(|error| error.into_inner())[layer] = name;
    }

    fn all_copies(&self) -> MutexGuard<'_, Copies> {
        self.copies.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub fn copies(&self, layer: usize) -> Vec<CopyParams> {
        self.all_copies().layers[layer].clone()
    }

    /// Those that were there before play on, and keep their number. The files of new ones are
    /// loaded behind the scenes.
    pub fn set_copies(&self, layer: usize, copies: Vec<CopyParams>) {
        self.set_copies_with_twins(layer, copies, &[]);
    }

    /// Also lets everything that moves the first of each two effects move the second, which may be
    /// one of the new copies.
    pub fn set_copies_with_twins(
        &self,
        layer: usize,
        mut copies: Vec<CopyParams>,
        twins: &[(Link, Link)],
    ) {
        let mut all = self.all_copies();
        let before = all.layers[layer].clone();
        all.prepare_files(&mut copies, &before);
        all.set(layer, copies);
        for (from, to) in twins {
            let (Some(old), Some(new)) = (all.number(layer, from), all.number(layer, to)) else {
                continue;
            };
            let own = all.assignments[layer].iter().filter(|other| other.is_on(from.stage(), old));
            let twins = own.cloned().map(|mut assignment| {
                assignment.target.copy = new;
                assignment
            });
            let twins: Vec<Assignment> = twins.collect();
            all.assignments[layer].extend(twins);
        }
        all.publish(&self.layers);
        drop(all);
        self.load_files();
    }

    /// Whether so many more copies in a layer would play.
    pub fn has_room(&self, layer: usize, more: usize) -> bool {
        let all = self.all_copies();
        all.layers[layer].len() + more <= MOST_IN_LAYER
            && all.layers.iter().map(Vec::len).sum::<usize>() + more <= MOST_COPIES
    }

    /// What is in the subchain of an effect.
    pub fn members(&self, layer: usize, holder: &Link) -> Vec<CopyParams> {
        let mut copies = self.copies(layer);
        copies.retain(|copy| copy.is_within(holder));
        copies
    }

    /// The subchain an effect is in.
    pub fn subchain_with(&self, layer: usize, link: &Link) -> Option<Subchain> {
        let Link::Copy(knobs) = link else { return None };
        let copies = self.copies(layer).into_iter();
        copies.into_iter().find(|copy| Arc::ptr_eq(&copy.knobs, knobs))?.within
    }

    /// Whether an effect is one of the copies beyond the limits, which don't play.
    pub fn is_left_out(&self, layer: usize, link: &Link) -> bool {
        let Link::Copy(knobs) = link else { return false };
        !self.all_copies().playing(layer).iter().any(|copy| Arc::ptr_eq(&copy.knobs, knobs))
    }

    /// Takes away a copy with its subchain and whatever moves their knobs. The first of an effect stays, as it can only
    /// be switched off, but nothing moves it any more.
    pub fn remove(&self, layer: usize, link: &Link) {
        let mut all = self.all_copies();
        let Some(copy) = all.number(layer, link) else { return };
        let gone = |other: &CopyParams| Some(other.number) == copy || other.is_within(link);
        let all_gone = all.layers[layer].iter().filter(|other| gone(other));
        let numbers: Vec<Option<u32>> = all_gone.map(|other| Some(other.number)).collect();
        all.assignments[layer].retain(|other| {
            !other.is_on(link.stage(), copy) && !numbers.contains(&other.target.copy)
        });
        all.layers[layer].retain(|other| !gone(other));
        all.publish(&self.layers);
        drop(all);
        // Its capture may have kept another from being loaded.
        self.load_files();
    }

    /// Replaces a layer's copies along with everything that moves its knobs, by the numbers the
    /// copies come with.
    pub fn set_chain(
        &self,
        layer: usize,
        mut copies: Vec<CopyParams>,
        assignments: Vec<Assignment>,
    ) {
        let mut all = self.all_copies();
        let before = std::mem::take(&mut all.layers[layer]);
        all.prepare_files(&mut copies, &before);
        all.assignments[layer] = assignments;
        all.set(layer, copies);
        all.publish(&self.layers);
        drop(all);
        self.load_files();
    }

    /// What moves the knobs of a layer, also those of copies that are gone.
    pub fn assignments(&self, layer: usize) -> Vec<Assignment> {
        self.all_copies().assignments[layer].clone()
    }

    /// Lets a source move a knob, or changes how far it already does.
    pub fn assign(&self, layer: usize, assignment: Assignment) {
        let mut all = self.all_copies();
        let assignments = &mut all.assignments[layer];
        let same = |other: &&mut Assignment| {
            other.source == assignment.source && other.target == assignment.target
        };
        match assignments.iter_mut().find(same) {
            Some(known) => known.amount = assignment.amount,
            None => assignments.push(assignment),
        }
        all.publish(&self.layers);
    }

    pub fn unassign(&self, layer: usize, source: Source, target: &Target) {
        let mut all = self.all_copies();
        all.assignments[layer].retain(|other| other.source != source || other.target != *target);
        all.publish(&self.layers);
    }

    /// What moves each knob of an effect, its switch included. The window asks once per effect and
    /// frame. The audio thread never waits for it, as it has the knobs without this lock.
    pub fn moves(&self, layer: usize, link: &Link) -> Vec<KnobMoves> {
        let map = match link {
            Link::First(stage) => self.layers[layer].effect(*stage).param_map(),
            Link::Copy(knobs) => knobs.params().param_map(),
        };
        let all = self.all_copies();
        let Some(copy) = all.number(layer, link) else { return Vec::new() };
        let own = |(of, knobs): &&MovedParams| *of == copy && knobs.stage() == link.stage();
        let moved = all.moved[layer].iter().find(own);
        let moved = moved.map(|(_, knobs)| knobs.params().param_map());
        let knobs = map.into_iter().enumerate().map(|(index, (id, param, _))| {
            let target = Target { copy, id };
            let own = all.assignments[layer].iter().filter(|other| other.target == target);
            KnobMoves {
                layer,
                param,
                pulls: own.map(|assignment| (assignment.source, assignment.amount)).collect(),
                // SAFETY: the knobs are borrowed from `all`.
                now: moved.as_ref().map(|map| unsafe { map[index].1.modulated_normalized_value() }),
                target,
            }
        });
        knobs.collect()
    }

    /// The whole chain of a layer in playing order, with the effects that aren't in use. Subchains
    /// follow the effects that hold them.
    pub fn links(&self, layer: usize) -> Vec<Link> {
        let copies = self.copies(layer);
        let mut links = Vec::new();
        for stage in std::iter::once(None).chain(self.layers[layer].order().map(Some)) {
            let behind = copies.iter().filter(|copy| copy.within.is_none() && copy.after == stage);
            let behind = behind.map(|copy| Link::Copy(copy.knobs.clone()));
            for link in stage.map(Link::First).into_iter().chain(behind) {
                let members = copies.iter().filter(|copy| copy.is_within(&link));
                let members: Vec<Link> =
                    members.map(|copy| Link::Copy(copy.knobs.clone())).collect();
                links.push(link);
                links.extend(members);
            }
        }
        links
    }

    pub fn is_shown(&self, layer: usize, stage: Stage) -> bool {
        self.shown[layer].load(Ordering::Relaxed) & bit(stage) != 0
    }

    pub fn show(&self, layer: usize, stage: Stage, shown: bool) {
        if shown {
            self.shown[layer].fetch_or(bit(stage), Ordering::Relaxed);
        } else {
            self.shown[layer].fetch_and(!bit(stage), Ordering::Relaxed);
        }
    }

    /// Gives a new chain its copies and moved knobs, now and whenever they change, and the files of
    /// all effects. Those are loaded on this thread, so a render that starts right away has them.
    pub fn attach(&self, publisher: Publisher) {
        let sample_rate = publisher.sample_rate();
        let mut all = self.all_copies();
        all.publisher = Some(publisher);
        all.publish(&self.layers);
        drop(all);
        let files = self.files();
        files.iter().for_each(|file| file.renew(sample_rate));
        limit_captures(&files);
        files.iter().for_each(|file| file.load());
    }

    fn files(&self) -> Vec<Arc<FileSlot>> {
        let copies = self.all_copies();
        let copied = copies.layers.iter().flatten().flat_map(|copy| copy.knobs.files());
        let first = self.layers.iter().flat_map(LayerParams::files);
        first.chain(copied).chain([self.looper.file.clone()]).collect()
    }

    /// Loads the files chosen since the last time on a thread of its own, for the window.
    pub fn load_files(&self) {
        let mut files = self.files();
        limit_captures(&files);
        files.retain(|file| file.is_waiting());
        if files.is_empty() {
            return;
        }
        let mut loading = self.loading.lock().unwrap_or_else(|error| error.into_inner());
        loading.retain(|thread| !thread.is_finished());
        loading.push(std::thread::spawn(move || files.iter().for_each(|file| file.load())));
    }

    pub fn finish_loading(&self) {
        let mut loading = self.loading.lock().unwrap_or_else(|error| error.into_inner());
        for thread in loading.drain(..) {
            // One that panicked has nothing more to do.
            let _ = thread.join();
        }
    }
}

impl Drop for EightfoldParams {
    fn drop(&mut self) {
        self.finish_loading();
    }
}

/// Refuses the captures beyond the limit. Those that play already come first.
fn limit_captures(files: &[Arc<FileSlot>]) {
    let is_capture = |file: &&Arc<FileSlot>| file.extension == CAPTURES && !file.path().is_empty();
    let mut captures: Vec<_> = files.iter().filter(is_capture).collect();
    captures.sort_by_key(|file| !file.is_ready());
    let why = format!("only {MOST_CAPTURES} captures can play");
    for (index, file) in captures.into_iter().enumerate() {
        file.refuse(if index < MOST_CAPTURES { "" } else { &why });
    }
}

fn bit(stage: Stage) -> u64 {
    1 << stage as u64
}

/// Where the first effects a layer's chain shows are kept in a saved state.
fn shown_key(layer: usize) -> String {
    format!("l{}_shown", layer + 1)
}

/// Puts what was just read into the copies that already play, as far as there are any of the same
/// effect: that with the same number, or else one with the same settings, or any. An undo then only
/// changes what differs, rather than fading everything out and in.
fn keep_playing(mut playing: Vec<CopyParams>, read: Vec<CopyParams>) -> Vec<CopyParams> {
    let text = |copy: &CopyParams| {
        write_copies(&[CopyParams { after: None, within: None, number: 0, ..copy.clone() }])
    };
    let mut kept: Vec<Option<CopyParams>> = vec![None; read.len()];
    for likeness in 0..3 {
        for (kept, read) in kept.iter_mut().zip(&read).filter(|(kept, _)| kept.is_none()) {
            let fits = |copy: &CopyParams| {
                copy.stage() == read.stage()
                    && match likeness {
                        0 => copy.number == read.number,
                        1 => text(copy) == text(read),
                        _ => true,
                    }
            };
            *kept = playing.iter().position(fits).map(|index| {
                let CopyParams { knobs, .. } = playing.remove(index);
                let maps = [&knobs, &read.knobs].map(|knobs| knobs.params().param_map());
                for ((_, param, _), (_, from, _)) in maps[0].iter().zip(&maps[1]) {
                    // SAFETY: both are alive, and each value is stored by one atomic write.
                    unsafe {
                        param._internal_set_normalized_value(from.unmodulated_normalized_value())
                    };
                }
                for (file, from) in knobs.files().iter().zip(read.knobs.files()) {
                    file.choose(&from.path());
                }
                CopyParams { knobs, ..read.clone() }
            });
        }
    }
    let old: Vec<Arc<EffectParams>> = read.iter().map(|copy| copy.knobs.clone()).collect();
    let kept = kept.into_iter().zip(read).map(|(kept, read)| kept.unwrap_or(read));
    let mut kept: Vec<CopyParams> = kept.collect();
    for (index, old) in old.iter().enumerate() {
        let new = kept[index].knobs.clone();
        hand_over(&mut kept, old, &new);
    }
    kept
}

/// Gives the subchain of a copy to the one that takes its place.
fn hand_over(copies: &mut [CopyParams], from: &Arc<EffectParams>, to: &Arc<EffectParams>) {
    for within in copies.iter_mut().filter_map(|copy| copy.within.as_mut()) {
        if within.holder == Link::Copy(from.clone()) {
            within.holder = Link::Copy(to.clone());
        }
    }
}

/// Where a layer's copies are kept in a saved state.
fn copies_key(layer: usize) -> String {
    format!("l{}_copies", layer + 1)
}

/// Where a layer's assignments are kept in a saved state.
fn assignments_key(layer: usize) -> String {
    format!("l{}_moves", layer + 1)
}

/// One line per copy with its number, its effect and the one it comes after, both by the start of
/// their ids, or `in` and the holder of the subchain it is in with its blend, then one for each setting that isn't at its default and one for each file. In a preset,
/// versions that know no copies take these lines for settings they don't know.
pub fn write_copies(copies: &[CopyParams]) -> String {
    let mut text = String::new();
    for copy in copies {
        let number = copy.number;
        let effect = stage_prefix(copy.stage());
        let holder = copy.within.as_ref().and_then(|within| {
            let holder = match &within.holder {
                Link::First(stage) => stage_prefix(*stage).to_owned(),
                Link::Copy(knobs) => {
                    let holder = copies.iter().find(|copy| Arc::ptr_eq(&copy.knobs, knobs))?;
                    format!("c{}", holder.number)
                }
            };
            Some(format!("in {holder} {}", within.blend.unmodulated_plain_value()))
        });
        let after = copy.after.map_or("-", stage_prefix).to_owned();
        let after = holder.unwrap_or(after);
        text += &format!("c{number} {effect} {after}\n");
        for (id, param, _) in copy.knobs.params().param_map() {
            // SAFETY: the knobs are borrowed for the whole call.
            let (now, default, value) = unsafe {
                (
                    param.unmodulated_normalized_value(),
                    param.default_normalized_value(),
                    param.unmodulated_plain_value(),
                )
            };
            if now != default {
                text += &format!("c{number}_{id} {value}\n");
            }
        }
        for line in files::write(copy.knobs.files().iter().map(Arc::as_ref)).lines() {
            text += &format!("c{number}_{line}\n");
        }
    }
    text
}

/// New copies as [`write_copies`] wrote them. Leaves out effects and settings of later versions,
/// and all lines that aren't about copies.
pub fn read_copies(text: &str) -> Vec<CopyParams> {
    let stage = |prefix: &str| Stage::ALL.into_iter().find(|stage| stage_prefix(*stage) == prefix);
    let mut copies: Vec<(&str, CopyParams)> = Vec::new();
    // Holders may come after what is in their subchains.
    let mut held: Vec<(usize, &str, f32)> = Vec::new();
    for line in text.lines() {
        let Some((id, value)) = line.split_once(' ') else { continue };
        // Paths may hold spaces, so they come first.
        let file = id.split_once('_').and_then(|(name, id)| {
            let (_, copy) = copies.iter().find(|(copy, _)| *copy == name)?;
            copy.knobs.files().into_iter().find(|file| file.id == id)
        });
        if let Some(file) = file {
            file.choose(value);
        } else if let Some((effect, after)) = value.split_once(' ') {
            if let Some(effect) = stage(effect) {
                // Beside the first of its kind if it came after an effect only a later version has.
                let after = if after == "-" { None } else { stage(after).or(Some(effect)) };
                let knobs = Arc::new(EffectParams::new(effect));
                let number = copy_number(id).unwrap_or(UNNUMBERED);
                if let Some((holder, blend)) =
                    value.split_once(" in ").and_then(|(_, within)| within.split_once(' '))
                {
                    held.push((copies.len(), holder, blend.trim().parse().unwrap_or(1.0)));
                }
                copies.push((id, CopyParams { knobs, after, within: None, number }));
            }
        } else if let Some((name, id)) = id.split_once('_')
            && let Some((_, copy)) = copies.iter().find(|(copy, _)| *copy == name)
            && let Some(value) = value.trim().parse().ok().filter(|value: &f32| value.is_finite())
        {
            let map = copy.knobs.params().param_map();
            if let Some((_, param, _)) = map.iter().find(|(known, ..)| known == id) {
                // SAFETY: the knobs were just made, and nothing else uses them yet.
                unsafe { param._internal_set_normalized_value(param.preview_normalized(value)) };
            }
        }
    }
    for (index, name, blend) in held {
        let holder = match copies.iter().position(|(id, _)| *id == name) {
            Some(holder) if holder != index => Some(Link::Copy(copies[holder].1.knobs.clone())),
            _ => stage(name).map(Link::First),
        };
        if let Some(holder) = holder {
            let known = copies.iter().find(|(_, copy)| copy.is_within(&holder));
            let known = known.and_then(|(_, copy)| copy.within.clone());
            let copy = &mut copies[index].1;
            copy.within = Some(known.unwrap_or_else(|| Subchain::new(holder, blend)));
            copy.after = None;
        }
    }
    copies.into_iter().map(|(_, copy)| copy).collect()
}

/// Where a layer's sound is kept in a saved state.
fn sound_key(layer: usize) -> String {
    format!("l{}_sound", layer + 1)
}

/// Where the files of a layer's first effects are kept in a saved state.
fn files_key(layer: usize) -> String {
    format!("l{}_files", layer + 1)
}

/// Where the file of the loop is.
const AUTO_LEVEL_KEY: &str = "auto_level";
const TRACK_KEY: &str = "track";
const NEW_KEY: &str = "new";
const LOOP_KEY: &str = "loop_file";
pub const LOOP_FILE: &str = "lp_f1";

/// Where the EQ cuts nothing, and the ends of its curve.
pub const LOWEST_HZ: f32 = 20.0;
pub const HIGHEST_HZ: f32 = 20_000.0;

/// What the ids of settings start with that came after the triggers. They follow all others, as
/// hosts may know the older ones by their number.
const LATER: [&str; 92] = [
    "la_d", "lb_d", "ps_qk", "cb_mt", "cb_di", "cb_m2", "cb_p2", "am_br", "tr_s", "sq_s", "sq_n",
    "cp_ky", "cp_hf", "tr_st", "ly_lo", "ly_hi", "rm_nt", "rm_iv", "rm_fb", "vc_fb", "vc_cl",
    "vc_fm", "ps_p1", "ps_p2", "ps_p3", "ps_ls", "cp_ty", "cp_am", "cp_ar", "ch_ty", "ch_sy",
    "ch_dv", "ch_lc", "ch_tn", "ch_cf", "ch_fb", "ch_st", "ch_fs", "ch_bk", "ch_rp", "ch_dr",
    "ch_ds", "ch_sp", "ps_ty", "ps_o1", "ps_o2", "ps_dr", "ps_tn", "eq_lc", "eq_ls", "eq_m2",
    "eq_f2", "eq_q2", "eq_hc", "eq_hs", "eq_rs", "wh_st", "wh_sy", "wh_dv", "wh_wv", "wh_dr",
    "dr_lo", "dr_qb", "tr_ty", "tr_pt", "tr_ln", "tr_sm", "tr_re", "wh_ty", "wh_mn", "wh_ps",
    "wh_dn", "wh_at", "wh_re", "dl_ty", "dl_lc", "dl_dk", "dl_h2", "dl_hp", "gt_cl", "gt_hd",
    "gt_ky", "wd_ty", "wd_tm", "am_pr", "cb_mc", "sp_", "rt_", "at_", "ac_", "sv_bd", "sv_dy",
];

// SAFETY: the pointers lead to this object's own parameters, which live as long as it does.
unsafe impl Params for EightfoldParams {
    fn param_map(&self) -> Vec<(String, ParamPtr, String)> {
        let group = |name: &str, params: &dyn Params| -> Vec<_> {
            let map = params.param_map().into_iter();
            map.map(|(id, param, _)| (id, param, name.to_owned())).collect()
        };
        let mut map = vec![("bypass".to_owned(), self.bypass.as_ptr(), String::new())];
        map.extend(group("Trim", &self.trim));
        let (mut sources, mut triggers, mut later) = (Vec::new(), Vec::new(), Vec::new());
        for (index, layer) in self.layers.iter().enumerate() {
            let mut params = layer.param_map();
            if index == 0 {
                // Hosts may also know settings by their number, so those from before there were
                // layers stay where they were, and new ones follow them.
                let places = params.iter().position(|(id, ..)| id == PLACES[0].0).unwrap_or(0);
                params.splice(places..places, group("Limiter", &self.limiter));
            } else {
                let number = index + 1;
                for (id, _, group) in &mut params {
                    *id = format!("l{number}_{id}");
                    *group = format!("Layer {number}/{group}").trim_end_matches('/').to_owned();
                }
            }
            let number = format!("l{}_", index + 1);
            let is_later = |id: &str| {
                let id = id.strip_prefix(&number).unwrap_or(id);
                LATER.iter().any(|later| id.starts_with(later))
            };
            later.extend(params.extract_if(.., |(id, ..)| is_later(id)));
            let count =
                |own: &dyn Params| own.param_map().iter().filter(|(id, ..)| !is_later(id)).count();
            // These came after there were layers, one after the other, so they follow all of them.
            triggers.extend(params.split_off(params.len() - count(&layer.triggers)));
            sources.extend(params.split_off(params.len() - count(&layer.sources)));
            map.extend(params);
        }
        map.extend(sources);
        map.extend(group("Macros", &self.macros));
        map.extend(triggers);
        map.extend(later);
        map.extend(group("Looper", &self.looper));
        map.extend(group("Tempo", &self.tempo));
        map.extend(group("Pedal", &self.pedal));
        map.extend(group("Auto Level", &self.auto_level));
        map.push(("edits".to_owned(), self.edits.as_ptr(), String::new()));
        map
    }

    fn serialize_fields(&self) -> BTreeMap<String, String> {
        self.looper.forget_cleared();
        let sounds = self.sounds.lock().unwrap_or_else(|error| error.into_inner());
        let names = sounds.iter().enumerate().map(|(layer, name)| (sound_key(layer), name.clone()));
        let all = self.all_copies();
        let copies = all.layers.iter().enumerate();
        let assignments = all.assignments.iter().enumerate();
        let shown = (0..LAYERS).map(|layer| {
            let stages = Stage::ALL.into_iter().filter(|stage| self.is_shown(layer, *stage));
            (shown_key(layer), stages.map(stage_prefix).collect::<Vec<_>>().join(" "))
        });
        names
            .chain(copies.map(|(layer, copies)| (copies_key(layer), write_copies(copies))))
            .chain(assignments.map(|(layer, all)| (assignments_key(layer), write_assignments(all))))
            .chain(shown)
            .chain(self.layers.iter().enumerate().map(|(index, layer)| {
                (files_key(index), files::write(layer.files().iter().map(Arc::as_ref)))
            }))
            .chain([
                (LOOP_KEY.to_owned(), files::write([&*self.looper.file])),
                (AUTO_LEVEL_KEY.to_owned(), self.auto_level.save()),
                (TRACK_KEY.to_owned(), self.track.save()),
                (NEW_KEY.to_owned(), self.is_new.load(Ordering::Relaxed).to_string()),
            ])
            .collect()
    }

    /// States from before the names, copies, assignments and files were kept have none. The files
    /// are loaded on this thread, so a render that starts right away has them.
    fn deserialize_fields(&self, saved: &BTreeMap<String, String>) {
        let mut sounds = self.sounds.lock().unwrap_or_else(|error| error.into_inner());
        for (layer, name) in sounds.iter_mut().enumerate() {
            *name = saved.get(&sound_key(layer)).cloned().unwrap_or_default();
            let shown = saved.get(&shown_key(layer)).map_or("", String::as_str);
            for stage in Stage::ALL {
                self.show(layer, stage, shown.split(' ').any(|id| id == stage_prefix(stage)));
            }
        }
        let mut all = self.all_copies();
        for (index, layer) in self.layers.iter().enumerate() {
            let text = |key: String| saved.get(&key).map(String::as_str).unwrap_or_default();
            let playing = std::mem::take(&mut all.layers[index]);
            all.assignments[index] = read_assignments(text(assignments_key(index)));
            let mut copies = keep_playing(playing.clone(), read_copies(text(copies_key(index))));
            all.prepare_files(&mut copies, &playing);
            all.set(index, copies);
            let paths = files::parse(text(files_key(index)));
            for file in layer.files() {
                file.choose(paths.get(file.id).map_or("", String::as_str));
            }
        }
        all.publish(&self.layers);
        drop(all);
        let is_new = saved.get(NEW_KEY).is_some_and(|new| new == "true");
        self.is_new.store(is_new, Ordering::Relaxed);
        self.track.restore(saved.get(TRACK_KEY).map_or("", String::as_str));
        self.auto_level.restore(saved.get(AUTO_LEVEL_KEY).map_or("", String::as_str));
        self.looper.forget_cleared();
        // The host's undo comes through here too. It must not take away a loop that is there, which
        // may never have been saved.
        if !self.looper.control.has_loop() {
            let paths = files::parse(saved.get(LOOP_KEY).map_or("", String::as_str));
            self.looper.file.choose(paths.get(self.looper.file.id).map_or("", String::as_str));
        }
        let files = self.files();
        limit_captures(&files);
        files.iter().for_each(|file| file.load());
    }
}

/// One layer's effects and its place in the mix. The first layer has the ids from before there were
/// others, which put their number in front.
#[derive(Params)]
pub struct LayerParams {
    #[nested(group = "Gate")]
    pub gate: GateParams,
    #[nested(group = "EQ")]
    pub eq: EqParams,
    #[nested(group = "Compressor")]
    pub compressor: CompressorParams,
    #[nested(group = "Sustainer")]
    pub sustainer: SustainerParams,
    #[nested(group = "Wah")]
    pub wah: WahParams,
    #[nested(group = "Drive")]
    pub drive: DriveParams,
    #[nested(group = "Crusher")]
    pub crusher: CrusherParams,
    #[nested(group = "Amp")]
    pub amp: AmpParams,
    #[nested(group = "Cabinet")]
    pub cabinet: CabinetParams,
    #[nested(group = "Pitch")]
    pub pitch: PitchParams,
    #[nested(group = "Sequencer")]
    pub sequencer: SequencerParams,
    #[nested(group = "Synth Voice")]
    pub synth_voice: SynthVoiceParams,
    #[nested(group = "Swell")]
    pub swell: SwellParams,
    #[nested(group = "Vocoder")]
    pub vocoder: VocoderParams,
    #[nested(group = "Ring Mod")]
    pub ring_mod: RingModParams,
    #[nested(group = "Modulation")]
    pub modulator: ModulatorParams,
    #[nested(group = "Tremolo")]
    pub tremolo: TremoloParams,
    #[nested(group = "Glitch")]
    pub glitch: GlitchParams,
    #[nested(group = "Delay")]
    pub delay: DelayParams,
    #[nested(group = "Reverb")]
    pub reverb: ReverbParams,
    #[nested(group = "Width")]
    pub width: WidthParams,
    #[nested(group = "Split")]
    pub split: SplitParams,
    #[nested(group = "Return")]
    pub rejoin: ReturnParams,
    #[nested(group = "Autotune")]
    pub autotune: AutotuneParams,
    #[nested(group = "Acoustic")]
    pub acoustic: AcousticParams,
    #[nested(group = "Order")]
    pub places: PlaceParams,
    #[nested(group = "Mix")]
    pub mix: MixParams,
    /// These must stay the last: see [`EightfoldParams::param_map`].
    #[nested]
    pub sources: SourceParams,
    #[nested]
    pub triggers: TriggersParams,
}

/// How a layer sits beside the others.
#[derive(Params)]
pub struct MixParams {
    #[id = "ly_on"]
    pub on: BoolParam,
    #[id = "ly_lv"]
    pub level: FloatParam,
    #[id = "ly_pn"]
    pub pan: FloatParam,
    #[id = "ly_mt"]
    pub mute: BoolParam,
    #[id = "ly_so"]
    pub solo: BoolParam,
    #[id = "ly_lo"]
    pub lowest: FloatParam,
    #[id = "ly_hi"]
    pub highest: FloatParam,
}

impl MixParams {
    pub fn range(&self) -> Range {
        let edge = |knob: &FloatParam, off: f32| Some(knob.value()).filter(|hz| !is_off(*hz, off));
        Range { lowest: edge(&self.lowest, LOWEST_HZ), highest: edge(&self.highest, HIGHEST_HZ) }
    }
}

/// The id of each effect's place in the order, and the effect's name, in the default order.
const PLACES: [(&str, &str); Stage::ALL.len()] = [
    ("gt_pl", "Gate"),
    ("eq_pl", "EQ"),
    ("cp_pl", "Compressor"),
    ("su_pl", "Sustainer"),
    ("wh_pl", "Wah"),
    ("dr_pl", "Drive"),
    ("cr_pl", "Crusher"),
    ("am_pl", "Amp"),
    ("cb_pl", "Cabinet"),
    ("ps_pl", "Pitch"),
    ("sq_pl", "Sequencer"),
    ("sv_pl", "Synth Voice"),
    ("sw_pl", "Swell"),
    ("vc_pl", "Vocoder"),
    ("rm_pl", "Ring Mod"),
    ("ch_pl", "Modulation"),
    ("tr_pl", "Tremolo"),
    ("gl_pl", "Glitch"),
    ("dl_pl", "Delay"),
    ("rv_pl", "Reverb"),
    ("wd_pl", "Width"),
    ("sp_pl", "Split"),
    ("rt_pl", "Return"),
    ("at_pl", "Autotune"),
    ("ac_pl", "Acoustic"),
];

pub fn stage_name(stage: Stage) -> &'static str {
    PLACES[stage as usize].1
}

/// What the ids of an effect's settings start with.
pub fn stage_prefix(stage: Stage) -> &'static str {
    PLACES[stage as usize].0.trim_end_matches("pl")
}

/// Where each effect sits in the chain, counted from 0. Effects with the same place keep their
/// default order, so any values make a valid order, and an effect added to a later version lands
/// beside its default neighbours in older projects.
///
/// Hiding these from the host would also make them read-only to it, and then it need not pass on
/// what the window sets.
pub struct PlaceParams([IntParam; Stage::ALL.len()]);

impl PlaceParams {
    pub fn of(&self, stage: Stage) -> &IntParam {
        &self.0[stage as usize]
    }
}

impl PlaceParams {
    fn new(prefix: &str) -> Self {
        let last = PLACES.len() as i32 - 1;
        Self(std::array::from_fn(|index| {
            let name = format!("{prefix}{} Place", PLACES[index].1);
            IntParam::new(name, index as i32, IntRange::Linear { min: 0, max: last })
                .non_automatable()
        }))
    }
}

// SAFETY: the pointers lead to this object's own parameters, which live as long as it does.
unsafe impl Params for PlaceParams {
    fn param_map(&self) -> Vec<(String, ParamPtr, String)> {
        let ids = PLACES.iter().map(|(id, _)| (*id).to_owned());
        ids.zip(&self.0).map(|(id, param)| (id, param.as_ptr(), String::new())).collect()
    }
}

/// Gives settings that a saved state doesn't know yet their defaults, which sound as if they were
/// not there. The framework would leave them as they are.
pub fn add_missing(saved: &mut BTreeMap<String, ParamValue>) {
    let params = EightfoldParams::default();
    for (id, param, _) in params.param_map() {
        saved.entry(id).or_insert_with(|| {
            // SAFETY: `params` is still alive.
            let default = unsafe { param.default_plain_value() };
            match param {
                ParamPtr::FloatParam(_) => ParamValue::F32(default),
                ParamPtr::BoolParam(_) => ParamValue::Bool(default > 0.5),
                ParamPtr::IntParam(_) | ParamPtr::EnumParam(_) => ParamValue::I32(default as i32),
            }
        });
    }
}

#[derive(Params)]
pub struct TrimParams {
    #[id = "tm_in"]
    pub input: FloatParam,
    #[id = "tm_ou"]
    pub output: FloatParam,
    /// Brings the instrument to the level the effects expect. It belongs to the instrument and
    /// not to the sound, so presets leave it alone.
    #[id = "tm_gn"]
    pub gain: FloatParam,
}

#[derive(Params)]
pub struct GateParams {
    #[id = "gt_on"]
    pub on: BoolParam,
    #[id = "gt_th"]
    pub threshold: FloatParam,
    #[id = "gt_ra"]
    pub ratio: FloatParam,
    #[id = "gt_rg"]
    pub range: FloatParam,
    #[id = "gt_at"]
    pub attack: FloatParam,
    #[id = "gt_re"]
    pub release: FloatParam,
    #[id = "gt_cl"]
    pub close: FloatParam,
    #[id = "gt_hd"]
    pub hold: FloatParam,
    #[id = "gt_ky"]
    pub key: EnumParam<GateKey>,
    /// The most a copy turned the sound down since the window last looked.
    pub reduction_db: AtomicF32,
    /// The loudest sample a copy listened to since then.
    pub heard: AtomicF32,
}

#[derive(Params)]
pub struct EqParams {
    #[id = "eq_on"]
    pub on: BoolParam,
    #[id = "eq_lo"]
    pub low: FloatParam,
    #[id = "eq_lf"]
    pub low_frequency: FloatParam,
    #[id = "eq_md"]
    pub mid: FloatParam,
    #[id = "eq_mf"]
    pub mid_frequency: FloatParam,
    #[id = "eq_mq"]
    pub mid_q: FloatParam,
    #[id = "eq_hi"]
    pub high: FloatParam,
    #[id = "eq_hf"]
    pub high_frequency: FloatParam,
    #[id = "eq_lc"]
    pub low_cut: FloatParam,
    #[id = "eq_ls"]
    pub low_slope: EnumParam<Slope>,
    #[id = "eq_m2"]
    pub second_mid: FloatParam,
    #[id = "eq_f2"]
    pub second_mid_frequency: FloatParam,
    #[id = "eq_q2"]
    pub second_mid_q: FloatParam,
    #[id = "eq_hc"]
    pub high_cut: FloatParam,
    #[id = "eq_hs"]
    pub high_slope: EnumParam<Slope>,
    #[id = "eq_rs"]
    pub resonance: FloatParam,
}

#[derive(Params)]
pub struct SustainerParams {
    #[id = "su_on"]
    pub on: BoolParam,
    #[id = "su_su"]
    pub sustain: FloatParam,
    #[id = "su_bl"]
    pub bloom: FloatParam,
    #[id = "su_hm"]
    pub harmonic: EnumParam<FeedbackHarmonic>,
    #[id = "su_bt"]
    pub bloom_time: FloatParam,
    #[id = "su_fz"]
    pub freeze: BoolParam,
    #[id = "su_fl"]
    pub freeze_level: FloatParam,
}

#[derive(Params)]
pub struct CompressorParams {
    #[id = "cp_on"]
    pub on: BoolParam,
    #[id = "cp_th"]
    pub threshold: FloatParam,
    #[id = "cp_ra"]
    pub ratio: FloatParam,
    #[id = "cp_at"]
    pub attack: FloatParam,
    #[id = "cp_re"]
    pub release: FloatParam,
    #[id = "cp_mk"]
    pub makeup: FloatParam,
    #[id = "cp_mx"]
    pub mix: FloatParam,
    #[id = "cp_sc"]
    pub sidechain_filter: BoolParam,
    #[id = "cp_ky"]
    pub by_sidechain: BoolParam,
    #[id = "cp_hf"]
    pub low_cut: FloatParam,
    #[id = "cp_ty"]
    pub kind: EnumParam<CompressorType>,
    #[id = "cp_am"]
    pub auto_makeup: BoolParam,
    #[id = "cp_ar"]
    pub auto_release: BoolParam,
    /// The most a copy turned the sound down since the window last looked.
    pub reduction_db: AtomicF32,
}

#[derive(Params)]
pub struct WahParams {
    #[id = "wh_on"]
    pub on: BoolParam,
    #[id = "wh_ev"]
    pub envelope: BoolParam,
    #[id = "wh_rt"]
    pub rate: FloatParam,
    #[id = "wh_sn"]
    pub sensitivity: FloatParam,
    #[id = "wh_lo"]
    pub low: FloatParam,
    #[id = "wh_hi"]
    pub high: FloatParam,
    #[id = "wh_rs"]
    pub resonance: FloatParam,
    #[id = "wh_mx"]
    pub mix: FloatParam,
    #[id = "wh_ty"]
    pub kind: EnumParam<WahType>,
    #[id = "wh_mn"]
    pub manual: BoolParam,
    #[id = "wh_ps"]
    pub position: FloatParam,
    #[id = "wh_dn"]
    pub down: BoolParam,
    #[id = "wh_at"]
    pub attack: FloatParam,
    #[id = "wh_re"]
    pub release: FloatParam,
    #[id = "wh_st"]
    pub steep: BoolParam,
    #[id = "wh_sy"]
    pub sync: BoolParam,
    #[id = "wh_dv"]
    pub division: EnumParam<Division>,
    #[id = "wh_wv"]
    pub wave: FloatParam,
    #[id = "wh_dr"]
    pub drive: FloatParam,
}

#[derive(Params)]
pub struct DriveParams {
    #[id = "dr_on"]
    pub on: BoolParam,
    #[id = "dr_ty"]
    pub kind: EnumParam<DriveType>,
    #[id = "dr_dr"]
    pub drive: FloatParam,
    #[id = "dr_tn"]
    pub tone: FloatParam,
    #[id = "dr_lv"]
    pub level: FloatParam,
    #[id = "dr_mx"]
    pub mix: FloatParam,
    #[id = "dr_lc"]
    pub low_cut: FloatParam,
    #[id = "dr_bi"]
    pub bias: FloatParam,
    #[id = "dr_md"]
    pub mid: FloatParam,
    #[id = "dr_lo"]
    pub lows: FloatParam,
    #[id = "dr_qb"]
    pub quiet: FloatParam,
}

#[derive(Params)]
pub struct CrusherParams {
    #[id = "cr_on"]
    pub on: BoolParam,
    #[id = "cr_bt"]
    pub bits: FloatParam,
    #[id = "cr_ds"]
    pub downsample: FloatParam,
    #[id = "cr_mx"]
    pub mix: FloatParam,
    #[id = "cr_fo"]
    pub follow: FloatParam,
    #[id = "cr_tn"]
    pub tone: FloatParam,
}

#[derive(Params)]
pub struct AmpParams {
    #[id = "am_on"]
    pub on: BoolParam,
    #[id = "am_ty"]
    pub kind: EnumParam<AmpType>,
    #[id = "am_gn"]
    pub gain: FloatParam,
    #[id = "am_bs"]
    pub bass: FloatParam,
    #[id = "am_md"]
    pub mid: FloatParam,
    #[id = "am_tr"]
    pub treble: FloatParam,
    #[id = "am_pr"]
    pub presence: FloatParam,
    #[id = "am_ms"]
    pub master: FloatParam,
    #[id = "am_lv"]
    pub level: FloatParam,
    #[id = "am_lc"]
    pub low_cut: FloatParam,
    #[id = "am_br"]
    pub bright: FloatParam,
    #[id = "am_bi"]
    pub bias: FloatParam,
    #[id = "am_sg"]
    pub sag: FloatParam,
    #[id = "am_mx"]
    pub mix: FloatParam,
    pub capture: Loaded<Capture>,
}

#[derive(Params)]
pub struct CabinetParams {
    #[id = "cb_on"]
    pub on: BoolParam,
    #[id = "cb_ty"]
    pub kind: EnumParam<CabinetType>,
    #[id = "cb_pr"]
    pub presence: FloatParam,
    #[id = "cb_mc"]
    pub mic: FloatParam,
    #[id = "cb_mt"]
    pub mic_kind: EnumParam<MicType>,
    #[id = "cb_di"]
    pub distance: FloatParam,
    #[id = "cb_m2"]
    pub second_mic: EnumParam<SecondMic>,
    #[id = "cb_p2"]
    pub second_place: FloatParam,
    #[id = "cb_mx"]
    pub mix: FloatParam,
    #[id = "cb_lc"]
    pub low_cut: FloatParam,
    #[id = "cb_hc"]
    pub high_cut: FloatParam,
    #[id = "cb_bl"]
    pub blend: FloatParam,
    #[id = "cb_l2"]
    pub second: FloatParam,
    #[id = "cb_al"]
    pub align: FloatParam,
    pub responses: [Loaded<Convolver>; 2],
}

/// What the names of captures end in.
const CAPTURES: &str = "nam";

/// A file an effect plays: where it is chosen, and where the effect gets what is in it.
pub struct Loaded<T> {
    pub file: Arc<FileSlot>,
    sent: Arc<Handover<T>>,
}

impl<T> Clone for Loaded<T> {
    fn clone(&self) -> Self {
        Self { file: self.file.clone(), sent: self.sent.clone() }
    }
}

impl<T: Send + 'static> Loaded<T> {
    fn new(
        id: &'static str,
        extension: &'static str,
        build: fn(&[u8], f32) -> Result<T, String>,
    ) -> Self {
        let sent = Arc::<Handover<T>>::default();
        let to = sent.clone();
        let file = FileSlot::new(id, extension, move |path, sample_rate| {
            to.send_loaded(path.map(|path| build(&files::read(path)?, sample_rate)))
        });
        Self { file: Arc::new(file), sent }
    }
}

#[derive(Params)]
pub struct PitchParams {
    #[id = "ps_on"]
    pub on: BoolParam,
    #[id = "ps_st"]
    pub semitones: FloatParam,
    #[id = "ps_fn"]
    pub fine: FloatParam,
    #[id = "ps_mx"]
    pub mix: FloatParam,
    #[id = "ps_py"]
    pub poly: BoolParam,
    #[id = "ps_qk"]
    pub fast: BoolParam,
    #[id = "ps_s2"]
    pub semitones_2: FloatParam,
    #[id = "ps_l2"]
    pub level_2: FloatParam,
    #[id = "ps_s3"]
    pub semitones_3: FloatParam,
    #[id = "ps_l3"]
    pub level_3: FloatParam,
    #[id = "ps_p1"]
    pub pan: FloatParam,
    #[id = "ps_p2"]
    pub pan_2: FloatParam,
    #[id = "ps_p3"]
    pub pan_3: FloatParam,
    #[id = "ps_ls"]
    pub loose: FloatParam,
    #[id = "ps_ky"]
    pub key: EnumParam<KeyNote>,
    #[id = "ps_sc"]
    pub scale: EnumParam<ScaleKind>,
    #[id = "ps_ty"]
    pub kind: EnumParam<PitchType>,
    #[id = "ps_o1"]
    pub first: FloatParam,
    #[id = "ps_o2"]
    pub second: FloatParam,
    #[id = "ps_dr"]
    pub dry: FloatParam,
    #[id = "ps_tn"]
    pub tone: FloatParam,
}

/// One step of a pattern the user draws. Its id ends in its number, from 1.
#[derive(Params)]
pub struct SequencerStep {
    #[id = "sq_s"]
    pub value: FloatParam,
}

#[derive(Params)]
pub struct TremoloStep {
    #[id = "tr_s"]
    pub value: FloatParam,
}

#[derive(Params)]
pub struct SequencerParams {
    #[id = "sq_on"]
    pub on: BoolParam,
    #[id = "sq_pt"]
    pub pattern: EnumParam<StepPattern>,
    #[nested(array)]
    pub drawn: [SequencerStep; STEPS],
    #[id = "sq_n"]
    pub count: IntParam,
    #[id = "sq_dv"]
    pub division: EnumParam<Division>,
    #[id = "sq_gl"]
    pub glide: FloatParam,
    #[id = "sq_mx"]
    pub mix: FloatParam,
}

#[derive(Params)]
pub struct SynthVoiceParams {
    #[id = "sv_on"]
    pub on: BoolParam,
    #[id = "sv_wv"]
    pub wave: EnumParam<WaveShape>,
    #[id = "sv_oc"]
    pub octave: FloatParam,
    #[id = "sv_sb"]
    pub sub: FloatParam,
    #[id = "sv_dt"]
    pub detune: FloatParam,
    #[id = "sv_gl"]
    pub glide: FloatParam,
    #[id = "sv_vb"]
    pub vibrato: FloatParam,
    #[id = "sv_vr"]
    pub vibrato_rate: FloatParam,
    #[id = "sv_sc"]
    pub scoop: FloatParam,
    #[id = "sv_br"]
    pub breath: FloatParam,
    #[id = "sv_ch"]
    pub chiff: FloatParam,
    #[id = "sv_at"]
    pub attack: FloatParam,
    #[id = "sv_dc"]
    pub decay: FloatParam,
    #[id = "sv_re"]
    pub release: FloatParam,
    #[id = "sv_mx"]
    pub mix: FloatParam,
    #[id = "sv_bd"]
    pub body: EnumParam<BodyType>,
    #[id = "sv_dy"]
    pub dynamics: FloatParam,
}

#[derive(Params)]
pub struct SwellParams {
    #[id = "sw_on"]
    pub on: BoolParam,
    #[id = "sw_th"]
    pub threshold: FloatParam,
    #[id = "sw_at"]
    pub attack: FloatParam,
}

#[derive(Params)]
pub struct VocoderParams {
    #[id = "vc_on"]
    pub on: BoolParam,
    #[id = "vc_rs"]
    pub response: FloatParam,
    #[id = "vc_fb"]
    pub fine: BoolParam,
    #[id = "vc_cl"]
    pub clarity: FloatParam,
    #[id = "vc_fm"]
    pub formant: FloatParam,
    #[id = "vc_hs"]
    pub hiss: FloatParam,
    #[id = "vc_gt"]
    pub gate: FloatParam,
    #[id = "vc_mx"]
    pub mix: FloatParam,
}

#[derive(Params)]
pub struct RingModParams {
    #[id = "rm_on"]
    pub on: BoolParam,
    #[id = "rm_md"]
    pub mode: EnumParam<RingModeParam>,
    #[id = "rm_nt"]
    pub follow: BoolParam,
    #[id = "rm_iv"]
    pub interval: FloatParam,
    #[id = "rm_fb"]
    pub feedback: FloatParam,
    #[id = "rm_fq"]
    pub frequency: FloatParam,
    #[id = "rm_mx"]
    pub mix: FloatParam,
}

/// The ids are from when this was only a chorus.
#[derive(Params)]
pub struct ModulatorParams {
    #[id = "ch_on"]
    pub on: BoolParam,
    #[id = "ch_ty"]
    pub kind: EnumParam<ModulatorType>,
    #[id = "ch_sy"]
    pub sync: BoolParam,
    #[id = "ch_dv"]
    pub length: EnumParam<LfoLength>,
    #[id = "ch_rt"]
    pub rate: FloatParam,
    #[id = "ch_dp"]
    pub depth: FloatParam,
    #[id = "ch_lc"]
    pub low_cut: FloatParam,
    #[id = "ch_tn"]
    pub tone: FloatParam,
    #[id = "ch_st"]
    pub stages: EnumParam<PhaserStages>,
    #[id = "ch_cf"]
    pub centre: FloatParam,
    #[id = "ch_fb"]
    pub feedback: FloatParam,
    #[id = "ch_fs"]
    pub fast: BoolParam,
    #[id = "ch_bk"]
    pub brake: BoolParam,
    #[id = "ch_rp"]
    pub ramp: FloatParam,
    #[id = "ch_dr"]
    pub drive: FloatParam,
    #[id = "ch_ds"]
    pub distance: FloatParam,
    #[id = "ch_sp"]
    pub spread: FloatParam,
    #[id = "ch_mx"]
    pub mix: FloatParam,
}

#[derive(Params)]
pub struct TremoloParams {
    #[id = "tr_on"]
    pub on: BoolParam,
    #[id = "tr_sy"]
    pub sync: BoolParam,
    #[id = "tr_dv"]
    pub division: EnumParam<Division>,
    #[id = "tr_rt"]
    pub rate: FloatParam,
    #[id = "tr_dp"]
    pub depth: FloatParam,
    #[id = "tr_sh"]
    pub shape: FloatParam,
    #[id = "tr_pn"]
    pub pan: BoolParam,
    #[id = "tr_ty"]
    pub kind: EnumParam<TremoloType>,
    #[id = "tr_st"]
    pub restart: EnumParam<RestartBy>,
    #[id = "tr_pt"]
    pub pattern: EnumParam<GatePattern>,
    #[nested(array)]
    pub drawn: [TremoloStep; STEPS],
    #[id = "tr_ln"]
    pub length: FloatParam,
    #[id = "tr_sm"]
    pub smooth: FloatParam,
    #[id = "tr_re"]
    pub release: FloatParam,
}

#[derive(Params)]
pub struct GlitchParams {
    #[id = "gl_on"]
    pub on: BoolParam,
    #[id = "gl_md"]
    pub mode: EnumParam<GlitchModeParam>,
    #[id = "gl_hd"]
    pub hold: BoolParam,
    #[id = "gl_dv"]
    pub division: EnumParam<Division>,
    #[id = "gl_st"]
    pub stop: FloatParam,
}

#[derive(Params)]
pub struct DelayParams {
    #[id = "dl_on"]
    pub on: BoolParam,
    #[id = "dl_sy"]
    pub sync: BoolParam,
    #[id = "dl_dv"]
    pub division: EnumParam<Division>,
    #[id = "dl_ms"]
    pub time: FloatParam,
    #[id = "dl_fb"]
    pub feedback: FloatParam,
    #[id = "dl_tn"]
    pub tone: FloatParam,
    #[id = "dl_md"]
    pub modulation: FloatParam,
    #[id = "dl_pp"]
    pub ping_pong: BoolParam,
    #[id = "dl_mx"]
    pub mix: FloatParam,
    #[id = "dl_ty"]
    pub kind: EnumParam<DelayType>,
    #[id = "dl_lc"]
    pub low_cut: FloatParam,
    #[id = "dl_dk"]
    pub ducking: FloatParam,
    #[id = "dl_h2"]
    pub second_head: FloatParam,
    #[id = "dl_hp"]
    pub second_place: FloatParam,
}

#[derive(Params)]
pub struct ReverbParams {
    #[id = "rv_on"]
    pub on: BoolParam,
    #[id = "rv_pd"]
    pub pre_delay: FloatParam,
    #[id = "rv_sz"]
    pub size: FloatParam,
    #[id = "rv_dc"]
    pub decay: FloatParam,
    #[id = "rv_dm"]
    pub damping: FloatParam,
    #[id = "rv_sh"]
    pub shimmer: FloatParam,
    #[id = "rv_fz"]
    pub freeze: BoolParam,
    #[id = "rv_mx"]
    pub mix: FloatParam,
    #[id = "rv_ty"]
    pub kind: EnumParam<ReverbType>,
    #[id = "rv_lc"]
    pub low_cut: FloatParam,
    #[id = "rv_hc"]
    pub high_cut: FloatParam,
    #[id = "rv_md"]
    pub modulation: FloatParam,
    #[id = "rv_dk"]
    pub ducking: FloatParam,
}

#[derive(Params)]
pub struct AutotuneParams {
    #[id = "at_on"]
    pub on: BoolParam,
    #[id = "at_ky"]
    pub key: EnumParam<KeyNote>,
    #[id = "at_sc"]
    pub scale: EnumParam<ScaleKind>,
    #[id = "at_sp"]
    pub speed: FloatParam,
    #[id = "at_am"]
    pub amount: FloatParam,
    #[id = "at_mx"]
    pub mix: FloatParam,
    #[id = "at_vb"]
    pub vibrato: FloatParam,
    /// One bit for each note from C that it doesn't move to though the scale has it.
    #[id = "at_lo"]
    pub left_out: IntParam,
}

#[derive(Params)]
pub struct AcousticParams {
    #[id = "ac_on"]
    pub on: BoolParam,
    #[id = "ac_ty"]
    pub kind: EnumParam<AcousticType>,
    #[id = "ac_bd"]
    pub body: FloatParam,
    #[id = "ac_tn"]
    pub tone: FloatParam,
    #[id = "ac_at"]
    pub attack: FloatParam,
    #[id = "ac_pr"]
    pub pairs: FloatParam,
    #[id = "ac_mx"]
    pub mix: FloatParam,
}

#[derive(Params)]
pub struct SplitParams {
    #[id = "sp_on"]
    pub on: BoolParam,
    #[id = "sp_mx"]
    pub mix: FloatParam,
    #[id = "sp_sp"]
    pub spread: FloatParam,
}

#[derive(Params)]
pub struct ReturnParams {
    #[id = "rt_on"]
    pub on: BoolParam,
    #[id = "rt_lv"]
    pub level: FloatParam,
    #[id = "rt_la"]
    pub last_only: BoolParam,
}

#[derive(Params)]
pub struct WidthParams {
    #[id = "wd_on"]
    pub on: BoolParam,
    #[id = "wd_wd"]
    pub width: FloatParam,
    #[id = "wd_mn"]
    pub mono_below: FloatParam,
    #[id = "wd_ty"]
    pub kind: EnumParam<WidthType>,
    #[id = "wd_tm"]
    pub time: FloatParam,
}

/// How it records. What it does is no setting, or a project would open with it.
#[derive(Params)]
pub struct TempoParams {
    /// Takes the tempo from the playing instead of the project.
    #[id = "tp_fl"]
    pub follow: BoolParam,
}

/// Finds the gains by itself.
#[derive(Params)]
pub struct AutoLevelParams {
    #[id = "al_on"]
    pub on: BoolParam,
    #[id = "al_lo"]
    pub lowest: FloatParam,
    #[id = "al_hi"]
    pub highest: FloatParam,
    #[id = "al_lk"]
    pub lock: BoolParam,
    pub found: Arc<Found>,
}

impl AutoLevelParams {
    fn new() -> Self {
        Self {
            on: switch("Auto Level", false),
            lowest: decibels("Auto Level Lowest", -15.0, -36.0, -3.0),
            highest: decibels("Auto Level Highest", -9.0, -36.0, 0.0),
            lock: BoolParam::new("Auto Level Lock", false),
            found: Arc::default(),
        }
    }

    fn settings(&self) -> Option<AutoLevelSettings> {
        self.on.value().then(|| AutoLevelSettings {
            lowest_db: self.lowest.value(),
            highest_db: self.highest.value(),
            is_held: self.lock.value(),
            found: self.found.clone(),
        })
    }

    /// What it adds to the input now.
    pub fn input_db(&self) -> f32 {
        if self.on.value() { self.found.input_db.load(Ordering::Relaxed) } else { 0.0 }
    }

    fn save(&self) -> String {
        let Found { input_db, output_db } = &*self.found;
        format!("{} {}", input_db.load(Ordering::Relaxed), output_db.load(Ordering::Relaxed))
    }

    fn restore(&self, text: &str) {
        let mut gains = text.split(' ').map(|gain| gain.parse().unwrap_or(0.0));
        for found in [&self.found.input_db, &self.found.output_db] {
            let gain: f32 = gains.next().unwrap_or(0.0);
            // Whatever a damaged project says, nothing gets deafening.
            found.store(
                if gain.is_finite() { gain.clamp(-48.0, 48.0) } else { 0.0 },
                Ordering::Relaxed,
            );
        }
    }
}

#[derive(Params)]
pub struct LooperParams {
    #[id = "lp_br"]
    pub length: EnumParam<LoopLength>,
    #[id = "lp_wt"]
    pub waits: BoolParam,
    #[id = "lp_lv"]
    pub level: FloatParam,
    pub control: Arc<LoopControl>,
    /// Where the loop is kept, if it was saved or opened, so that it comes back with the project.
    pub file: Arc<FileSlot>,
}

impl LooperParams {
    fn new() -> Self {
        let control = Arc::<LoopControl>::default();
        let to = control.clone();
        // Without a file the loop stays, as it may be one that was never saved.
        let deliver = move |path: Option<&Path>, sample_rate: f32| match path {
            Some(path) => {
                let audio = wav::read(&files::read(path)?)?;
                let frames = match audio.sample_rate == sample_rate || audio.frames.is_empty() {
                    true => audio.frames,
                    false => {
                        resample_loop(&audio.frames, audio.sample_rate.into(), sample_rate.into())
                    }
                };
                to.open(sample_rate, &frames)
            }
            None => Ok(()),
        };
        Self {
            length: EnumParam::new("Looper Length", LoopLength::Four),
            waits: BoolParam::new("Looper Waits", true),
            level: decibels("Looper Level", 0.0, -30.0, 6.0),
            control,
            file: Arc::new(FileSlot::new(LOOP_FILE, "wav", deliver)),
        }
    }

    /// Lets go of the file of a loop that was cleared. Returns whether there was one.
    pub fn forget_cleared(&self) -> bool {
        let forgets = self.control.take_cleared() && !self.file.path().is_empty();
        if forgets {
            self.file.adopt("");
        }
        forgets
    }
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum LoopLength {
    #[id = "fre"]
    #[name = "By hand"]
    Free,
    #[id = "1"]
    #[name = "1 bar"]
    One,
    #[id = "2"]
    #[name = "2 bars"]
    Two,
    #[id = "4"]
    #[name = "4 bars"]
    Four,
    #[id = "8"]
    #[name = "8 bars"]
    Eight,
    #[id = "16"]
    #[name = "16 bars"]
    Sixteen,
}

impl LoopLength {
    /// Of four beats each.
    fn beats(self) -> Option<f32> {
        let bars = match self {
            Self::Free => return None,
            Self::One => 1.0,
            Self::Two => 2.0,
            Self::Four => 4.0,
            Self::Eight => 8.0,
            Self::Sixteen => 16.0,
        };
        Some(4.0 * bars)
    }
}

#[derive(Params)]
pub struct LimiterParams {
    #[id = "lm_on"]
    pub on: BoolParam,
    #[id = "lm_gn"]
    pub gain: FloatParam,
    #[id = "lm_cl"]
    pub ceiling: FloatParam,
    #[id = "lm_re"]
    pub release: FloatParam,
    #[id = "lm_tp"]
    pub true_peak: BoolParam,
}

/// Presets hold a type by its place here, so new ones go last.
#[derive(Enum, Clone, Copy, PartialEq)]
pub enum DriveType {
    #[id = "od"]
    Overdrive,
    #[id = "ds"]
    Distortion,
    #[id = "fz"]
    Fuzz,
    #[id = "scr"]
    Screamer,
    #[id = "hrd"]
    #[name = "Hard clip"]
    Hard,
    #[id = "bfz"]
    #[name = "Big fuzz"]
    BigFuzz,
    #[id = "ofz"]
    #[name = "Octave fuzz"]
    Octave,
    #[id = "fld"]
    Folder,
    #[id = "wrm"]
    Warm,
    #[id = "tap"]
    Tape,
    #[id = "tub"]
    Tube,
}

impl DriveType {
    fn kind(self) -> DriveKind {
        match self {
            Self::Overdrive => DriveKind::Overdrive,
            Self::Distortion => DriveKind::Distortion,
            Self::Fuzz => DriveKind::Fuzz,
            Self::Screamer => DriveKind::Screamer,
            Self::Hard => DriveKind::Hard,
            Self::BigFuzz => DriveKind::BigFuzz,
            Self::Octave => DriveKind::Octave,
            Self::Folder => DriveKind::Folder,
            Self::Warm => DriveKind::Warm,
            Self::Tape => DriveKind::Tape,
            Self::Tube => DriveKind::Tube,
        }
    }
}

/// Presets hold a type by its place here, so new ones go last.
#[derive(Enum, Clone, Copy, PartialEq)]
pub enum ReverbType {
    #[id = "nat"]
    Natural,
    #[id = "plt"]
    Plate,
    #[id = "spr"]
    Spring,
    #[id = "hal"]
    Hall,
}

impl ReverbType {
    fn kind(self) -> ReverbKind {
        match self {
            Self::Natural => ReverbKind::Natural,
            Self::Plate => ReverbKind::Plate,
            Self::Spring => ReverbKind::Spring,
            Self::Hall => ReverbKind::Hall,
        }
    }
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum ModulatorType {
    #[id = "cho"]
    Chorus,
    #[id = "vin"]
    #[name = "Vintage chorus"]
    Vintage,
    #[id = "ens"]
    Ensemble,
    #[id = "fla"]
    Flanger,
    #[id = "tap"]
    #[name = "Tape flanger"]
    Tape,
    #[id = "pha"]
    Phaser,
    #[id = "vib"]
    Vibe,
    #[id = "rot"]
    Rotary,
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum PhaserStages {
    #[id = "4"]
    #[name = "4"]
    Four,
    #[id = "6"]
    #[name = "6"]
    Six,
    #[id = "8"]
    #[name = "8"]
    Eight,
    #[id = "12"]
    #[name = "12"]
    Twelve,
}

impl PhaserStages {
    fn count(self) -> usize {
        match self {
            Self::Four => 4,
            Self::Six => 6,
            Self::Eight => 8,
            Self::Twelve => 12,
        }
    }
}

/// How the compressor holds the sound back.
#[derive(Enum, Clone, Copy, PartialEq)]
pub enum CompressorType {
    #[id = "cln"]
    Clean,
    #[id = "opt"]
    Optical,
    #[id = "squ"]
    Squash,
}

/// What moves the tremolo's volume.
#[derive(Enum, Clone, Copy, PartialEq)]
pub enum TremoloType {
    #[id = "wav"]
    Wave,
    #[id = "har"]
    Harmonic,
    #[id = "opt"]
    Optical,
    #[id = "pat"]
    Pattern,
    #[id = "pmp"]
    Pump,
}

/// What starts the tremolo's wave over.
#[derive(Enum, Clone, Copy, PartialEq)]
pub enum RestartBy {
    #[id = "nvr"]
    #[name = "Runs on"]
    Never,
    #[id = "nte"]
    #[name = "Each note"]
    Note,
    #[id = "sdc"]
    Sidechain,
}

/// Which of the sixteen steps of the tremolo's pattern are open.
#[derive(Enum, Clone, Copy, PartialEq)]
pub enum GatePattern {
    #[id = "all"]
    Every,
    #[id = "alt"]
    Alternate,
    #[id = "off"]
    Offbeats,
    #[id = "qtr"]
    Downbeats,
    #[id = "glp"]
    Gallop,
    #[id = "332"]
    #[name = "3-3-2"]
    ThreeThreeTwo,
    #[id = "trc"]
    Trance,
    #[id = "bld"]
    Build,
    #[id = "drw"]
    Drawn,
}

impl GatePattern {
    /// The first step is the highest bit. None for the one that is drawn.
    fn steps(self) -> Option<u16> {
        Some(match self {
            Self::Every => 0b1111_1111_1111_1111,
            Self::Alternate => 0b1010_1010_1010_1010,
            Self::Offbeats => 0b0010_0010_0010_0010,
            Self::Downbeats => 0b1000_1000_1000_1000,
            Self::Gallop => 0b1011_1011_1011_1011,
            Self::ThreeThreeTwo => 0b1001_0010_1001_0010,
            Self::Trance => 0b1011_0110_1011_0110,
            Self::Build => 0b1000_1000_1010_1111,
            Self::Drawn => return None,
        })
    }
}

/// Where a held note settles when it feeds back.
#[derive(Enum, Clone, Copy, PartialEq)]
pub enum FeedbackHarmonic {
    #[id = "oct"]
    Octave,
    #[id = "12th"]
    #[name = "Octave + fifth"]
    Twelfth,
    #[id = "2oct"]
    #[name = "Two octaves"]
    TwoOctaves,
}

impl FeedbackHarmonic {
    fn harmonic(self) -> Harmonic {
        match self {
            Self::Octave => Harmonic::Octave,
            Self::Twelfth => Harmonic::Twelfth,
            Self::TwoOctaves => Harmonic::TwoOctaves,
        }
    }
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum RingModeParam {
    #[id = "ring"]
    Ring,
    #[id = "up"]
    #[name = "Shift up"]
    ShiftUp,
    #[id = "down"]
    #[name = "Shift down"]
    ShiftDown,
}

impl RingModeParam {
    fn mode(self) -> RingMode {
        match self {
            Self::Ring => RingMode::Ring,
            Self::ShiftUp => RingMode::ShiftUp,
            Self::ShiftDown => RingMode::ShiftDown,
        }
    }
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum GlitchModeParam {
    #[id = "stt"]
    Stutter,
    #[id = "rev"]
    Reverse,
    #[id = "tps"]
    #[name = "Tape stop"]
    TapeStop,
}

impl GlitchModeParam {
    fn mode(self) -> GlitchMode {
        match self {
            Self::Stutter => GlitchMode::Stutter,
            Self::Reverse => GlitchMode::Reverse,
            Self::TapeStop => GlitchMode::TapeStop,
        }
    }
}

/// The key the harmony voices keep to, counted in semitones from C.
#[derive(Enum, Clone, Copy, PartialEq)]
pub enum KeyNote {
    #[id = "c"]
    C,
    #[id = "cs"]
    #[name = "C#"]
    CSharp,
    #[id = "d"]
    D,
    #[id = "eb"]
    #[name = "Eb"]
    EFlat,
    #[id = "e"]
    E,
    #[id = "f"]
    F,
    #[id = "fs"]
    #[name = "F#"]
    FSharp,
    #[id = "g"]
    G,
    #[id = "ab"]
    #[name = "Ab"]
    AFlat,
    #[id = "a"]
    A,
    #[id = "bb"]
    #[name = "Bb"]
    BFlat,
    #[id = "b"]
    B,
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum ScaleKind {
    /// Fixed intervals, whatever the key.
    #[id = "chr"]
    #[name = "Off"]
    Chromatic,
    #[id = "maj"]
    Major,
    #[id = "min"]
    Minor,
    #[id = "dor"]
    Dorian,
    #[id = "mix"]
    Mixolydian,
    #[id = "hmn"]
    #[name = "Harmonic minor"]
    HarmonicMinor,
    #[id = "pmj"]
    #[name = "Major pentatonic"]
    MajorPentatonic,
    #[id = "pmn"]
    #[name = "Minor pentatonic"]
    MinorPentatonic,
    #[id = "blu"]
    Blues,
}

impl ScaleKind {
    /// The scale's notes as semitones above the key, one bit each.
    fn notes(self) -> Option<u16> {
        let degrees: &[u16] = match self {
            Self::Chromatic => return None,
            Self::Major => &[0, 2, 4, 5, 7, 9, 11],
            Self::Minor => &[0, 2, 3, 5, 7, 8, 10],
            Self::Dorian => &[0, 2, 3, 5, 7, 9, 10],
            Self::Mixolydian => &[0, 2, 4, 5, 7, 9, 10],
            Self::HarmonicMinor => &[0, 2, 3, 5, 7, 8, 11],
            Self::MajorPentatonic => &[0, 2, 4, 7, 9],
            Self::MinorPentatonic => &[0, 3, 5, 7, 10],
            Self::Blues => &[0, 3, 5, 6, 7, 10],
        };
        Some(degrees.iter().fold(0, |notes, degree| notes | 1 << degree))
    }
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum AcousticType {
    #[id = "stl"]
    #[name = "Steel"]
    Steel,
    #[id = "twl"]
    #[name = "12-string"]
    Twelve,
    #[id = "nyl"]
    #[name = "Nylon"]
    Nylon,
}

impl AcousticType {
    fn kind(self) -> AcousticKind {
        match self {
            Self::Steel => AcousticKind::Steel,
            Self::Twelve => AcousticKind::Twelve,
            Self::Nylon => AcousticKind::Nylon,
        }
    }
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum AmpType {
    #[id = "cln"]
    Clean,
    #[id = "crn"]
    Crunch,
    #[id = "hgn"]
    #[name = "High gain"]
    HighGain,
    #[id = "bas"]
    Bass,
    #[id = "chm"]
    Chime,
    #[id = "mod"]
    Modern,
}

impl AmpType {
    fn kind(self) -> AmpKind {
        match self {
            Self::Clean => AmpKind::Clean,
            Self::Crunch => AmpKind::Crunch,
            Self::HighGain => AmpKind::HighGain,
            Self::Bass => AmpKind::Bass,
            Self::Chime => AmpKind::Chime,
            Self::Modern => AmpKind::Modern,
        }
    }
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum MicType {
    #[id = "dyn"]
    Dynamic,
    #[id = "rib"]
    Ribbon,
    #[id = "con"]
    Condenser,
    #[id = "rom"]
    Room,
}

impl MicType {
    fn kind(self) -> MicKind {
        match self {
            Self::Dynamic => MicKind::Dynamic,
            Self::Ribbon => MicKind::Ribbon,
            Self::Condenser => MicKind::Condenser,
            Self::Room => MicKind::Room,
        }
    }
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum SecondMic {
    #[id = "off"]
    Off,
    #[id = "dyn"]
    Dynamic,
    #[id = "rib"]
    Ribbon,
    #[id = "con"]
    Condenser,
    #[id = "rom"]
    Room,
}

impl SecondMic {
    fn kind(self) -> Option<MicKind> {
        match self {
            Self::Off => None,
            Self::Dynamic => Some(MicKind::Dynamic),
            Self::Ribbon => Some(MicKind::Ribbon),
            Self::Condenser => Some(MicKind::Condenser),
            Self::Room => Some(MicKind::Room),
        }
    }
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum CabinetType {
    #[id = "cmb"]
    #[name = "1x12 combo"]
    Combo,
    #[id = "brt"]
    #[name = "4x12 British"]
    British,
    #[id = "amr"]
    #[name = "2x12 American"]
    American,
    #[id = "bas"]
    #[name = "8x10 bass"]
    Bass,
}

impl CabinetType {
    fn kind(self) -> CabinetKind {
        match self {
            Self::Combo => CabinetKind::Combo,
            Self::British => CabinetKind::British,
            Self::American => CabinetKind::American,
            Self::Bass => CabinetKind::Bass,
        }
    }
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum WaveShape {
    #[id = "saw"]
    Saw,
    #[id = "sqr"]
    Square,
    #[id = "pls"]
    Pulse,
    #[id = "sin"]
    Sine,
    #[id = "tin"]
    Tine,
    #[id = "bel"]
    Bell,
}

impl WaveShape {
    fn wave(self) -> Wave {
        match self {
            Self::Saw => Wave::Saw,
            Self::Square => Wave::Square,
            Self::Pulse => Wave::Pulse,
            Self::Sine => Wave::Sine,
            Self::Tine => Wave::Tine,
            Self::Bell => Wave::Bell,
        }
    }
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum PitchType {
    #[id = "sh"]
    Shift,
    #[id = "oc"]
    Octaves,
    #[id = "an"]
    #[name = "Analog octaves"]
    Analog,
}

impl PitchType {
    fn kind(self) -> PitchKind {
        match self {
            Self::Shift => PitchKind::Shift,
            Self::Octaves => PitchKind::Octaves,
            Self::Analog => PitchKind::Analog,
        }
    }
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum WahType {
    #[id = "flt"]
    #[name = "Band-pass"]
    Band,
    #[id = "ped"]
    Pedal,
    #[id = "lp"]
    #[name = "Low-pass"]
    LowPass,
    #[id = "hp"]
    #[name = "High-pass"]
    HighPass,
    #[id = "lad"]
    #[name = "Synth ladder"]
    Ladder,
}

impl WahType {
    fn kind(self) -> WahKind {
        match self {
            Self::Band => WahKind::Band,
            Self::Pedal => WahKind::Pedal,
            Self::LowPass => WahKind::LowPass,
            Self::HighPass => WahKind::HighPass,
            Self::Ladder => WahKind::Ladder,
        }
    }
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum DelayType {
    #[id = "dig"]
    Digital,
    #[id = "tap"]
    Tape,
    #[id = "ana"]
    Analog,
}

impl DelayType {
    fn kind(self) -> DelayKind {
        match self {
            Self::Digital => DelayKind::Digital,
            Self::Tape => DelayKind::Tape,
            Self::Analog => DelayKind::Analog,
        }
    }
}

/// What the gate listens to.
#[derive(Enum, Clone, Copy, PartialEq)]
pub enum GateKey {
    #[id = "inp"]
    Input,
    #[id = "gtr"]
    Guitar,
}

/// How steeply the EQ cuts, per octave.
#[derive(Enum, Clone, Copy, PartialEq)]
pub enum Slope {
    #[id = "12"]
    #[name = "12 dB"]
    Twelve,
    #[id = "24"]
    #[name = "24 dB"]
    TwentyFour,
    #[id = "36"]
    #[name = "36 dB"]
    ThirtySix,
    #[id = "48"]
    #[name = "48 dB"]
    FortyEight,
}

impl Slope {
    /// A cut from [`cut`], which is off at its default.
    fn cut(self, frequency: &FloatParam) -> Cut {
        let hz = frequency.value();
        Cut { on: !is_off(hz, frequency.default_plain_value()), hz, stages: self as usize + 1 }
    }
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum WidthType {
    #[id = "ste"]
    Stereo,
    #[id = "dbl"]
    Double,
    #[id = "spr"]
    Spread,
}

impl WidthType {
    fn kind(self) -> WidthKind {
        match self {
            Self::Stereo => WidthKind::Stereo,
            Self::Double => WidthKind::Double,
            Self::Spread => WidthKind::Spread,
        }
    }
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum BodyType {
    #[id = "non"]
    None,
    #[id = "vln"]
    Violin,
}

impl BodyType {
    fn kind(self) -> BodyKind {
        match self {
            Self::None => BodyKind::None,
            Self::Violin => BodyKind::Violin,
        }
    }
}

/// The sequencer's patterns, in semitones from the played note.
#[derive(Enum, Clone, Copy, PartialEq)]
pub enum StepPattern {
    #[id = "oct"]
    #[name = "Octaves"]
    Octaves,
    #[id = "maj"]
    #[name = "Major Arp"]
    MajorArpeggio,
    #[id = "min"]
    #[name = "Minor Arp"]
    MinorArpeggio,
    #[id = "mjr"]
    #[name = "Major Up Down"]
    MajorUpDown,
    #[id = "mnr"]
    #[name = "Minor Up Down"]
    MinorUpDown,
    #[id = "pow"]
    #[name = "Power"]
    Power,
    #[id = "sus"]
    #[name = "Sus"]
    Suspended,
    #[id = "pen"]
    #[name = "Pentatonic"]
    Pentatonic,
    #[id = "scl"]
    #[name = "Scale"]
    Scale,
    #[id = "trl"]
    #[name = "Trill"]
    Trill,
    #[id = "dwn"]
    #[name = "Octave Down"]
    OctaveDown,
    #[id = "drw"]
    Drawn,
}

impl StepPattern {
    /// None for the one that is drawn.
    fn steps(self) -> Option<&'static [i8]> {
        Some(match self {
            Self::Octaves => &[0, 12],
            Self::MajorArpeggio => &[0, 4, 7, 12],
            Self::MinorArpeggio => &[0, 3, 7, 12],
            Self::MajorUpDown => &[0, 4, 7, 12, 7, 4],
            Self::MinorUpDown => &[0, 3, 7, 12, 7, 3],
            Self::Power => &[0, 7, 12, 7],
            Self::Suspended => &[0, 5, 7, 12],
            Self::Pentatonic => &[0, 3, 5, 7, 10, 12, 10, 7, 5, 3],
            Self::Scale => &[0, 2, 4, 5, 7, 9, 11, 12, 11, 9, 7, 5, 4, 2],
            Self::Trill => &[0, 2],
            Self::OctaveDown => &[0, -12],
            Self::Drawn => return None,
        })
    }
}

/// Note lengths for the effects that follow the tempo, shortest first. T is a triplet, D is dotted.
#[derive(Enum, Clone, Copy, PartialEq)]
pub enum Division {
    #[id = "32"]
    #[name = "1/32"]
    ThirtySecond,
    #[id = "16t"]
    #[name = "1/16 T"]
    SixteenthTriplet,
    #[id = "16"]
    #[name = "1/16"]
    Sixteenth,
    #[id = "8t"]
    #[name = "1/8 T"]
    EighthTriplet,
    #[id = "16d"]
    #[name = "1/16 D"]
    SixteenthDotted,
    #[id = "8"]
    #[name = "1/8"]
    Eighth,
    #[id = "4t"]
    #[name = "1/4 T"]
    QuarterTriplet,
    #[id = "8d"]
    #[name = "1/8 D"]
    EighthDotted,
    #[id = "4"]
    #[name = "1/4"]
    Quarter,
    #[id = "2t"]
    #[name = "1/2 T"]
    HalfTriplet,
    #[id = "4d"]
    #[name = "1/4 D"]
    QuarterDotted,
    #[id = "2"]
    #[name = "1/2"]
    Half,
    #[id = "1"]
    #[name = "1/1"]
    Whole,
}

impl Division {
    fn beats(self) -> f32 {
        match self {
            Self::ThirtySecond => 0.125,
            Self::SixteenthTriplet => 1.0 / 6.0,
            Self::Sixteenth => 0.25,
            Self::EighthTriplet => 1.0 / 3.0,
            Self::SixteenthDotted => 0.375,
            Self::Eighth => 0.5,
            Self::QuarterTriplet => 2.0 / 3.0,
            Self::EighthDotted => 0.75,
            Self::Quarter => 1.0,
            Self::HalfTriplet => 4.0 / 3.0,
            Self::QuarterDotted => 1.5,
            Self::Half => 2.0,
            Self::Whole => 4.0,
        }
    }

    /// Slow tempos can ask for more than the delay holds. Halving keeps the echo on the beat.
    pub fn seconds(self, tempo: f32) -> f32 {
        let mut seconds = self.beats() * 60.0 / tempo;
        while seconds > MAX_DELAY_SECONDS {
            seconds /= 2.0;
        }
        seconds
    }
}

impl EightfoldParams {
    pub fn cycles(&self, tempo: f32) -> [Cycles; LAYERS] {
        std::array::from_fn(|index| self.layers[index].cycles(tempo))
    }

    pub fn settings(&self, tempo: f32) -> Settings {
        let Self { trim, limiter, looper, .. } = self;
        Settings {
            tempo,
            bypass: self.bypass.value(),
            input_db: trim.input.value() + trim.gain.value(),
            output_db: trim.output.value(),
            auto_level: self.auto_level.settings(),
            looper: LooperSettings {
                beats: looper.length.value().beats(),
                waits: looper.waits.value(),
                level_db: looper.level.value(),
            },
            limiter: (
                limiter.on.value(),
                LimiterSettings {
                    gain_db: limiter.gain.value(),
                    ceiling_db: limiter.ceiling.value(),
                    release_ms: limiter.release.value(),
                    true_peak: limiter.true_peak.value(),
                },
            ),
            macros: self.macros.all().map(FloatParam::value),
            watched: None,
            layers: std::array::from_fn(|index| self.layers[index].settings(tempo)),
        }
    }
}

impl LayerParams {
    pub fn order(&self) -> Order {
        let mut order = Stage::ALL;
        order.sort_unstable_by_key(|stage| (self.places.of(*stage).value(), *stage as usize));
        order
    }
}

/// What the knobs of one effect have in common. The first of an effect and its copies share it.
trait EffectKnobs: Params {
    type Settings;

    /// The prefix tells the layers' settings apart in the host's lists.
    fn new(prefix: &str) -> Self;

    /// The switch, and what the knobs ask of the effect.
    fn settings(&self, tempo: f32) -> (bool, Self::Settings);

    /// How many beats the effect's wave lasts, if it follows the tempo.
    fn cycle(&self, _tempo: f32) -> Option<f64> {
        None
    }

    /// Where effects that turn the sound down leave by how much.
    fn reduction_db(&self) -> Option<&AtomicF32> {
        None
    }

    /// The files it plays.
    fn files(&self) -> Vec<Arc<FileSlot>> {
        Vec::new()
    }

    /// A second set of these knobs, for an effect whose knobs are moved. It plays the same files,
    /// which reach the effect whichever of the two it reads.
    fn follower(&self) -> Self
    where
        Self: Sized,
    {
        Self::new("")
    }
}

/// Which knobs each effect has, and what is done to all of them alike.
macro_rules! effects {
    ($($stage:ident $effect:ident: $params:ty,)*) => {
        impl LayerParams {
            pub fn switch(&self, stage: Stage) -> &BoolParam {
                match stage {
                    $(Stage::$stage => &self.$effect.on,)*
                }
            }

            /// The knobs of the first of an effect, as [`EffectParams`] has them for a copy.
            pub fn effect(&self, stage: Stage) -> &dyn Params {
                match stage {
                    $(Stage::$stage => &self.$effect,)*
                }
            }

            pub fn files_of(&self, stage: Stage) -> Vec<Arc<FileSlot>> {
                match stage {
                    $(Stage::$stage => self.$effect.files(),)*
                }
            }

            /// Of the first of each effect.
            pub fn files(&self) -> Vec<Arc<FileSlot>> {
                Stage::ALL.into_iter().flat_map(|stage| self.files_of(stage)).collect()
            }

            /// See [`EffectKnobs::follower`].
            fn follower(&self, stage: Stage) -> EffectParams {
                match stage {
                    $(Stage::$stage => EffectParams::$stage(self.$effect.follower()),)*
                }
            }

            pub fn cycles(&self, tempo: f32) -> Cycles {
                Stage::ALL.map(|stage| match stage {
                    $(Stage::$stage => self.$effect.cycle(tempo),)*
                })
            }

            pub fn settings(&self, tempo: f32) -> LayerSettings {
                let Self { mix, sources, triggers, .. } = self;
                LayerSettings {
                    on: mix.on.value(),
                    level_db: mix.level.value(),
                    range: mix.range(),
                    pan: mix.pan.value(),
                    mute: mix.mute.value(),
                    solo: mix.solo.value(),
                    order: self.order(),
                    sources: sources.settings(triggers),
                    presence: 1.0,
                    $($effect: self.$effect.settings(tempo),)*
                }
            }
        }

        /// The knobs of a copy, which the host doesn't know. They have the ids of the first
        /// layer's.
        #[expect(clippy::large_enum_variant, reason = "at most 64 copies, never moved while playing")]
        pub enum EffectParams {
            $($stage($params),)*
        }

        impl EffectParams {
            pub fn new(stage: Stage) -> Self {
                match stage {
                    $(Stage::$stage => Self::$stage(<$params>::new("")),)*
                }
            }

            pub fn params(&self) -> &dyn Params {
                match self {
                    $(Self::$stage(params) => params,)*
                }
            }

            pub fn switch(&self) -> &BoolParam {
                match self {
                    $(Self::$stage(params) => &params.on,)*
                }
            }

            pub fn reduction_db(&self) -> Option<&AtomicF32> {
                match self {
                    $(Self::$stage(params) => params.reduction_db(),)*
                }
            }

            fn follower(&self) -> Self {
                match self {
                    $(Self::$stage(params) => Self::$stage(params.follower()),)*
                }
            }

            pub fn files(&self) -> Vec<Arc<FileSlot>> {
                match self {
                    $(Self::$stage(params) => params.files(),)*
                }
            }
        }

        impl Knobs for EffectParams {
            fn stage(&self) -> Stage {
                match self {
                    $(Self::$stage(_) => Stage::$stage,)*
                }
            }

            fn read(&self, tempo: f32) -> (bool, EffectSettings) {
                match self {
                    $(Self::$stage(params) => {
                        let (on, settings) = params.settings(tempo);
                        (on, EffectSettings::$stage(settings))
                    })*
                }
            }

            fn cycle(&self, tempo: f32) -> Option<f64> {
                match self {
                    $(Self::$stage(params) => params.cycle(tempo),)*
                }
            }

            fn show_heard(&self, peak: f32) {
                if let Self::Gate(params) = self {
                    params.heard.fetch_max(peak, Ordering::Relaxed);
                }
            }

            fn show_reduction(&self, db: f32) {
                if let Some(most) = self.reduction_db() {
                    most.fetch_max(db, Ordering::Relaxed);
                }
            }
        }
    };
}

effects! {
    Gate gate: GateParams,
    Eq eq: EqParams,
    Compressor compressor: CompressorParams,
    Sustainer sustainer: SustainerParams,
    Wah wah: WahParams,
    Drive drive: DriveParams,
    Crusher crusher: CrusherParams,
    Amp amp: AmpParams,
    Cabinet cabinet: CabinetParams,
    Pitch pitch: PitchParams,
    Sequencer sequencer: SequencerParams,
    SynthVoice synth_voice: SynthVoiceParams,
    Swell swell: SwellParams,
    Vocoder vocoder: VocoderParams,
    RingMod ring_mod: RingModParams,
    Modulator modulator: ModulatorParams,
    Tremolo tremolo: TremoloParams,
    Glitch glitch: GlitchParams,
    Delay delay: DelayParams,
    Reverb reverb: ReverbParams,
    Width width: WidthParams,
    Split split: SplitParams,
    Return rejoin: ReturnParams,
    Autotune autotune: AutotuneParams,
    Acoustic acoustic: AcousticParams,
}

/// How many beats a note length lasts, as the effects play it.
fn beats(division: &EnumParam<Division>, tempo: f32) -> f64 {
    f64::from(division.value().seconds(tempo) * tempo / 60.0)
}

impl Default for EightfoldParams {
    fn default() -> Self {
        Self {
            bypass: BoolParam::new("Bypass", false).make_bypass(),
            trim: TrimParams {
                input: decibels("Input Trim", 0.0, -24.0, 12.0),
                // Raising this can push the sound past the limiter's ceiling.
                output: decibels("Output Trim", 0.0, -24.0, 6.0),
                // Quiet interfaces send peaks as low as -60 dB.
                gain: decibels("Input Gain", 0.0, -48.0, 48.0),
            },
            limiter: LimiterParams {
                on: switch("Limiter", false),
                gain: decibels("Limiter Gain", 0.0, 0.0, 24.0),
                ceiling: decibels("Limiter Ceiling", -0.3, -12.0, 0.0),
                release: milliseconds("Limiter Release", 100.0, 10.0, 1_000.0),
                true_peak: BoolParam::new("Limiter True Peak", false),
            },
            tempo: TempoParams { follow: BoolParam::new("Follow Playing", false) },
            pedal: PedalParams::default(),
            looper: LooperParams::new(),
            auto_level: AutoLevelParams::new(),
            track: Arc::default(),
            catch: Arc::default(),
            report: ReportControl::default(),
            is_new: AtomicBool::new(true),
            macros: MacroParams::default(),
            layers: Arc::from(on_heap(|index| match index {
                0 => LayerParams::new("", true),
                _ => LayerParams::new(&format!("Layer {} ", index + 1), false),
            })),
            sounds: Mutex::default(),
            copies: Mutex::default(),
            shown: Default::default(),
            edits: IntParam::new("Chain Edits", 0, IntRange::Linear { min: 0, max: EDITS })
                .non_automatable(),
            loading: Mutex::default(),
        }
    }
}

impl LayerParams {
    /// The prefix tells the layers' settings apart in the host's lists.
    fn new(prefix: &str, on: bool) -> Self {
        // The first layer's settings go by the effects alone, as before there were others.
        let layer = |name: &str| {
            if prefix.is_empty() { format!("Layer 1 {name}") } else { format!("{prefix}{name}") }
        };
        Self {
            gate: GateParams::new(prefix),
            eq: EqParams::new(prefix),
            compressor: CompressorParams::new(prefix),
            sustainer: SustainerParams::new(prefix),
            wah: WahParams::new(prefix),
            drive: DriveParams::new(prefix),
            crusher: CrusherParams::new(prefix),
            amp: AmpParams::new(prefix),
            cabinet: CabinetParams::new(prefix),
            pitch: PitchParams::new(prefix),
            sequencer: SequencerParams::new(prefix),
            synth_voice: SynthVoiceParams::new(prefix),
            swell: SwellParams::new(prefix),
            vocoder: VocoderParams::new(prefix),
            ring_mod: RingModParams::new(prefix),
            modulator: ModulatorParams::new(prefix),
            tremolo: TremoloParams::new(prefix),
            glitch: GlitchParams::new(prefix),
            delay: DelayParams::new(prefix),
            reverb: ReverbParams::new(prefix),
            width: WidthParams::new(prefix),
            split: SplitParams::new(prefix),
            rejoin: ReturnParams::new(prefix),
            autotune: AutotuneParams::new(prefix),
            acoustic: AcousticParams::new(prefix),
            places: PlaceParams::new(prefix),
            mix: MixParams {
                on: BoolParam::new(layer("On"), on),
                level: decibels(&layer("Level"), 0.0, -40.0, 12.0),
                pan: panning(&layer("Pan")),
                mute: BoolParam::new(layer("Mute"), false),
                solo: BoolParam::new(layer("Solo"), false),
                lowest: cut(&layer("Lowest"), LOWEST_HZ, HIGHEST_HZ, LOWEST_HZ),
                highest: cut(&layer("Highest"), LOWEST_HZ, HIGHEST_HZ, HIGHEST_HZ),
            },
            sources: SourceParams::new(prefix),
            triggers: TriggersParams::new(prefix),
        }
    }
}

impl EffectKnobs for GateParams {
    type Settings = GateSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Gate"), false),
            threshold: decibels(&name("Gate Threshold"), -50.0, -80.0, 0.0),
            ratio: ratio(&name("Gate Ratio"), 10.0),
            range: decibels(&name("Gate Range"), 40.0, 0.0, 80.0),
            attack: milliseconds(&name("Gate Attack"), 1.0, 0.1, 50.0),
            release: milliseconds(&name("Gate Release"), 100.0, 10.0, 1_000.0),
            close: decibels(&name("Gate Close"), 0.0, 0.0, 24.0),
            hold: milliseconds(&name("Gate Hold"), 20.0, 1.0, 500.0),
            key: EnumParam::new(name("Gate Key"), GateKey::Input),
            reduction_db: AtomicF32::new(0.0),
            heard: AtomicF32::new(0.0),
        }
    }

    fn settings(&self, _tempo: f32) -> (bool, GateSettings) {
        (
            self.on.value(),
            GateSettings {
                threshold_db: self.threshold.value(),
                ratio: self.ratio.value(),
                range_db: self.range.value(),
                attack_ms: self.attack.value(),
                release_ms: self.release.value(),
                close_db: self.close.value(),
                hold_ms: self.hold.value(),
                as_played: self.key.value() == GateKey::Guitar,
            },
        )
    }

    fn reduction_db(&self) -> Option<&AtomicF32> {
        Some(&self.reduction_db)
    }
}

impl EqParams {
    /// How many dB louder or softer it makes a tone, as it is set.
    pub fn response_db(&self, sample_rate: f32, hz: f32) -> f32 {
        self.settings(0.0).1.response_db(sample_rate, hz)
    }
}

impl EffectKnobs for EqParams {
    type Settings = EqSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("EQ"), false),
            low: decibels(&name("EQ Low"), 0.0, -15.0, 15.0),
            low_frequency: hertz(&name("EQ Low Freq"), 120.0, 30.0, 500.0),
            mid: decibels(&name("EQ Mid"), 0.0, -15.0, 15.0),
            mid_frequency: hertz(&name("EQ Mid Freq"), 1_000.0, 200.0, 8_000.0),
            mid_q: q(&name("EQ Mid Q"), 0.9, 0.3, 6.0),
            high: decibels(&name("EQ High"), 0.0, -15.0, 15.0),
            high_frequency: hertz(&name("EQ High Freq"), 8_000.0, 2_000.0, 16_000.0),
            low_cut: cut(&name("EQ Low Cut"), LOWEST_HZ, 2_000.0, LOWEST_HZ),
            low_slope: EnumParam::new(name("EQ Low Slope"), Slope::Twelve),
            second_mid: decibels(&name("EQ Mid 2"), 0.0, -15.0, 15.0),
            second_mid_frequency: hertz(&name("EQ Mid 2 Freq"), 2_500.0, 200.0, 8_000.0),
            second_mid_q: q(&name("EQ Mid 2 Q"), 0.9, 0.3, 6.0),
            high_cut: cut(&name("EQ High Cut"), 200.0, HIGHEST_HZ, HIGHEST_HZ),
            high_slope: EnumParam::new(name("EQ High Slope"), Slope::Twelve),
            resonance: q(&name("EQ Resonance"), 0.707, 0.5, 8.0),
        }
    }

    fn settings(&self, _tempo: f32) -> (bool, EqSettings) {
        (
            self.on.value(),
            EqSettings {
                low_cut: self.low_slope.value().cut(&self.low_cut),
                low_db: self.low.value(),
                low_hz: self.low_frequency.value(),
                mids: [
                    Bell {
                        db: self.mid.value(),
                        hz: self.mid_frequency.value(),
                        q: self.mid_q.value(),
                    },
                    Bell {
                        db: self.second_mid.value(),
                        hz: self.second_mid_frequency.value(),
                        q: self.second_mid_q.value(),
                    },
                ],
                high_db: self.high.value(),
                high_hz: self.high_frequency.value(),
                high_cut: self.high_slope.value().cut(&self.high_cut),
                resonance: self.resonance.value(),
            },
        )
    }
}

impl CompressorParams {
    /// How many dB it turns a level down, as it is set.
    pub fn wanted_reduction(&self, level_db: f32) -> f32 {
        crate::dsp::wanted_reduction(&self.settings(0.0).1, level_db)
    }
}

impl EffectKnobs for CompressorParams {
    type Settings = CompressorSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Compressor"), false),
            threshold: decibels(&name("Compressor Threshold"), -18.0, -60.0, 0.0),
            ratio: ratio(&name("Compressor Ratio"), 3.0),
            attack: milliseconds(&name("Compressor Attack"), 10.0, 0.5, 100.0),
            release: milliseconds(&name("Compressor Release"), 120.0, 20.0, 1_000.0),
            makeup: decibels(&name("Compressor Makeup"), 0.0, 0.0, 24.0),
            mix: percent(&name("Compressor Mix"), 1.0),
            sidechain_filter: BoolParam::new(name("Compressor Sidechain HPF"), false),
            by_sidechain: BoolParam::new(name("Compressor By Sidechain"), false),
            low_cut: hertz(&name("Compressor HPF Frequency"), 120.0, 20.0, 1_000.0),
            kind: EnumParam::new(name("Compressor Type"), CompressorType::Clean),
            auto_makeup: BoolParam::new(name("Compressor Auto Makeup"), false),
            auto_release: BoolParam::new(name("Compressor Auto Release"), false),
            reduction_db: AtomicF32::new(0.0),
        }
    }

    fn settings(&self, _tempo: f32) -> (bool, CompressorSettings) {
        (
            self.on.value(),
            CompressorSettings {
                kind: match self.kind.value() {
                    CompressorType::Clean => CompressorKind::Clean,
                    CompressorType::Optical => CompressorKind::Optical,
                    CompressorType::Squash => CompressorKind::Squash,
                },
                threshold_db: self.threshold.value(),
                ratio: self.ratio.value(),
                attack_ms: self.attack.value(),
                release_ms: self.release.value(),
                auto_makeup: self.auto_makeup.value(),
                auto_release: self.auto_release.value(),
                makeup_db: self.makeup.value(),
                mix: self.mix.value(),
                by_sidechain: self.by_sidechain.value(),
                low_cut_hz: self.sidechain_filter.value().then(|| self.low_cut.value()),
            },
        )
    }

    fn reduction_db(&self) -> Option<&AtomicF32> {
        Some(&self.reduction_db)
    }
}

impl EffectKnobs for SustainerParams {
    type Settings = SustainerSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Sustainer"), false),
            sustain: percent(&name("Sustainer Sustain"), 0.7),
            bloom: percent(&name("Sustainer Bloom"), 0.0),
            harmonic: EnumParam::new(name("Sustainer Harmonic"), FeedbackHarmonic::Octave),
            bloom_time: FloatParam::new(name("Sustainer Bloom Time"), 2.0, logarithmic(0.3, 8.0))
                .with_unit(" s")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            freeze: BoolParam::new(name("Sustainer Freeze"), false),
            freeze_level: percent(&name("Sustainer Freeze Level"), 0.8),
        }
    }

    fn settings(&self, _tempo: f32) -> (bool, SustainerSettings) {
        (
            self.on.value(),
            SustainerSettings {
                sustain: self.sustain.value(),
                bloom: self.bloom.value(),
                harmonic: self.harmonic.value().harmonic(),
                bloom_seconds: self.bloom_time.value(),
                freeze: self.freeze.value(),
                freeze_level: self.freeze_level.value(),
            },
        )
    }
}

impl EffectKnobs for WahParams {
    type Settings = WahSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Wah"), false),
            envelope: BoolParam::new(name("Wah Envelope"), false),
            rate: rate(&name("Wah Rate"), 1.5, 0.1, 10.0),
            sensitivity: percent(&name("Wah Sensitivity"), 0.5),
            low: hertz(&name("Wah Low"), 400.0, 40.0, 12_000.0),
            high: hertz(&name("Wah High"), 2_500.0, 40.0, 12_000.0),
            resonance: q(&name("Wah Resonance"), 3.0, 0.5, 10.0),
            mix: percent(&name("Wah Mix"), 1.0),
            kind: EnumParam::new(name("Wah Type"), WahType::Band),
            manual: BoolParam::new(name("Wah Manual"), false),
            position: percent(&name("Wah Position"), 0.5),
            down: BoolParam::new(name("Wah Down"), false),
            attack: milliseconds(&name("Wah Attack"), 4.0, 1.0, 300.0),
            release: milliseconds(&name("Wah Release"), 80.0, 10.0, 1_000.0),
            steep: BoolParam::new(name("Wah 24 dB"), false),
            sync: BoolParam::new(name("Wah Sync"), false),
            division: EnumParam::new(name("Wah Division"), Division::Whole),
            wave: percent(&name("Wah Wave"), 0.0),
            drive: decibels(&name("Wah Drive"), 0.0, 0.0, 24.0),
        }
    }

    fn settings(&self, tempo: f32) -> (bool, WahSettings) {
        (
            self.on.value(),
            WahSettings {
                kind: self.kind.value().kind(),
                steep: self.steep.value(),
                mover: if self.manual.value() {
                    WahMover::Position(self.position.value())
                } else if self.envelope.value() {
                    WahMover::Envelope { down: self.down.value() }
                } else {
                    WahMover::Sweep
                },
                attack_ms: self.attack.value(),
                release_ms: self.release.value(),
                rate_hz: if self.sync.value() {
                    1.0 / self.division.value().seconds(tempo)
                } else {
                    self.rate.value()
                },
                wave: self.wave.value(),
                sensitivity: self.sensitivity.value(),
                low_hz: self.low.value(),
                high_hz: self.high.value(),
                resonance: self.resonance.value(),
                drive_db: self.drive.value(),
                mix: self.mix.value(),
            },
        )
    }

    fn cycle(&self, tempo: f32) -> Option<f64> {
        self.sync.value().then(|| beats(&self.division, tempo))
    }
}

impl EffectKnobs for DriveParams {
    type Settings = DriveSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Drive"), false),
            kind: EnumParam::new(name("Drive Type"), DriveType::Overdrive),
            drive: decibels(&name("Drive Drive"), 18.0, 0.0, 40.0),
            tone: hertz(&name("Drive Tone"), 4_000.0, 500.0, 12_000.0),
            level: decibels(&name("Drive Level"), 0.0, -24.0, 12.0),
            mix: percent(&name("Drive Mix"), 1.0),
            low_cut: octaves(&name("Drive Low Cut")),
            bias: percent_between(&name("Drive Bias"), 0.0, -1.0, 1.0),
            mid: decibels(&name("Drive Mid"), 0.0, -12.0, 12.0),
            lows: decibels(&name("Drive Lows"), 0.0, -18.0, 18.0),
            quiet: decibels(&name("Drive Quiet Boost"), 0.0, 0.0, 18.0),
        }
    }

    fn settings(&self, _tempo: f32) -> (bool, DriveSettings) {
        (
            self.on.value(),
            DriveSettings {
                kind: self.kind.value().kind(),
                drive_db: self.drive.value(),
                lows_db: self.lows.value(),
                low_cut_octaves: self.low_cut.value(),
                bias: self.bias.value(),
                mid_db: self.mid.value(),
                tone_hz: self.tone.value(),
                level_db: self.level.value(),
                quiet_db: self.quiet.value(),
                mix: self.mix.value(),
            },
        )
    }
}

impl EffectKnobs for CrusherParams {
    type Settings = CrusherSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Crusher"), false),
            bits: FloatParam::new(
                name("Crusher Bits"),
                8.0,
                FloatRange::Linear { min: 1.0, max: 16.0 },
            )
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            downsample: FloatParam::new(name("Crusher Downsample"), 1.0, skewed(1.0, 32.0, 0.4))
                .with_unit("x")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            mix: percent(&name("Crusher Mix"), 1.0),
            follow: percent(&name("Crusher Follow"), 0.0),
            tone: hertz(&name("Crusher Tone"), 20_000.0, 500.0, 20_000.0),
        }
    }

    fn settings(&self, _tempo: f32) -> (bool, CrusherSettings) {
        (
            self.on.value(),
            CrusherSettings {
                bits: self.bits.value(),
                downsample: self.downsample.value(),
                follow: self.follow.value(),
                tone_hz: self.tone.value(),
                mix: self.mix.value(),
            },
        )
    }
}

impl EffectKnobs for AmpParams {
    type Settings = AmpSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Amp"), false),
            kind: EnumParam::new(name("Amp Type"), AmpType::Crunch),
            gain: decibels(&name("Amp Gain"), 18.0, 0.0, 40.0),
            bass: decibels(&name("Amp Bass"), 0.0, -12.0, 12.0),
            mid: decibels(&name("Amp Mid"), 0.0, -12.0, 12.0),
            treble: decibels(&name("Amp Treble"), 0.0, -12.0, 12.0),
            presence: decibels(&name("Amp Presence"), 0.0, -6.0, 6.0),
            master: decibels(&name("Amp Master"), 6.0, 0.0, 24.0),
            level: decibels(&name("Amp Level"), 0.0, -24.0, 12.0),
            low_cut: octaves(&name("Amp Low Cut")),
            bright: percent(&name("Amp Bright"), 0.0),
            bias: percent_between(&name("Amp Bias"), 0.0, -1.0, 1.0),
            sag: percent_between(&name("Amp Sag"), 1.0, 0.0, 2.0),
            mix: percent(&name("Amp Mix"), 1.0),
            capture: Loaded::new("am_fi", CAPTURES, Capture::new),
        }
    }

    fn settings(&self, _tempo: f32) -> (bool, AmpSettings) {
        (
            self.on.value(),
            AmpSettings {
                kind: self.kind.value().kind(),
                gain_db: self.gain.value(),
                low_cut_octaves: self.low_cut.value(),
                bias: self.bias.value(),
                bright: self.bright.value(),
                bass_db: self.bass.value(),
                mid_db: self.mid.value(),
                treble_db: self.treble.value(),
                presence_db: self.presence.value(),
                master_db: self.master.value(),
                sag: self.sag.value(),
                level_db: self.level.value(),
                mix: self.mix.value(),
                capture: self.capture.sent.clone(),
            },
        )
    }

    fn files(&self) -> Vec<Arc<FileSlot>> {
        vec![self.capture.file.clone()]
    }

    fn follower(&self) -> Self {
        Self { capture: self.capture.clone(), ..Self::new("") }
    }
}

impl EffectKnobs for CabinetParams {
    type Settings = CabinetSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Cabinet"), false),
            kind: EnumParam::new(name("Cabinet Type"), CabinetType::British),
            presence: decibels(&name("Cabinet Presence"), 0.0, -6.0, 6.0),
            mic: percent(&name("Cabinet Mic"), 0.5),
            mic_kind: EnumParam::new(name("Cabinet Mic Type"), MicType::Dynamic),
            distance: percent(&name("Cabinet Distance"), 0.0),
            second_mic: EnumParam::new(name("Cabinet Mic 2"), SecondMic::Off),
            second_place: percent(&name("Cabinet Place 2"), 0.5),
            mix: percent(&name("Cabinet Mix"), 1.0),
            low_cut: cut(&name("Cabinet Low Cut"), LOWEST_CUT, 800.0, LOWEST_CUT),
            high_cut: cut(&name("Cabinet High Cut"), 1_000.0, HIGHEST_CUT, HIGHEST_CUT),
            blend: percent(&name("Cabinet Blend"), 0.5),
            second: decibels(&name("Cabinet Level 2"), 0.0, -24.0, 12.0),
            align: FloatParam::new(
                name("Cabinet Align"),
                0.0,
                FloatRange::Linear { min: -MOST_ALIGN_MS, max: MOST_ALIGN_MS },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
            responses: ["cb_f1", "cb_f2"].map(|id| {
                Loaded::new(id, "wav", |bytes, sample_rate| {
                    convolver(&wav::read(bytes)?, sample_rate)
                })
            }),
        }
    }

    fn settings(&self, _tempo: f32) -> (bool, CabinetSettings) {
        (
            self.on.value(),
            CabinetSettings {
                kind: self.kind.value().kind(),
                presence_db: self.presence.value(),
                mic: Mic {
                    kind: self.mic_kind.value().kind(),
                    place: self.mic.value(),
                    distance: self.distance.value(),
                },
                second_mic: self.second_mic.value().kind().map(|kind| Mic {
                    kind,
                    place: self.second_place.value(),
                    distance: 0.0,
                }),
                mix: self.mix.value(),
                low_cut: self.low_cut.value(),
                high_cut: self.high_cut.value(),
                responses: self.responses.each_ref().map(|response| response.sent.clone()),
                blend: self.blend.value(),
                second_db: self.second.value(),
                align_ms: self.align.value(),
            },
        )
    }

    fn files(&self) -> Vec<Arc<FileSlot>> {
        self.responses.iter().map(|response| response.file.clone()).collect()
    }

    fn follower(&self) -> Self {
        Self { responses: self.responses.clone(), ..Self::new("") }
    }
}

impl EffectKnobs for PitchParams {
    type Settings = PitchSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Pitch"), false),
            semitones: FloatParam::new(
                name("Pitch Semitones"),
                12.0,
                FloatRange::Linear { min: -12.0, max: 12.0 },
            )
            .with_step_size(1.0)
            .with_unit(" st")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            fine: FloatParam::new(
                name("Pitch Fine"),
                0.0,
                FloatRange::Linear { min: -50.0, max: 50.0 },
            )
            .with_unit(" ct")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            mix: percent(&name("Pitch Mix"), 0.5),
            poly: BoolParam::new(name("Pitch Poly"), false),
            fast: BoolParam::new(name("Pitch Fast"), false),
            semitones_2: semitones(&name("Pitch Voice 2"), 7.0),
            level_2: percent(&name("Pitch Voice 2 Level"), 0.0),
            semitones_3: semitones(&name("Pitch Voice 3"), 12.0),
            level_3: percent(&name("Pitch Voice 3 Level"), 0.0),
            pan: panning(&name("Pitch Pan")),
            pan_2: panning(&name("Pitch Voice 2 Pan")),
            pan_3: panning(&name("Pitch Voice 3 Pan")),
            loose: percent(&name("Pitch Loose"), 0.0),
            key: EnumParam::new(name("Pitch Key"), KeyNote::C),
            scale: EnumParam::new(name("Pitch Scale"), ScaleKind::Chromatic),
            kind: EnumParam::new(name("Pitch Type"), PitchType::Shift),
            first: percent(&name("Pitch Octave Down"), 0.7),
            second: percent(&name("Pitch Two Down"), 0.0),
            dry: percent(&name("Pitch Dry"), 1.0),
            tone: hertz(&name("Pitch Tone"), 600.0, 100.0, 4_000.0),
        }
    }

    fn settings(&self, _tempo: f32) -> (bool, PitchSettings) {
        (
            self.on.value(),
            PitchSettings {
                kind: self.kind.value().kind(),
                octaves: OctaveSettings {
                    first: self.first.value(),
                    second: self.second.value(),
                    dry: self.dry.value(),
                    tone_hz: self.tone.value(),
                },
                shifting: match (self.poly.value(), self.fast.value()) {
                    (false, _) => Shifting::Mono,
                    (true, false) => Shifting::Poly,
                    (true, true) => Shifting::Fast,
                },
                voices: [
                    Voice {
                        semitones: self.semitones.value() + self.fine.value() / 100.0,
                        level: 1.0,
                        pan: self.pan.value(),
                    },
                    Voice {
                        semitones: self.semitones_2.value(),
                        level: self.level_2.value(),
                        pan: self.pan_2.value(),
                    },
                    Voice {
                        semitones: self.semitones_3.value(),
                        level: self.level_3.value(),
                        pan: self.pan_3.value(),
                    },
                ],
                scale: self
                    .scale
                    .value()
                    .notes()
                    .map(|notes| Scale { key: self.key.value() as u8, notes }),
                loose: self.loose.value(),
                mix: self.mix.value(),
            },
        )
    }
}

impl SequencerParams {
    /// The pattern it plays, built in or drawn.
    pub fn steps(&self) -> Steps {
        self.pattern.value().steps().map_or_else(
            || Steps {
                semitones: self.drawn.each_ref().map(|step| step.value.value() as i8),
                count: self.count.value() as usize,
            },
            Steps::new,
        )
    }
}

impl TremoloParams {
    /// How far each step of the pattern is open, built in or drawn.
    pub fn steps(&self) -> [f32; STEPS] {
        let built_in = self.pattern.value().steps();
        std::array::from_fn(|step| match built_in {
            Some(steps) => f32::from(steps >> (STEPS - 1 - step) & 1),
            None => self.drawn[step].value.value(),
        })
    }
}

impl EffectKnobs for SequencerParams {
    type Settings = SequencerSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Sequencer"), false),
            pattern: EnumParam::new(name("Sequencer Pattern"), StepPattern::MajorArpeggio),
            drawn: std::array::from_fn(|step| SequencerStep {
                value: semitones(&name(&format!("Sequencer Step {}", step + 1)), 0.0),
            }),
            count: IntParam::new(
                name("Sequencer Steps"),
                8,
                IntRange::Linear { min: 1, max: STEPS as i32 },
            ),
            division: EnumParam::new(name("Sequencer Division"), Division::Sixteenth),
            glide: percent(&name("Sequencer Glide"), 0.0),
            mix: percent(&name("Sequencer Mix"), 1.0),
        }
    }

    fn settings(&self, tempo: f32) -> (bool, SequencerSettings) {
        (
            self.on.value(),
            SequencerSettings {
                rate_hz: 1.0 / self.division.value().seconds(tempo),
                steps: self.steps(),
                glide: self.glide.value(),
                mix: self.mix.value(),
            },
        )
    }

    fn cycle(&self, tempo: f32) -> Option<f64> {
        Some(self.steps().count as f64 * beats(&self.division, tempo))
    }
}

impl EffectKnobs for SynthVoiceParams {
    type Settings = SynthVoiceSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Synth Voice"), false),
            wave: EnumParam::new(name("Synth Voice Wave"), WaveShape::Saw),
            octave: FloatParam::new(
                name("Synth Voice Octave"),
                0.0,
                FloatRange::Linear { min: -2.0, max: 2.0 },
            )
            .with_step_size(1.0)
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            sub: percent(&name("Synth Voice Sub"), 0.0),
            detune: FloatParam::new(
                name("Synth Voice Detune"),
                0.0,
                FloatRange::Linear { min: 0.0, max: 50.0 },
            )
            .with_unit(" ct")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            glide: milliseconds(&name("Synth Voice Glide"), 15.0, 1.0, 500.0),
            vibrato: FloatParam::new(
                name("Synth Voice Vibrato"),
                0.0,
                FloatRange::Linear { min: 0.0, max: 60.0 },
            )
            .with_unit(" ct")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            // The 5 to 7 a second that string and brass players use.
            vibrato_rate: rate(&name("Synth Voice Vibrato Rate"), 5.5, 3.0, 9.0),
            scoop: FloatParam::new(
                name("Synth Voice Scoop"),
                0.0,
                FloatRange::Linear { min: 0.0, max: 200.0 },
            )
            .with_unit(" ct")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            breath: percent(&name("Synth Voice Breath"), 0.0),
            chiff: percent(&name("Synth Voice Chiff"), 0.0),
            attack: milliseconds(&name("Synth Voice Attack"), 5.0, 1.0, 1_000.0),
            decay: FloatParam::new(
                name("Synth Voice Decay"),
                DECAY_HELD,
                logarithmic(0.1, DECAY_HELD),
            )
            .with_value_to_string(std::sync::Arc::new(|seconds| match seconds {
                held if held >= DECAY_HELD => "Held".to_owned(),
                seconds => format!("{seconds:.1} s"),
            }))
            // A number stops short of Held, so that what shows as "12.0 s" reads back as it.
            .with_string_to_value(std::sync::Arc::new(|text| match text.trim() {
                held if held.eq_ignore_ascii_case("held") => Some(DECAY_HELD),
                text => {
                    let seconds: f32 = text.trim_end_matches('s').trim_end().parse().ok()?;
                    Some(seconds.min(DECAY_HELD - 0.01))
                }
            })),
            release: milliseconds(&name("Synth Voice Release"), 120.0, 10.0, 2_000.0),
            mix: percent(&name("Synth Voice Mix"), 1.0),
            body: EnumParam::new(name("Synth Voice Body"), BodyType::None),
            dynamics: percent(&name("Synth Voice Dynamics"), 0.0),
        }
    }

    fn settings(&self, _tempo: f32) -> (bool, SynthVoiceSettings) {
        (
            self.on.value(),
            SynthVoiceSettings {
                wave: self.wave.value().wave(),
                octave: self.octave.value(),
                sub: self.sub.value(),
                detune_cents: self.detune.value(),
                glide_ms: self.glide.value(),
                vibrato_cents: self.vibrato.value(),
                vibrato_hz: self.vibrato_rate.value(),
                scoop_cents: self.scoop.value(),
                breath: self.breath.value(),
                chiff: self.chiff.value(),
                attack_ms: self.attack.value(),
                decay_seconds: match self.decay.value() {
                    held if held >= DECAY_HELD => f32::INFINITY,
                    seconds => seconds,
                },
                release_ms: self.release.value(),
                body: self.body.value().kind(),
                dynamics: self.dynamics.value(),
                mix: self.mix.value(),
            },
        )
    }
}

impl EffectKnobs for SwellParams {
    type Settings = SwellSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Swell"), false),
            threshold: decibels(&name("Swell Threshold"), -50.0, -80.0, -10.0),
            attack: milliseconds(&name("Swell Attack"), 300.0, 5.0, 3_000.0),
        }
    }

    fn settings(&self, _tempo: f32) -> (bool, SwellSettings) {
        (
            self.on.value(),
            SwellSettings { threshold_db: self.threshold.value(), attack_ms: self.attack.value() },
        )
    }
}

impl EffectKnobs for VocoderParams {
    type Settings = VocoderSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Vocoder"), false),
            response: milliseconds(&name("Vocoder Response"), 10.0, 2.0, 100.0),
            fine: BoolParam::new(name("Vocoder Fine Bands"), false),
            clarity: percent(&name("Vocoder Clarity"), 0.0),
            formant: FloatParam::new(
                name("Vocoder Formant"),
                0.0,
                FloatRange::Linear { min: -12.0, max: 12.0 },
            )
            .with_unit(" st")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            hiss: percent(&name("Vocoder Hiss"), 0.3),
            gate: decibels(&name("Vocoder Gate"), -45.0, -80.0, -20.0),
            mix: percent(&name("Vocoder Mix"), 1.0),
        }
    }

    fn settings(&self, _tempo: f32) -> (bool, VocoderSettings) {
        (
            self.on.value(),
            VocoderSettings {
                response_ms: self.response.value(),
                fine: self.fine.value(),
                clarity: self.clarity.value(),
                formant: self.formant.value(),
                hiss: self.hiss.value(),
                gate_db: self.gate.value(),
                mix: self.mix.value(),
            },
        )
    }
}

impl EffectKnobs for RingModParams {
    type Settings = RingModSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Ring Mod"), false),
            mode: EnumParam::new(name("Ring Mod Mode"), RingModeParam::Ring),
            frequency: hertz(&name("Ring Mod Frequency"), 220.0, 1.0, 3_000.0),
            follow: BoolParam::new(name("Ring Mod Follow"), false),
            interval: semitones(&name("Ring Mod Interval"), 12.0),
            feedback: percent_between(&name("Ring Mod Feedback"), 0.0, 0.0, 0.95),
            mix: percent(&name("Ring Mod Mix"), 1.0),
        }
    }

    fn settings(&self, _tempo: f32) -> (bool, RingModSettings) {
        (
            self.on.value(),
            RingModSettings {
                mode: self.mode.value().mode(),
                interval: self.follow.value().then(|| self.interval.value()),
                feedback: self.feedback.value(),
                hz: self.frequency.value(),
                mix: self.mix.value(),
            },
        )
    }
}

impl EffectKnobs for ModulatorParams {
    type Settings = ModulatorSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}Modulation {name}");
        Self {
            on: switch(&format!("{prefix}Modulation"), false),
            kind: EnumParam::new(name("Type"), ModulatorType::Chorus),
            sync: BoolParam::new(name("Sync"), false),
            length: EnumParam::new(name("Length"), LfoLength::Bar),
            rate: rate(&name("Rate"), 0.6, 0.02, 8.0),
            depth: percent(&name("Depth"), 0.5),
            low_cut: cut(&name("Low Cut"), LOWEST_HZ, 1_000.0, LOWEST_HZ),
            tone: cut(&name("Tone"), 1_000.0, HIGHEST_HZ, HIGHEST_HZ),
            stages: EnumParam::new(name("Stages"), PhaserStages::Six),
            centre: hertz(&name("Centre"), 800.0, 200.0, 4_000.0),
            feedback: percent_between(&name("Feedback"), 0.5, -0.9, 0.9),
            fast: BoolParam::new(name("Fast"), false),
            brake: BoolParam::new(name("Brake"), false),
            ramp: milliseconds(&name("Ramp"), 700.0, 100.0, 3_000.0),
            drive: decibels(&name("Drive"), 0.0, 0.0, 30.0),
            distance: percent(&name("Distance"), 0.0),
            spread: percent(&name("Spread"), 1.0),
            mix: percent(&name("Mix"), 0.5),
        }
    }

    fn settings(&self, tempo: f32) -> (bool, ModulatorSettings) {
        let rate_hz = if self.sync.value() {
            tempo / 60.0 / self.length.value().beats() as f32
        } else {
            self.rate.value()
        };
        let (depth, mix) = (self.depth.value(), self.mix.value());
        let (centre_hz, feedback) = (self.centre.value(), self.feedback.value());
        let unless_off = |hz: f32, off: f32| (!is_off(hz, off)).then_some(hz);
        let chorus = |kind| {
            ModulatorSettings::Chorus(ChorusSettings {
                kind,
                rate_hz,
                depth,
                low_cut_hz: unless_off(self.low_cut.value(), LOWEST_HZ),
                high_cut_hz: unless_off(self.tone.value(), HIGHEST_HZ),
                mix,
            })
        };
        let flanger = |kind| {
            let settings = FlangerSettings { kind, rate_hz, depth, centre_hz, feedback, mix };
            ModulatorSettings::Flanger(settings)
        };
        let phaser = |kind| {
            let settings = PhaserSettings { kind, rate_hz, depth, centre_hz, feedback, mix };
            ModulatorSettings::Phaser(settings)
        };
        let settings = match self.kind.value() {
            ModulatorType::Chorus => chorus(ChorusKind::Clean),
            ModulatorType::Vintage => chorus(ChorusKind::Vintage),
            ModulatorType::Ensemble => chorus(ChorusKind::Ensemble),
            ModulatorType::Flanger => flanger(FlangerKind::Pedal),
            ModulatorType::Tape => flanger(FlangerKind::Tape),
            ModulatorType::Phaser => phaser(PhaserKind::Stages(self.stages.value().count())),
            ModulatorType::Vibe => phaser(PhaserKind::Vibe),
            ModulatorType::Rotary => ModulatorSettings::Rotary(RotarySettings {
                speed: match (self.brake.value(), self.fast.value()) {
                    (true, _) => RotarySpeed::Brake,
                    (false, true) => RotarySpeed::Fast,
                    (false, false) => RotarySpeed::Slow,
                },
                ramp_ms: self.ramp.value(),
                drive_db: self.drive.value(),
                distance: self.distance.value(),
                spread: self.spread.value(),
                depth,
                mix,
            }),
        };
        (self.on.value(), settings)
    }

    fn cycle(&self, _tempo: f32) -> Option<f64> {
        let follows = self.sync.value() && self.kind.value() != ModulatorType::Rotary;
        follows.then(|| self.length.value().beats())
    }
}

impl EffectKnobs for TremoloParams {
    type Settings = TremoloSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Tremolo"), false),
            sync: BoolParam::new(name("Tremolo Sync"), false),
            division: EnumParam::new(name("Tremolo Division"), Division::Eighth),
            rate: rate(&name("Tremolo Rate"), 5.0, 0.1, 20.0),
            depth: percent(&name("Tremolo Depth"), 0.6),
            shape: percent(&name("Tremolo Shape"), 0.0),
            pan: BoolParam::new(name("Tremolo Pan"), false),
            kind: EnumParam::new(name("Tremolo Type"), TremoloType::Wave),
            restart: EnumParam::new(name("Tremolo Starts"), RestartBy::Never),
            pattern: EnumParam::new(name("Tremolo Pattern"), GatePattern::Trance),
            drawn: std::array::from_fn(|step| TremoloStep {
                value: percent(&name(&format!("Tremolo Step {}", step + 1)), 1.0),
            }),
            length: percent_between(&name("Tremolo Length"), 0.75, 0.05, 1.0),
            smooth: milliseconds(&name("Tremolo Smooth"), 3.0, 0.5, 50.0),
            release: percent_between(&name("Tremolo Release"), 0.6, 0.1, 1.0),
        }
    }

    fn settings(&self, tempo: f32) -> (bool, TremoloSettings) {
        (
            self.on.value(),
            TremoloSettings {
                kind: match self.kind.value() {
                    TremoloType::Wave => TremoloKind::Wave,
                    TremoloType::Harmonic => TremoloKind::Harmonic,
                    TremoloType::Optical => TremoloKind::Optical,
                    TremoloType::Pattern => TremoloKind::Pattern {
                        steps: self.steps(),
                        length: self.length.value(),
                        smooth_ms: self.smooth.value(),
                    },
                    TremoloType::Pump => TremoloKind::Pump { release: self.release.value() },
                },
                rate_hz: if self.sync.value() {
                    1.0 / self.division.value().seconds(tempo)
                } else {
                    self.rate.value()
                },
                restart: match self.restart.value() {
                    RestartBy::Never => Restart::Never,
                    RestartBy::Note => Restart::Note,
                    RestartBy::Sidechain => Restart::Sidechain,
                },
                depth: self.depth.value(),
                shape: self.shape.value(),
                pan: self.pan.value(),
            },
        )
    }

    fn cycle(&self, tempo: f32) -> Option<f64> {
        let steps = if self.kind.value() == TremoloType::Pattern { STEPS } else { 1 };
        self.sync.value().then(|| steps as f64 * beats(&self.division, tempo))
    }
}

impl EffectKnobs for GlitchParams {
    type Settings = GlitchSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Glitch"), false),
            mode: EnumParam::new(name("Glitch Mode"), GlitchModeParam::Stutter),
            hold: BoolParam::new(name("Glitch Hold"), false),
            division: EnumParam::new(name("Glitch Slice"), Division::Sixteenth),
            stop: milliseconds(&name("Glitch Stop Time"), 600.0, 50.0, 2_000.0),
        }
    }

    fn settings(&self, tempo: f32) -> (bool, GlitchSettings) {
        (
            self.on.value(),
            GlitchSettings {
                mode: self.mode.value().mode(),
                hold: self.hold.value(),
                slice_seconds: self.division.value().seconds(tempo),
                stop_seconds: self.stop.value() / 1000.0,
            },
        )
    }
}

impl EffectKnobs for DelayParams {
    type Settings = DelaySettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Delay"), true),
            sync: BoolParam::new(name("Delay Sync"), true),
            division: EnumParam::new(name("Delay Division"), Division::Quarter),
            time: milliseconds(&name("Delay Time"), 350.0, 1.0, 2_000.0),
            feedback: percent_between(&name("Delay Feedback"), 0.35, 0.0, 0.95),
            tone: hertz(&name("Delay Tone"), 6_000.0, 500.0, 20_000.0),
            modulation: percent(&name("Delay Modulation"), 0.0),
            ping_pong: BoolParam::new(name("Delay Ping-pong"), false),
            mix: percent(&name("Delay Mix"), 0.2),
            kind: EnumParam::new(name("Delay Type"), DelayType::Digital),
            low_cut: hertz(&name("Delay Low Cut"), 60.0, 20.0, 1_000.0),
            ducking: percent(&name("Delay Ducking"), 0.0),
            second_head: percent(&name("Delay Head 2"), 0.0),
            second_place: percent_between(&name("Delay Head 2 Place"), 0.75, 0.1, 0.95),
        }
    }

    fn settings(&self, tempo: f32) -> (bool, DelaySettings) {
        (
            self.on.value(),
            DelaySettings {
                seconds: if self.sync.value() {
                    self.division.value().seconds(tempo)
                } else {
                    self.time.value() / 1000.0
                },
                feedback: self.feedback.value(),
                tone_hz: self.tone.value(),
                mix: self.mix.value(),
                ping_pong: self.ping_pong.value(),
                modulation: self.modulation.value(),
                kind: self.kind.value().kind(),
                low_cut_hz: self.low_cut.value(),
                ducking: self.ducking.value(),
                second_head: self.second_head.value(),
                second_place: self.second_place.value(),
            },
        )
    }
}

impl EffectKnobs for ReverbParams {
    type Settings = ReverbSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Reverb"), true),
            pre_delay: FloatParam::new(name("Reverb Pre-delay"), 15.0, skewed(0.0, 200.0, 0.5))
                .with_unit(" ms")
                .with_value_to_string(formatters::v2s_f32_rounded(0)),
            size: percent(&name("Reverb Size"), 0.5),
            decay: FloatParam::new(name("Reverb Decay"), 1.8, skewed(0.2, 20.0, 0.35))
                .with_unit(" s")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            damping: percent(&name("Reverb Damping"), 0.4),
            shimmer: percent(&name("Reverb Shimmer"), 0.0),
            freeze: BoolParam::new(name("Reverb Freeze"), false),
            mix: percent(&name("Reverb Mix"), 0.25),
            kind: EnumParam::new(name("Reverb Type"), ReverbType::Natural),
            low_cut: hertz(&name("Reverb Low Cut"), 100.0, 20.0, 1_000.0),
            high_cut: hertz(&name("Reverb High Cut"), HIGHEST_CUT_HZ, 1_000.0, HIGHEST_CUT_HZ),
            modulation: percent(&name("Reverb Modulation"), 0.0),
            ducking: percent(&name("Reverb Ducking"), 0.0),
        }
    }

    fn settings(&self, _tempo: f32) -> (bool, ReverbSettings) {
        (
            self.on.value(),
            ReverbSettings {
                kind: self.kind.value().kind(),
                pre_delay_seconds: self.pre_delay.value() / 1000.0,
                size: self.size.value(),
                decay_seconds: self.decay.value(),
                damping: self.damping.value(),
                low_cut_hz: self.low_cut.value(),
                high_cut_hz: self.high_cut.value(),
                modulation: self.modulation.value(),
                shimmer: self.shimmer.value(),
                freeze: self.freeze.value(),
                ducking: self.ducking.value(),
                mix: self.mix.value(),
            },
        )
    }
}

const ALL_NOTES: u16 = 0xfff;

impl AutotuneParams {
    /// The notes of the scale in its key, one bit for each from C.
    pub fn scale_notes(&self) -> u16 {
        let key = self.key.value() as u8;
        let notes = self.scale.value().notes().unwrap_or(ALL_NOTES);
        (notes << key | notes >> (12 - key)) & ALL_NOTES
    }
}

impl EffectKnobs for AutotuneParams {
    type Settings = AutotuneSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Autotune"), false),
            key: EnumParam::new(name("Autotune Key"), KeyNote::C),
            scale: EnumParam::new(name("Autotune Scale"), ScaleKind::Chromatic),
            speed: FloatParam::new(name("Autotune Speed"), 20.0, skewed(0.0, 400.0, 0.4))
                .with_unit(" ms")
                .with_value_to_string(formatters::v2s_f32_rounded(0)),
            amount: percent(&name("Autotune Amount"), 1.0),
            mix: percent(&name("Autotune Mix"), 1.0),
            vibrato: percent(&name("Autotune Vibrato"), 0.0),
            left_out: IntParam::new(
                name("Autotune Left Out"),
                0,
                IntRange::Linear { min: 0, max: ALL_NOTES.into() },
            )
            .non_automatable(),
        }
    }

    fn settings(&self, _tempo: f32) -> (bool, AutotuneSettings) {
        let key = self.key.value() as u8;
        // The settings count from the key.
        let left_out = self.left_out.value() as u16;
        let left_out = (left_out >> key | left_out << (12 - key)) & ALL_NOTES;
        let notes = self.scale.value().notes().unwrap_or(ALL_NOTES) & !left_out;
        (
            self.on.value(),
            AutotuneSettings {
                scale: Scale { key, notes },
                speed_ms: self.speed.value(),
                amount: self.amount.value(),
                vibrato: self.vibrato.value(),
                mix: self.mix.value(),
            },
        )
    }
}

impl EffectKnobs for AcousticParams {
    type Settings = AcousticSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Acoustic"), false),
            kind: EnumParam::new(name("Acoustic Type"), AcousticType::Steel),
            body: percent(&name("Acoustic Body"), 0.5),
            tone: decibels(&name("Acoustic Tone"), 0.0, -12.0, 12.0),
            attack: percent(&name("Acoustic Attack"), 0.5),
            pairs: percent(&name("Acoustic Second Strings"), 0.6),
            mix: percent(&name("Acoustic Mix"), 1.0),
        }
    }

    fn settings(&self, _tempo: f32) -> (bool, AcousticSettings) {
        (
            self.on.value(),
            AcousticSettings {
                kind: self.kind.value().kind(),
                body: self.body.value(),
                tone_db: self.tone.value(),
                attack: self.attack.value(),
                pairs: self.pairs.value(),
                mix: self.mix.value(),
            },
        )
    }
}

impl EffectKnobs for SplitParams {
    type Settings = SplitSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Split"), false),
            // Half of each is the sound as it was, until something changes one of them.
            mix: percent(&name("Split Mix"), 0.5),
            spread: percent_between(&name("Split Spread"), 0.0, -1.0, 1.0),
        }
    }

    fn settings(&self, _tempo: f32) -> (bool, SplitSettings) {
        (self.on.value(), SplitSettings { mix: self.mix.value(), spread: self.spread.value() })
    }
}

impl EffectKnobs for ReturnParams {
    type Settings = ReturnSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Return"), false),
            level: decibels(&name("Return Level"), 0.0, -24.0, 12.0),
            last_only: BoolParam::new(name("Return Last Only"), false),
        }
    }

    fn settings(&self, _tempo: f32) -> (bool, ReturnSettings) {
        (
            self.on.value(),
            ReturnSettings { last_only: self.last_only.value(), level_db: self.level.value() },
        )
    }
}

impl EffectKnobs for WidthParams {
    type Settings = WidthSettings;

    fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            on: switch(&name("Width"), false),
            width: percent_between(&name("Width Amount"), 1.3, 0.0, 2.0),
            mono_below: hertz(&name("Width Mono Below"), 120.0, 20.0, 500.0),
            kind: EnumParam::new(name("Width Type"), WidthType::Stereo),
            time: milliseconds(&name("Width Double Time"), 14.0, 5.0, LONGEST_DOUBLE_MS),
        }
    }

    fn settings(&self, _tempo: f32) -> (bool, WidthSettings) {
        (
            self.on.value(),
            WidthSettings {
                kind: self.kind.value().kind(),
                width: self.width.value(),
                mono_below_hz: self.mono_below.value(),
                double_ms: self.time.value(),
            },
        )
    }
}

/// The synth voice's longest decay, which holds each note as long as the guitar's.
const DECAY_HELD: f32 = 12.0;

fn switch(effect: &str, on: bool) -> BoolParam {
    BoolParam::new(format!("{effect} On"), on)
}

/// From the left to the right, in the middle by default.
fn panning(name: &str) -> FloatParam {
    FloatParam::new(name, 0.0, FloatRange::Linear { min: -1.0, max: 1.0 })
        .with_value_to_string(formatters::v2s_f32_panning())
        .with_string_to_value(formatters::s2v_f32_panning())
}

/// A harmony voice's interval, two octaves either way.
fn semitones(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: -24.0, max: 24.0 })
        .with_step_size(1.0)
        .with_unit(" st")
        .with_value_to_string(formatters::v2s_f32_rounded(0))
}

/// Moves a filter away from where the effect's type has it.
fn octaves(name: &str) -> FloatParam {
    FloatParam::new(name, 0.0, FloatRange::Linear { min: -2.0, max: 2.0 })
        .with_unit(" oct")
        .with_value_to_string(formatters::v2s_f32_rounded(1))
}

fn skewed(min: f32, max: f32, factor: f32) -> FloatRange {
    FloatRange::Skewed { min, max, factor }
}

/// Puts the geometric middle at the centre of the knob, which is where an even sweep needs it.
fn logarithmic(min: f32, max: f32) -> FloatRange {
    let middle = ((min * max).sqrt() - min) / (max - min);
    skewed(min, max, 0.5f32.ln() / middle.ln())
}

fn hertz(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, logarithmic(min, max))
        .with_value_to_string(formatters::v2s_f32_hz_then_khz(0))
        .with_string_to_value(formatters::s2v_f32_hz_then_khz())
}

fn is_off(hz: f32, off: f32) -> bool {
    (hz / off - 1.0).abs() < 1e-3
}

/// A filter that is off at one end of its range, which is also its default.
fn cut(name: &str, min: f32, max: f32, off: f32) -> FloatParam {
    let hertz = formatters::v2s_f32_hz_then_khz(0);
    FloatParam::new(name, off, logarithmic(min, max))
        .with_value_to_string(Arc::new(move |value| {
            if is_off(value, off) { "Off".to_owned() } else { hertz(value) }
        }))
        .with_string_to_value(Arc::new(move |text| {
            if text.trim().eq_ignore_ascii_case("off") {
                Some(off)
            } else {
                formatters::s2v_f32_hz_then_khz()(text)
            }
        }))
}

/// Speeds of a wave, in hertz with two decimals.
pub fn rate(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, skewed(min, max, 0.4))
        .with_unit(" Hz")
        .with_value_to_string(formatters::v2s_f32_rounded(2))
}

fn q(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, skewed(min, max, 0.5))
        .with_value_to_string(formatters::v2s_f32_rounded(2))
}

fn ratio(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, skewed(1.0, 20.0, 0.4))
        .with_value_to_string(formatters::v2s_compression_ratio(1))
        .with_string_to_value(formatters::s2v_compression_ratio())
}

pub fn milliseconds(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, logarithmic(min, max))
        .with_unit(" ms")
        .with_value_to_string(formatters::v2s_f32_rounded(if min < 1.0 { 1 } else { 0 }))
}

pub fn decibels(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min, max })
        .with_unit(" dB")
        .with_value_to_string(formatters::v2s_f32_rounded(1))
}

pub fn percent(name: &str, default: f32) -> FloatParam {
    percent_between(name, default, 0.0, 1.0)
}

fn percent_between(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min, max })
        .with_unit("%")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::dsp::chain::Chain;
    use crate::files::Status;
    use crate::library::tests::Folder;

    #[test]
    fn places_belong_to_their_effects_and_always_make_a_whole_order() {
        let params = &EightfoldParams::default().layers[0];
        assert_eq!(params.order(), Stage::ALL);
        let map = params.param_map();
        for stage in Stage::ALL {
            let (id, name) = PLACES[stage as usize];
            assert_eq!(params.switch(stage).name(), format!("{name} On"));
            let switch_id = id.replace("_pl", "_on");
            let (_, switch, _) = map.iter().find(|(id, ..)| *id == switch_id).expect(id);
            assert_eq!(*switch, params.switch(stage).as_ptr());
        }

        // The reverb first, sharing its place with the gate, which goes before it by default.
        // SAFETY: `params` is alive and nothing else uses it.
        unsafe { params.places.of(Stage::Reverb).as_ptr()._internal_set_normalized_value(0.0) };
        let order = params.order();
        assert_eq!(order[..3], [Stage::Gate, Stage::Reverb, Stage::Eq]);
        assert!(Stage::ALL.iter().all(|stage| order.contains(stage)));
    }

    #[test]
    fn states_lacking_settings_get_their_defaults() {
        let mut saved = BTreeMap::from([("dl_pl".to_owned(), ParamValue::I32(0))]);
        add_missing(&mut saved);
        assert_eq!(saved.len(), EightfoldParams::default().param_map().len());
        assert!(matches!(saved["dl_pl"], ParamValue::I32(0)), "a saved place stays");
        assert!(matches!(saved["eq_pl"], ParamValue::I32(1)));
        assert!(matches!(saved["ly_on"], ParamValue::Bool(true)));
        assert!(matches!(saved["l2_ly_on"], ParamValue::Bool(false)));
    }

    #[test]
    fn the_input_gain_adds_to_the_trim() {
        let params = EightfoldParams::default();
        assert_eq!(params.settings(120.0).input_db, 0.0);
        let trim = &params.trim;
        // SAFETY: `params` is alive and nothing else uses it.
        unsafe {
            trim.input.as_ptr()._internal_set_normalized_value(trim.input.preview_normalized(-6.0));
            trim.gain.as_ptr()._internal_set_normalized_value(trim.gain.preview_normalized(40.0));
        }
        assert!((params.settings(120.0).input_db - 34.0).abs() < 0.01);
    }

    #[test]
    fn layers_add_settings_only_behind_the_old_ones() {
        let params = EightfoldParams::default();
        let map = params.param_map();
        let ids: Vec<&str> = map.iter().map(|(id, ..)| id.as_str()).collect();
        let at = |id: &str| ids.iter().position(|found| *found == id).expect(id);
        assert_eq!(at("lm_on"), at("wd_mn") + 1, "the limiter still follows the width");
        assert_eq!(at("gt_pl"), at("lm_tp") + 1);
        assert_eq!(at("ly_on"), at("wd_pl") + 1);
        assert_eq!(at("am_ms"), at("am_tr") + 1);
        assert!(at("am_pr") > at("l3_wd_pl") && at("sp_on") > at("l3_wd_pl"));
        // SAFETY: `params` is still alive.
        let names: BTreeSet<_> = map.iter().map(|(_, param, _)| unsafe { param.name() }).collect();
        assert_eq!(names.len(), ids.len(), "every setting has its own name");
        assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), ids.len());
    }

    fn set(params: &dyn Params, knobs: f32) {
        for (id, param, _) in params.param_map() {
            let value = if id.ends_with("_on") { 1.0 } else { knobs };
            // SAFETY: the tests keep the parameters alive and use them on one thread.
            unsafe { param._internal_set_normalized_value(value) };
        }
    }

    fn copy(stage: Stage, after: Option<Stage>, knobs: f32) -> CopyParams {
        let copy = CopyParams::new(Arc::new(EffectParams::new(stage)), after);
        set(copy.knobs.params(), knobs);
        copy
    }

    /// Whatever its knobs say, and also in what follows the song or listens to the playing.
    #[test]
    fn a_copy_sounds_just_like_the_first() {
        const RATE: f32 = 48_000.0;
        let tone = |i: usize| {
            let t = (i % 9_600) as f32 / RATE;
            let wave = |h: f32| (std::f32::consts::TAU * 110.0 * h * t).sin() / h;
            0.3 * (-20.0 * t).exp() * (wave(1.0) + wave(2.0) + wave(3.0))
        };
        let input: Vec<f32> = (0..24_000).map(tone).collect();
        let voice: Vec<f32> = input.iter().rev().copied().collect();
        let play = |params: &EightfoldParams| {
            let mut chain = Chain::new(RATE);
            params.attach(chain.publisher(RATE));
            // The sides differ, or the width would have nothing to do.
            let (mut left, mut right) = (input.clone(), input.clone());
            right.rotate_right(20);
            for (index, (left, right)) in
                left.chunks_mut(512).zip(right.chunks_mut(512)).enumerate()
            {
                if index == 10 {
                    chain.align(&params.cycles(97.0), 97.0, 3.3);
                }
                let key = &voice[index * 512..][..left.len()];
                chain.process(&params.settings(97.0), left, right, Some([key, key]));
            }
            (left, right, chain.latency())
        };
        let silent = || {
            let params = EightfoldParams::default();
            for stage in [Stage::Delay, Stage::Reverb] {
                let switch = params.layers[0].switch(stage).as_ptr();
                // SAFETY: as in `set`.
                unsafe { switch._internal_set_normalized_value(0.0) };
            }
            params
        };
        let dry = play(&silent());
        for stage in Stage::ALL {
            let mut heard = false;
            for knobs in [0.35, 0.65] {
                let first = silent();
                let own = copy(stage, None, knobs);
                let ids: BTreeSet<_> =
                    own.knobs.params().param_map().into_iter().map(|(id, ..)| id).collect();
                for (id, param, _) in first.layers[0].param_map() {
                    if ids.contains(&id) {
                        let value = if id.ends_with("_on") { 1.0 } else { knobs };
                        // SAFETY: as in `set`.
                        unsafe { param._internal_set_normalized_value(value) };
                    }
                }
                let copied = silent();
                copied.set_copies(0, vec![own]);
                let expected = play(&first);
                assert!(expected == play(&copied), "{} at {knobs}", stage_name(stage));
                heard |= expected != dry;
            }
            assert!(heard, "{} does nothing", stage_name(stage));
        }
    }

    #[test]
    fn copies_are_saved_with_the_project() {
        let params = EightfoldParams::default();
        let copies = vec![
            copy(Stage::Drive, Some(Stage::Drive), 0.3),
            copy(Stage::Drive, None, 0.8),
            copy(Stage::Wah, Some(Stage::Width), 0.6),
        ];
        params.set_copies(1, copies);
        let saved = params.serialize_fields();
        let other = EightfoldParams::default();
        other.set_copies(0, vec![copy(Stage::Eq, None, 0.5)]);
        other.deserialize_fields(&saved);
        assert!(other.copies(0).is_empty());
        let restored = other.copies(1);
        assert_eq!(restored.len(), 3);
        for (a, b) in params.copies(1).iter().zip(&restored) {
            assert!(a.after == b.after && a.knobs.stage() == b.knobs.stage());
            let maps = [a, b].map(|copy| copy.knobs.params().param_map());
            for ((id, a, _), (_, b, _)) in maps[0].iter().zip(&maps[1]) {
                // SAFETY: both copies are still alive.
                let (a, b) =
                    unsafe { (a.unmodulated_normalized_value(), b.unmodulated_normalized_value()) };
                assert!((a - b).abs() < 1e-5, "{id}: {a} became {b}");
            }
        }

        other.deserialize_fields(&BTreeMap::new());
        assert!(other.copies(1).is_empty(), "projects from before there were copies have none");
    }

    fn folder(name: &str) -> Folder {
        let folder = Folder::new(name);
        std::fs::create_dir_all(&folder.0).unwrap();
        folder
    }

    fn speaker(folder: &Folder, name: &str, samples: &[f32]) -> String {
        let path = folder.0.join(name);
        std::fs::write(&path, wav::tests::mono(48_000, samples)).unwrap();
        path.to_str().unwrap().to_owned()
    }

    /// Plays an impulse and returns what comes 2,000 samples after it, where only the test's
    /// speakers sound.
    fn echo(params: &EightfoldParams, chain: &mut Chain) -> f32 {
        let (mut left, mut right) = (vec![0.0; 9_600], vec![0.0; 9_600]);
        chain.process(&params.settings(120.0), &mut left, &mut right, None);
        (left, right) = (vec![0.0; 9_600], vec![0.0; 9_600]);
        (left[0], right[0]) = (1.0, 1.0);
        chain.process(&params.settings(120.0), &mut left, &mut right, None);
        let at = 2_000 + chain.latency();
        left[at - 5..at + 5].iter().map(|x| x.abs()).fold(0.0, f32::max)
    }

    #[test]
    fn files_are_saved_with_the_project_and_loaded_with_it() {
        let folder = folder("speakers");
        let mut samples = vec![0.0; 2_100];
        (samples[50], samples[2_050]) = (1.0, 0.9);
        let path = speaker(&folder, "my 4x12.wav", &samples);
        let project = || {
            let params = EightfoldParams::default();
            for stage in [Stage::Delay, Stage::Reverb] {
                let switch = params.layers[0].switch(stage).as_ptr();
                // SAFETY: as in `set`.
                unsafe { switch._internal_set_normalized_value(0.0) };
            }
            params
        };
        let switch_on = |params: &EightfoldParams| {
            let switch = params.layers[0].cabinet.on.as_ptr();
            // SAFETY: as in `set`.
            unsafe { switch._internal_set_normalized_value(1.0) };
        };
        let start = |params: &EightfoldParams| {
            let chain = Chain::new(48_000.0);
            params.attach(chain.publisher(48_000.0));
            chain
        };

        // One in the first cabinet, one in a copy.
        let params = project();
        let mut chain = start(&params);
        switch_on(&params);
        assert!(echo(&params, &mut chain) < 0.01);
        let slot = params.layers[0].cabinet.files()[0].clone();
        slot.choose(&path);
        params.load_files();
        params.finish_loading();
        assert!(slot.is_ready() && echo(&params, &mut chain) > 0.1);

        let copied = project();
        let copy = read_copies(&format!("c0 cb_ -\nc0_cb_on 1\nc0_cb_f2 {path}\n"));
        copied.set_copies(0, copy.clone());
        let mut chain = start(&copied);
        assert!(echo(&copied, &mut chain) > 0.1);
        // Brought back while the one before may still fade out.
        copied.set_copies(0, Vec::new());
        copied.set_copies(0, copy);
        copied.finish_loading();
        assert!(echo(&copied, &mut chain) > 0.1, "brought back");

        for (saved, on) in [(params.serialize_fields(), true), (copied.serialize_fields(), false)] {
            let other = project();
            if on {
                switch_on(&other);
            }
            // The state may come before the host starts to play or after.
            other.deserialize_fields(&saved);
            let mut chain = start(&other);
            assert!(echo(&other, &mut chain) > 0.1);
            other.deserialize_fields(&BTreeMap::new());
            assert!(echo(&other, &mut chain) < 0.01, "projects without files have none");
            other.deserialize_fields(&saved);
            assert!(echo(&other, &mut chain) > 0.1);
        }

        // A missing or damaged file says so, and the built-in cabinet plays.
        let bad = folder.0.join("bad.wav");
        std::fs::write(&bad, b"RIFF1234WAVEjunk").unwrap();
        let mut chain = start(&params);
        for (path, error) in [("gone.wav", "not found"), (bad.to_str().unwrap(), "without sound")] {
            slot.choose(path);
            params.load_files();
            params.finish_loading();
            let status = slot.status();
            let Status::Failed(message) = &status else { panic!("{status:?}") };
            assert!(message.contains(error), "{message}");
            assert!(echo(&params, &mut chain) < 0.01);
            assert_eq!(slot.path(), path, "it stays chosen, in case it comes back");
        }
    }

    #[test]
    fn a_capture_is_loaded_and_saved_with_its_amp() {
        let folder = folder("captures");
        let path = folder.0.join("my amp.nam");
        std::fs::write(&path, crate::dsp::capture_files::wavenet(44_100, "")).unwrap();
        let path = path.to_str().unwrap();
        let params = EightfoldParams::default();
        params.layers[1].amp.capture.file.choose(path);
        let copy = read_copies("c0 am_ -\nc0_am_on 1\n");
        copy[0].knobs.files()[0].choose(path);
        params.set_copies(0, copy);
        let other = EightfoldParams::default();
        other.deserialize_fields(&params.serialize_fields());
        let mut chain = Chain::new(48_000.0);
        other.attach(chain.publisher(48_000.0));
        assert!(other.layers[1].amp.capture.file.is_ready());
        let before = chain.latency();
        for _ in 0..2 {
            chain.process(&other.settings(120.0), &mut [0.0; 64], &mut [0.0; 64], None);
        }
        assert!(chain.latency() > before, "the copy's capture was made at another rate");
        std::fs::write(path, "{}").unwrap();
        other.deserialize_fields(&params.serialize_fields());
        let file = &other.layers[1].amp.capture.file;
        file.renew(48_000.0);
        file.load();
        assert_eq!(file.status(), Status::Failed("not a capture, or a damaged one".to_owned()));
    }

    /// A layer whose amp and cabinet, the first and a copy of each, all play files, and the paths
    /// of a capture and two speakers.
    fn with_files(folder: &Folder) -> (EightfoldParams, [String; 3]) {
        let capture = folder.0.join("amp.nam");
        std::fs::write(&capture, crate::dsp::capture_files::wavenet(48_000, "")).unwrap();
        let paths = [
            capture.to_str().unwrap().to_owned(),
            speaker(folder, "one.wav", &[0.2, 0.9, -0.3, 0.1]),
            speaker(folder, "two.wav", &[0.0, 0.5, 0.4, -0.2, 0.1]),
        ];
        let params = EightfoldParams::default();
        let layer = &params.layers[0];
        for stage in [Stage::Delay, Stage::Reverb] {
            // SAFETY: as in `set`.
            unsafe { layer.switch(stage).as_ptr()._internal_set_normalized_value(0.0) };
        }
        let copies = [Stage::Amp, Stage::Cabinet].map(|stage| {
            // SAFETY: as in `set`.
            unsafe { layer.switch(stage).as_ptr()._internal_set_normalized_value(1.0) };
            let of_stage = if stage == Stage::Amp { &paths[..1] } else { &paths[1..] };
            for (file, path) in layer.files_of(stage).iter().zip(of_stage) {
                file.choose(path);
            }
            let Link::Copy(knobs) = Link::First(stage).duplicate(layer) else { unreachable!() };
            CopyParams::new(knobs, Some(stage))
        });
        params.set_copies(0, copies.into());
        (params, paths)
    }

    /// Plays from the start, a tenth of a second at a time, with something done before each.
    fn play_files(params: &EightfoldParams, mut before: impl FnMut(usize)) -> Vec<f32> {
        let mut chain = Chain::new(48_000.0);
        params.attach(chain.publisher(48_000.0));
        let note = |i: usize| 0.2 * (i as f32 * 0.0144).sin();
        let mut output: Vec<f32> = (0..57_600).map(note).collect();
        for (round, left) in output.chunks_mut(4_800).enumerate() {
            before(round);
            let mut right = left.to_vec();
            chain.process(&params.settings(120.0), left, &mut right, None);
        }
        output
    }

    /// An effect that a source moves plays from other knobs, but the same files. They must sound
    /// on to the last bit when that starts, changes and ends, and through an undo.
    #[test]
    fn moving_knobs_and_undoing_leave_files_playing() {
        let folder = folder("moved");
        let (params, _) = with_files(&folder);
        let still = play_files(&params, |_| {});
        assert!(still[24_000..].iter().any(|x| x.abs() > 0.01));
        // The knobs that show as doing nothing, moved all the way, so that they really do nothing.
        let mut idle = Vec::new();
        for link in params.links(0).iter().filter(|link| !link.files(&params.layers[0]).is_empty())
        {
            let face = link.face(&params.layers[0]);
            let moves = params.moves(0, link);
            for label in &face.idle {
                let knob = face.knobs.iter().find(|knob| knob.label == *label).expect(label);
                let knob = moves.iter().find(|moves| knob.setting.is(moves.param)).unwrap();
                idle.push(knob.target.clone());
            }
        }
        assert_eq!(idle.len(), 26, "seven of each amp, six of each cabinet with both files");
        let saved = params.serialize_fields();
        let assign = |amount: f32| {
            for target in &idle {
                params.assign(0, Assignment::new(Source::Lfo1, target.clone(), amount));
            }
        };
        let moved = play_files(&params, |round| {
            match round {
                3 => assign(1.0),
                5 => assign(-0.5),
                7 => params.assignments(0).iter().for_each(|other| {
                    params.unassign(0, other.source, &other.target);
                }),
                8 => assign(1.0),
                9 => params.deserialize_fields(&saved),
                _ => return,
            }
            assert!(params.files().iter().all(|file| !file.is_waiting()), "nothing to load again");
        });
        assert!(params.assignments(0).is_empty());
        assert!(still == moved);
    }

    #[test]
    fn files_change_while_a_source_moves_their_effect() {
        let folder = folder("exchanged");
        let (params, [.., other]) = with_files(&folder);
        for link in params.links(0).iter().filter(|link| link.stage() == Stage::Cabinet) {
            let target = params.moves(0, link).remove(0).target;
            assert_eq!(target.id, "cb_on");
            params.assign(0, Assignment::new(Source::Lfo1, target, 0.0));
        }
        let before = play_files(&params, |_| {});
        let cabinets =
            || params.files().into_iter().filter(|file| file.id == "cb_f1").collect::<Vec<_>>();
        let changed = play_files(&params, |round| {
            if round == 4 {
                cabinets().iter().filter(|file| !file.path().is_empty()).for_each(|file| {
                    file.choose(&other);
                    file.load();
                });
            }
        });
        assert_eq!(before[..19_200], changed[..19_200]);
        // What was chosen on the way is what a fresh start with it sounds like.
        let after = play_files(&params, |_| {});
        assert!(before[48_000..] != after[48_000..]);
        for (at, (a, b)) in changed.iter().zip(&after).enumerate().skip(48_000) {
            assert!((a - b).abs() < 1e-3, "{a} instead of {b} at {at}");
        }
        let bend = |sound: &[f32]| {
            let bends = sound.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs());
            bends.fold(0.0f32, f32::max)
        };
        let usual = bend(&before[9_600..]).max(bend(&after[9_600..]));
        assert!(bend(&changed[9_600..]) < 2.0 * usual, "clicks");
    }

    /// Projects may come with more copies than play. Those wait in silence, and none gets lost.
    #[test]
    fn copies_beyond_the_limits_are_kept_but_silent() {
        let params = EightfoldParams::default();
        let many =
            |count: usize| (0..count).map(|_| copy(Stage::Width, None, 0.5)).collect::<Vec<_>>();
        let left_out = |params: &EightfoldParams, layer: usize| {
            let copies = params.copies(layer).into_iter().map(|copy| Link::Copy(copy.knobs));
            copies.map(|link| params.is_left_out(layer, &link)).filter(|out| *out).count()
        };
        params.set_copies(0, many(MOST_IN_LAYER - 1));
        assert!(params.has_room(0, 1));
        params.set_copies(0, many(MOST_IN_LAYER));
        assert!(!params.has_room(0, 1) && params.has_room(1, 1));
        assert_eq!(left_out(&params, 0), 0);
        params.set_copies(0, many(MOST_IN_LAYER + 3));
        params.set_copies(1, many(20));
        params.set_copies(2, many(20));
        assert_eq!([0, 1, 2].map(|layer| left_out(&params, layer)), [3, 0, 8]);
        assert!(!params.has_room(1, 1), "all layers together");

        let other = EightfoldParams::default();
        other.deserialize_fields(&params.serialize_fields());
        assert_eq!(other.serialize_fields(), params.serialize_fields());
        assert_eq!([0, 1, 2].map(|layer| left_out(&other, layer)), [3, 0, 8]);

        // One that is left out can't be heard until there is room, whatever moves it.
        let params = EightfoldParams::default();
        let mut copies = many(MOST_IN_LAYER);
        copies.iter().for_each(|copy| {
            // SAFETY: as in `set`.
            unsafe { copy.knobs.switch().as_ptr()._internal_set_normalized_value(0.0) };
        });
        copies.push(copy(Stage::Drive, None, 0.9));
        params.set_copies(0, copies);
        let link = Link::Copy(params.copies(0)[MOST_IN_LAYER].knobs.clone());
        let target = params.moves(0, &link).remove(1).target;
        params.assign(0, Assignment::new(Source::Lfo1, target, 0.5));
        let dry = play_files(&EightfoldParams::default(), |_| {});
        assert!(play_files(&params, |_| {}) == dry);
        params.remove(0, &Link::Copy(params.copies(0)[0].knobs.clone()));
        assert!(!params.is_left_out(0, &link));
        assert!(play_files(&params, |_| {}) != dry);
    }

    #[test]
    fn captures_beyond_the_limit_keep_their_files_and_wait() {
        let folder = folder("many");
        let path = folder.0.join("amp.nam");
        std::fs::write(&path, crate::dsp::capture_files::wire(48_000, "")).unwrap();
        let path = path.to_str().unwrap();
        let params = EightfoldParams::default();
        let copies = (0..MOST_CAPTURES).map(|_| copy(Stage::Amp, None, 0.5)).collect::<Vec<_>>();
        copies.iter().for_each(|copy| copy.knobs.files()[0].choose(path));
        params.set_copies(0, copies);
        let chain = Chain::new(48_000.0);
        params.attach(chain.publisher(48_000.0));
        let ready = || params.files().iter().filter(|file| file.is_ready()).count();
        assert_eq!(ready(), MOST_CAPTURES);

        // What plays goes on, wherever the new one is in the chain.
        let first = params.layers[0].amp.capture.file.clone();
        first.choose(path);
        params.load_files();
        params.finish_loading();
        assert_eq!(ready(), MOST_CAPTURES);
        let Status::Failed(why) = first.status() else { panic!("{:?}", first.status()) };
        assert!(why.contains("only 8"), "{why}");
        assert_eq!(first.path(), path);
        let other = EightfoldParams::default();
        other.deserialize_fields(&params.serialize_fields());
        assert_eq!(other.serialize_fields(), params.serialize_fields());

        params.remove(0, &Link::Copy(params.copies(0)[0].knobs.clone()));
        params.finish_loading();
        assert!(first.is_ready(), "there is room again");
    }

    fn holders(copies: &[CopyParams]) -> Vec<Option<(Stage, Option<u32>, f32)>> {
        let holder = |copy: &CopyParams| {
            let Subchain { holder, blend } = copy.within.as_ref()?;
            let number = copies.iter().find(|copy| Link::Copy(copy.knobs.clone()) == *holder);
            Some((holder.stage(), number.map(CopyParams::number), blend.value()))
        };
        copies.iter().map(holder).collect()
    }

    #[test]
    fn subchains_are_saved_and_undone_with_their_holders() {
        // The holder may come after what it holds, and all in a subchain share its blend.
        let text = "c0 dr_ in dl_ 1\nc1 dr_ in c2 0.25\nc2 eq_ rv_\nc3 ch_ in c2 0.25\n";
        let params = EightfoldParams::default();
        params.set_copies(0, read_copies(text));
        let expected = [
            Some((Stage::Delay, None, 1.0)),
            Some((Stage::Eq, Some(2), 0.25)),
            None,
            Some((Stage::Eq, Some(2), 0.25)),
        ];
        assert_eq!(holders(&params.copies(0)), expected);
        assert_eq!(write_copies(&params.copies(0)), text);
        let blend = |index: usize| params.copies(0)[index].within.clone().unwrap().blend;
        assert!(Arc::ptr_eq(&blend(1), &blend(3)));

        // Loading it again, as an undo does, leaves what plays in place.
        let saved = params.serialize_fields();
        let before = params.copies(0);
        params.deserialize_fields(&saved);
        let after = params.copies(0);
        assert!(before.iter().zip(&after).all(|(a, b)| Arc::ptr_eq(&a.knobs, &b.knobs)));
        assert_eq!(holders(&after), expected);
        let other = EightfoldParams::default();
        other.deserialize_fields(&saved);
        assert_eq!(write_copies(&other.copies(0)), text);
    }

    #[test]
    fn a_subchain_goes_with_its_holder_and_is_only_one_deep() {
        let params = EightfoldParams::default();
        params.set_copies(0, read_copies("c0 eq_ -\nc1 dr_ in c0 1\nc2 eq_ in dl_ 1\n"));
        for id in ["m1>c1_dr_dr", "m1>c2_eq_hc", "m1>dl_mx"] {
            params.assign(0, Assignment::read(id, 0.5).unwrap());
        }
        params.remove(0, &Link::Copy(params.copies(0)[0].knobs.clone()));
        assert_eq!(write_copies(&params.copies(0)), "c2 eq_ in dl_ 1\n");
        params.remove(0, &Link::First(Stage::Delay));
        assert!(params.copies(0).is_empty() && params.assignments(0).is_empty());

        // One in the subchain of another that is in one itself, or of one that isn't there.
        params.set_copies(0, read_copies("c0 eq_ in dl_ 1\nc1 dr_ in c0 1\nc2 eq_ in c9 1\n"));
        let within = holders(&params.copies(0));
        assert!(within[0].is_some() && within[1].is_none() && within[2].is_none(), "{within:?}");
    }

    #[test]
    fn copies_of_later_versions_are_left_out() {
        let text =
            "dr_on 1\nc0 zz_ -\nc0_zz_on 1\nc1 dr_ zz_\nc1_dr_on 1\nc1_dr_zz 4\nc1_dr_dr NaN\n";
        let copies = read_copies(text);
        assert_eq!(copies.len(), 1);
        assert_eq!(copies[0].knobs.stage(), Stage::Drive);
        assert_eq!(copies[0].after, Some(Stage::Drive));
        assert_eq!(write_copies(&copies), "c1 dr_ dr_\nc1_dr_on 1\n");
    }

    /// Hosts read back what a parameter shows when a value is typed or pasted in.
    #[test]
    fn only_a_plugin_nobody_touched_is_new() {
        let params = EightfoldParams::default();
        let loaded = EightfoldParams::default();
        loaded.deserialize_fields(&params.serialize_fields());
        assert!(loaded.is_new.load(Ordering::Relaxed), "some hosts load what they just saved");
        params.is_new.store(false, Ordering::Relaxed);
        loaded.deserialize_fields(&params.serialize_fields());
        assert!(!loaded.is_new.load(Ordering::Relaxed));
        let loaded = EightfoldParams::default();
        loaded.deserialize_fields(&BTreeMap::new());
        assert!(!loaded.is_new.load(Ordering::Relaxed), "a project from an older version");
    }

    #[test]
    fn projects_keep_the_gains_that_were_found() {
        let params = EightfoldParams::default();
        params.auto_level.found.input_db.store(12.5, Ordering::Relaxed);
        params.auto_level.found.output_db.store(-3.25, Ordering::Relaxed);
        let loaded = EightfoldParams::default();
        loaded.deserialize_fields(&params.serialize_fields());
        assert_eq!(loaded.auto_level.save(), "12.5 -3.25");
        assert_eq!(loaded.auto_level.input_db(), 0.0, "it is switched off");
        for damaged in ["", "x", "NaN inf", "9e9"] {
            loaded.auto_level.restore(damaged);
            let gain = loaded.auto_level.found.input_db.load(Ordering::Relaxed);
            assert!(gain.abs() <= 48.0, "{damaged}: {gain}");
        }
    }

    #[test]
    fn synth_voice_decay_reads_what_it_shows() {
        let params = EightfoldParams::default();
        let decay = params.layers[0].synth_voice.decay.as_ptr();
        for step in 0..=1000 {
            // SAFETY: `params` is alive and nothing else uses it.
            unsafe {
                let shown = decay.normalized_value_to_string(step as f32 / 1000.0, true);
                let read = decay.string_to_normalized_value(&shown).expect(&shown);
                assert_eq!(decay.normalized_value_to_string(read, true), shown);
            }
        }
    }
}
