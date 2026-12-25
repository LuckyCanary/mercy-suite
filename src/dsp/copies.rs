//! Copies of effects, beyond the one of each that every layer has. They are built and freed off
//! the audio thread, which only swaps them in and out.

use std::sync::Arc;

use super::delay_line::DelayLine;
use super::handover::Shared;
use super::modulation::MovedKnobs;
use super::run::{EffectId, Move, Node};
use super::stages::{CopySlot, EffectSettings};
use super::subchain::{Amount, Group};
use super::{BLOCK, LAYERS, Stage};

/// Where a copy gets its settings from. The audio thread reads them for every buffer, so that must
/// neither wait nor allocate.
pub trait Knobs: Send + Sync {
    fn stage(&self) -> Stage;

    /// Whether the copy is on, and its settings, which must be those of its effect.
    fn read(&self, tempo: f32) -> (bool, EffectSettings);

    /// How many beats the copy's wave lasts, if it follows the tempo.
    fn cycle(&self, tempo: f32) -> Option<f64>;

    /// Takes how far the copy just turned the sound down, for its meter.
    fn show_reduction(&self, _db: f32) {}
    /// Takes the loudest sample a gate listened to.
    fn show_heard(&self, _peak: f32) {}
}

/// A copy and its place: behind the first of an effect, or at the start of the layer. Those with
/// the same place keep the order they are listed in.
#[derive(Clone)]
pub struct Placed {
    pub knobs: Arc<dyn Knobs>,
    pub after: Option<Stage>,
    /// The subchain it is in instead, if it is in one.
    pub within: Option<Within>,
}

/// The subchain of an effect that isn't in one itself.
#[derive(Clone)]
pub struct Within {
    pub holder: Owner,
    /// How much of the subchain is heard if the holder has no mix. The same for all in it.
    pub blend: Arc<dyn Amount>,
}

/// An effect of a layer, by what is given to the [`Publisher`].
#[derive(Clone, Copy)]
pub enum Owner {
    First(Stage),
    /// By its index among the copies.
    Copy(usize),
}

/// The knobs of an effect that has some moved by sources, in place of its own.
pub struct Moved {
    pub owner: Owner,
    pub knobs: Arc<dyn MovedKnobs>,
}

/// Tells copies apart. Never used twice, so one that is removed and brought back starts anew.
pub type Key = u64;

/// A copy as it plays.
pub struct EffectCopy {
    pub key: Key,
    pub knobs: Arc<dyn Knobs>,
    /// As last read from the knobs.
    pub on: bool,
    pub settings: EffectSettings,
    pub slot: CopySlot,
}

impl EffectCopy {
    fn new(key: Key, knobs: Arc<dyn Knobs>, sample_rate: f32) -> Self {
        let slot = CopySlot::new(knobs.stage(), sample_rate);
        // The tempo only matters once it plays, and it is read again before that.
        let (on, settings) = knobs.read(120.0);
        Self { key, knobs, on, settings, slot }
    }

    pub fn latency(&self) -> usize {
        self.slot.latency(self.on, &self.settings)
    }
}

/// Where a copy goes in its layer.
#[derive(Clone, Copy)]
pub struct Place {
    pub key: Key,
    pub after: Option<Stage>,
    pub holder: Option<EffectId>,
}

/// The copies a layer should have, with room for everything the audio thread keeps about them.
/// Once taken over, it carries what is no longer needed back to be freed.
pub struct LayerPlan {
    pub places: Vec<Place>,
    /// Those the layer doesn't have yet.
    pub copies: Vec<EffectCopy>,
    pub leaving: Vec<EffectCopy>,
    pub playing: Vec<Node>,
    pub wanted: Vec<Node>,
    pub moves: Vec<Move>,
    pub moved: Vec<(EffectId, Arc<dyn MovedKnobs>)>,
    /// For holders that are new, or have a longer subchain than ever, with room for the others.
    pub groups: Vec<Group>,
    /// Empty, with room for those that are no longer needed.
    pub old_groups: Vec<Group>,
}

/// The delay lines that have to last as long as the slowest layer is late.
pub struct Lines {
    pub dry: [DelayLine; 2],
    pub played: DelayLine,
    pub voice: DelayLine,
    pub waiting: [[DelayLine; 2]; LAYERS],
}

impl Lines {
    /// For delays up to `longest` samples.
    pub fn new(longest: usize) -> Self {
        let pair = || std::array::from_fn(|_| DelayLine::new(longest));
        Self {
            dry: pair(),
            played: DelayLine::new(longest + BLOCK),
            voice: DelayLine::new(longest + BLOCK),
            waiting: std::array::from_fn(|_| pair()),
        }
    }

    /// Goes on in longer lines without losing any sound, and leaves the old ones there.
    pub fn move_into(&mut self, longer: &mut Self) {
        self.played.move_into(&mut longer.played);
        self.voice.move_into(&mut longer.voice);
        let pairs = self.waiting.iter_mut().zip(&mut longer.waiting);
        for (own, longer) in pairs.chain([(&mut self.dry, &mut longer.dry)]) {
            for (own, longer) in own.iter_mut().zip(longer) {
                own.move_into(longer);
            }
        }
    }
}

pub struct Plan {
    pub layers: [LayerPlan; LAYERS],
    /// Only when the copies can delay the sound for longer than any before.
    pub lines: Option<Lines>,
    /// Used plans that were handed back before this one and not freed yet.
    earlier: Option<Box<Plan>>,
}

#[derive(Default)]
struct Exchange {
    /// Newer than what the audio thread has.
    next: Option<Box<Plan>>,
    /// Handed back by the audio thread.
    used: Option<Box<Plan>>,
}

/// Where plans change hands.
#[derive(Default)]
pub struct Mailbox(Shared<Exchange>);

impl Mailbox {
    /// The next plan, if there is one.
    pub fn take(&self) -> Option<Box<Plan>> {
        self.0.peek()?.next.take()
    }

    /// Hands a used plan back, or leaves it where it is if that has to wait.
    pub fn give_back(&self, plan: &mut Option<Box<Plan>>) {
        if let Some(mut exchange) = self.0.peek()
            && let Some(mut plan) = plan.take()
        {
            // Dropping the one that lies here would free it on the audio thread.
            plan.earlier = exchange.used.take();
            exchange.used = Some(plan);
        }
    }
}

struct Sent {
    key: Key,
    knobs: Arc<dyn Knobs>,
    longest_latency: usize,
}

/// A [`Group`] the audio thread has or is about to get.
struct SentGroup {
    holder: EffectId,
    blend: Arc<dyn Amount>,
    longest: usize,
}

struct Whole;

impl Amount for Whole {
    fn get(&self) -> f32 {
        1.0
    }
}

/// Prepares the copies for a chain, on any thread but the audio thread.
pub struct Publisher {
    mailbox: Arc<Mailbox>,
    sample_rate: f32,
    /// The longest delays without any copies: what the limiter adds, and the first of each effect.
    limiter_latency: usize,
    first_latencies: [usize; Stage::ALL.len()],
    /// The longest delay the lines last sent have room for.
    longest: usize,
    next_key: Key,
    sent: [Vec<Sent>; LAYERS],
    groups: [Vec<SentGroup>; LAYERS],
    /// For splits without anything on their path yet. They have a mix of their own anyway.
    whole: Arc<dyn Amount>,
    /// The most copies each layer ever had.
    most: [usize; LAYERS],
    /// The same for groups.
    most_groups: [usize; LAYERS],
}

impl Publisher {
    pub fn new(
        mailbox: Arc<Mailbox>,
        sample_rate: f32,
        limiter_latency: usize,
        first_latencies: [usize; Stage::ALL.len()],
    ) -> Self {
        Self {
            mailbox,
            sample_rate,
            limiter_latency,
            first_latencies,
            longest: limiter_latency + first_latencies.iter().sum::<usize>(),
            next_key: 0,
            sent: Default::default(),
            groups: Default::default(),
            whole: Arc::new(Whole),
            most: [0; LAYERS],
            most_groups: [0; LAYERS],
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Gives every layer exactly these copies and moved knobs. Copies it already has play on.
    pub fn publish(&mut self, layers: &[Vec<Placed>; LAYERS], moved: [Vec<Moved>; LAYERS]) {
        let (recalled, _used) = {
            let mut exchange = self.mailbox.0.wait();
            (exchange.next.take(), exchange.used.take())
        };
        // What the audio thread never got goes along with this plan.
        let mut built: [Vec<EffectCopy>; LAYERS] = Default::default();
        let mut built_groups: [Vec<Group>; LAYERS] = Default::default();
        let mut lines = None;
        if let Some(plan) = recalled {
            lines = plan.lines;
            for (index, layer) in plan.layers.into_iter().enumerate() {
                built[index] = layer.copies;
                built_groups[index] = layer.groups;
            }
        }
        let mut slowest = 0;
        let mut moved = moved.into_iter();
        let plans = std::array::from_fn(|layer| {
            let mut sent = std::mem::take(&mut self.sent[layer]);
            let mut places = Vec::with_capacity(layers[layer].len());
            let mut fresh = Vec::new();
            for Placed { knobs, after, .. } in &layers[layer] {
                let known = sent.iter().position(|copy| Arc::ptr_eq(&copy.knobs, knobs));
                let copy = if let Some(index) = known {
                    let copy = sent.swap_remove(index);
                    let waiting = built[layer].iter().position(|built| built.key == copy.key);
                    fresh.extend(waiting.map(|index| built[layer].swap_remove(index)));
                    copy
                } else {
                    let copy = EffectCopy::new(self.next_key, knobs.clone(), self.sample_rate);
                    self.next_key += 1;
                    let longest_latency = copy.slot.get().longest_latency();
                    let key = copy.key;
                    fresh.push(copy);
                    Sent { key, knobs: knobs.clone(), longest_latency }
                };
                places.push(Place { key: copy.key, after: *after, holder: None });
                self.sent[layer].push(copy);
            }
            let keys: Vec<Key> = places.iter().map(|place| place.key).collect();
            let id = |owner: Owner| match owner {
                Owner::First(stage) => EffectId::First(stage),
                Owner::Copy(index) => EffectId::Copy(keys[index]),
            };
            for (place, placed) in places.iter_mut().zip(&layers[layer]) {
                place.holder = placed.within.as_ref().map(|within| id(within.holder));
            }
            let (groups, old_groups) = self.make_groups(
                layer,
                &layers[layer],
                &places,
                std::mem::take(&mut built_groups[layer]),
            );
            let latency = self.sent[layer].iter().map(|copy| copy.longest_latency).sum::<usize>();
            slowest = slowest.max(latency);

            let moved = moved.next().into_iter().flatten();
            let moved = moved.map(|Moved { owner, knobs }| (id(owner), knobs)).collect();

            let most = self.most[layer].max(places.len());
            self.most[layer] = most;
            let nodes = Stage::ALL.len() + most;
            // Those already playing join the new ones, also if they are about to leave.
            let mut copies = Vec::with_capacity(fresh.len() + most);
            copies.append(&mut fresh);
            LayerPlan {
                places,
                copies,
                leaving: Vec::with_capacity(most),
                playing: Vec::with_capacity(nodes),
                wanted: Vec::with_capacity(nodes),
                moves: Vec::with_capacity(nodes),
                moved,
                groups,
                old_groups,
            }
        });
        let longest = self.limiter_latency + self.first_latencies.iter().sum::<usize>() + slowest;
        if longest > self.longest {
            self.longest = longest;
            lines = Some(Lines::new(longest));
        }
        self.mailbox.0.wait().next = Some(Box::new(Plan { layers: plans, lines, earlier: None }));
    }
    /// What the layer needs to hold subchains besides what it has, and an empty list for what it
    /// hands back. `built` is what it never got.
    fn make_groups(
        &mut self,
        layer: usize,
        placed: &[Placed],
        places: &[Place],
        mut built: Vec<Group>,
    ) -> (Vec<Group>, Vec<Group>) {
        let known = &mut self.groups[layer];
        let is_there = |holder: EffectId| match holder {
            EffectId::First(_) => true,
            EffectId::Copy(key) => places.iter().any(|place| place.key == key),
        };
        known.retain(|group| is_there(group.holder));
        built.retain(|group| is_there(group.holder));
        // Splits need one even with an empty path. The first is there without being a copy.
        let split = |id| (id, self.whole.clone(), true);
        let mut wanted = vec![split(EffectId::First(Stage::Split))];
        for (place, placed) in places.iter().zip(placed) {
            if placed.knobs.stage() == Stage::Split && placed.within.is_none() {
                wanted.push(split(EffectId::Copy(place.key)));
            }
        }
        for (place, within) in places.iter().zip(placed.iter().map(|placed| &placed.within)) {
            let (Some(holder), Some(within)) = (place.holder, within) else { continue };
            if !wanted.iter().any(|(other, ..)| *other == holder) {
                wanted.push((holder, within.blend.clone(), false));
            }
        }
        let first_latencies = self.first_latencies.iter().sum::<usize>();
        let all = first_latencies
            + self.sent[layer].iter().map(|copy| copy.longest_latency).sum::<usize>();
        for (holder, blend, is_split) in wanted {
            let members = places.iter().zip(&self.sent[layer]);
            let members = members.filter(|(place, _)| place.holder == Some(holder));
            let own = match holder {
                EffectId::First(stage) => self.first_latencies[stage as usize],
                EffectId::Copy(key) => self.sent[layer]
                    .iter()
                    .find(|copy| copy.key == key)
                    .map_or(0, |copy| copy.longest_latency),
            };
            // With room for a slow effect from the start, as lines that grow have no sound yet that
            // is older than they were long.
            let subchain = own + members.map(|(_, copy)| copy.longest_latency).sum::<usize>();
            // A path waits for whatever follows its split.
            let longest = if is_split { all } else { subchain.max(first_latencies) };
            let sent = known.iter().position(|group| group.holder == holder);
            let fits = sent.is_some_and(|index| {
                known[index].longest >= longest && Arc::ptr_eq(&known[index].blend, &blend)
            });
            if fits {
                continue;
            }
            // Never shorter than before, as the sound in it is kept.
            let longest = longest.max(sent.map_or(0, |index| known[index].longest));
            known.retain(|group| group.holder != holder);
            known.push(SentGroup { holder, blend: blend.clone(), longest });
            built.retain(|group| group.holder != holder);
            let make = if is_split { Group::new_split } else { Group::new };
            built.push(make(holder, blend, longest, self.sample_rate));
        }
        let most = self.most_groups[layer].max(known.len());
        self.most_groups[layer] = most;
        // Those the audio thread has join the new ones, also if they are about to go.
        let most = 2 * most + built.len();
        let mut groups = Vec::with_capacity(most);
        groups.append(&mut built);
        (groups, Vec::with_capacity(most))
    }
}
