//! Copies of effects, beyond the one of each that every layer has. They are built and freed off
//! the audio thread, which only swaps them in and out.

use std::sync::{Arc, Mutex, MutexGuard, TryLockError};

use super::delay_line::DelayLine;
use super::modulation::MovedKnobs;
use super::run::{Move, Node};
use super::stages::{CopySlot, EffectSettings};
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
}

/// A copy and its place: behind the first of an effect, or at the start of the layer. Those with
/// the same place keep the order they are listed in.
#[derive(Clone)]
pub struct Placed {
    pub knobs: Arc<dyn Knobs>,
    pub after: Option<Stage>,
}

/// An effect of a layer, by what is given to the [`Publisher`].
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

/// The copies a layer should have, with room for everything the audio thread keeps about them.
/// Once taken over, it carries what is no longer needed back to be freed.
pub struct LayerPlan {
    pub places: Vec<(Key, Option<Stage>)>,
    /// Those the layer doesn't have yet.
    pub copies: Vec<EffectCopy>,
    pub leaving: Vec<EffectCopy>,
    pub playing: Vec<Node>,
    pub wanted: Vec<Node>,
    pub moves: Vec<Move>,
    pub moved: Vec<(Node, Arc<dyn MovedKnobs>)>,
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
pub struct Mailbox(Mutex<Exchange>);

impl Mailbox {
    fn wait(&self) -> MutexGuard<'_, Exchange> {
        self.0.lock().unwrap_or_else(|error| error.into_inner())
    }

    /// For the audio thread: None while the other side holds it.
    fn peek(&self) -> Option<MutexGuard<'_, Exchange>> {
        match self.0.try_lock() {
            Ok(exchange) => Some(exchange),
            Err(TryLockError::Poisoned(error)) => Some(error.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        }
    }

    /// The next plan, if there is one.
    pub fn take(&self) -> Option<Box<Plan>> {
        self.peek()?.next.take()
    }

    /// Hands a used plan back, or leaves it where it is if that has to wait.
    pub fn give_back(&self, plan: &mut Option<Box<Plan>>) {
        if let Some(mut exchange) = self.peek()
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

/// Prepares the copies for a chain, on any thread but the audio thread.
pub struct Publisher {
    mailbox: Arc<Mailbox>,
    sample_rate: f32,
    /// The longest delay without any copies: what the limiter adds, and what a layer can.
    limiter_latency: usize,
    layer_latency: usize,
    /// The longest delay the lines last sent have room for.
    longest: usize,
    next_key: Key,
    sent: [Vec<Sent>; LAYERS],
    /// The most copies each layer ever had.
    most: [usize; LAYERS],
}

impl Publisher {
    pub fn new(
        mailbox: Arc<Mailbox>,
        sample_rate: f32,
        limiter_latency: usize,
        layer_latency: usize,
    ) -> Self {
        Self {
            mailbox,
            sample_rate,
            limiter_latency,
            layer_latency,
            longest: limiter_latency + layer_latency,
            next_key: 0,
            sent: Default::default(),
            most: [0; LAYERS],
        }
    }

    /// Gives every layer exactly these copies and moved knobs. Copies it already has play on.
    pub fn publish(&mut self, layers: &[Vec<Placed>; LAYERS], moved: [Vec<Moved>; LAYERS]) {
        let (recalled, _used) = {
            let mut exchange = self.mailbox.wait();
            (exchange.next.take(), exchange.used.take())
        };
        // What the audio thread never got goes along with this plan.
        let (mut built, mut lines) = match recalled {
            Some(plan) => (plan.layers.map(|layer| layer.copies), plan.lines),
            None => Default::default(),
        };
        let mut slowest = 0;
        let mut moved = moved.into_iter();
        let plans = std::array::from_fn(|layer| {
            let mut sent = std::mem::take(&mut self.sent[layer]);
            let mut places = Vec::with_capacity(layers[layer].len());
            let mut fresh = Vec::new();
            for Placed { knobs, after } in &layers[layer] {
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
                places.push((copy.key, *after));
                self.sent[layer].push(copy);
            }
            let latency = self.sent[layer].iter().map(|copy| copy.longest_latency).sum::<usize>();
            slowest = slowest.max(latency);

            let moved = moved.next().into_iter().flatten();
            let moved = moved.map(|Moved { owner, knobs }| match owner {
                Owner::First(stage) => (Node::First(stage), knobs),
                Owner::Copy(index) => (Node::Copy(places[index].0), knobs),
            });
            let moved = moved.collect();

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
            }
        });
        let longest = self.limiter_latency + self.layer_latency + slowest;
        if longest > self.longest {
            self.longest = longest;
            lines = Some(Lines::new(longest));
        }
        self.mailbox.wait().next = Some(Box::new(Plan { layers: plans, lines, earlier: None }));
    }
}
