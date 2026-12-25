//! Hands what is loaded from files over to the audio thread, and what it replaces back to be freed.

use std::mem::replace;
use std::sync::{Mutex, MutexGuard, TryLockError};

use super::{BLOCK, Frame};

/// A lock the audio thread never waits for.
#[derive(Default)]
pub struct Shared<T>(Mutex<T>);

impl<T> Shared<T> {
    pub fn new(item: T) -> Self {
        Self(Mutex::new(item))
    }

    pub fn wait(&self) -> MutexGuard<'_, T> {
        self.0.lock().unwrap_or_else(|error| error.into_inner())
    }

    /// For the audio thread: None while the other side holds it.
    pub fn peek(&self) -> Option<MutexGuard<'_, T>> {
        match self.0.try_lock() {
            Ok(guard) => Some(guard),
            Err(TryLockError::Poisoned(error)) => Some(error.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        }
    }
}

/// Between two sendings the audio thread takes one item at most, so it hands back no more than
/// what that replaces and what was still fading out before.
const MOST_USED: usize = 2;

struct Exchange<T> {
    /// Newer than what the audio thread has. Some(None) takes away what it has.
    next: Option<Option<Box<T>>>,
    used: Vec<Box<T>>,
}

/// Where one thing at a time changes hands, to a single effect.
pub struct Handover<T>(Shared<Exchange<T>>);

impl<T> Default for Handover<T> {
    fn default() -> Self {
        let exchange = Exchange { next: None, used: Vec::with_capacity(MOST_USED) };
        Self(Shared(Mutex::new(exchange)))
    }
}

impl<T> Handover<T> {
    /// From any thread but the audio thread.
    pub fn send(&self, item: Option<Box<T>>) {
        let room = Vec::with_capacity(MOST_USED);
        // Freed only once the lock is open again.
        let _replaced = {
            let mut exchange = self.0.wait();
            (exchange.next.replace(item), replace(&mut exchange.used, room))
        };
    }

    /// Sends what was loaded, or nothing in place of what could not be.
    pub fn send_loaded(&self, loaded: Option<Result<T, String>>) -> Result<(), String> {
        let (item, result) = match loaded {
            None => (None, Ok(())),
            Some(Ok(item)) => (Some(Box::new(item)), Ok(())),
            Some(Err(error)) => (None, Err(error)),
        };
        self.send(item);
        result
    }
}

/// The audio thread's end of a [`Handover`]: what it got last, and what that replaced until it has
/// faded out and gone back.
pub struct Received<T> {
    now: Option<Box<T>>,
    before: Option<Box<T>>,
    /// From 0, all of what was before, to 1.
    fade: f32,
    step: f32,
    primed: bool,
}

impl<T> Received<T> {
    pub fn new(sample_rate: f32) -> Self {
        let step = 1000.0 / (30.0 * sample_rate);
        Self { now: None, before: None, fade: 1.0, step, primed: false }
    }

    /// Takes what was sent, if anything. The first after a [`reset`](Self::reset) plays at once.
    pub fn update(&mut self, from: &Handover<T>) {
        if self.fade >= 1.0
            && let Some(mut exchange) = from.0.peek()
        {
            if exchange.used.len() < MOST_USED {
                exchange.used.extend(self.before.take());
            }
            if self.before.is_none()
                && let Some(next) = exchange.next.take()
            {
                self.before = replace(&mut self.now, next);
                self.fade = if self.primed { 0.0 } else { 1.0 };
            }
        }
        self.primed = true;
    }

    pub fn now(&self) -> Option<&T> {
        self.now.as_deref()
    }

    /// Whether anything still sounds.
    pub fn is_playing(&self) -> bool {
        self.now.is_some() || self.fade < 1.0
    }

    /// Fills `output` with the sound of what there is, silence for nothing. `play` must do the
    /// same with one of the items.
    pub fn play(&mut self, output: &mut [Frame], play: impl Fn(&mut T, &mut [Frame])) {
        let fading = self.fade < 1.0;
        match &mut self.now {
            Some(now) => play(now, output),
            None => output.fill([0.0; 2]),
        }
        if !fading {
            return;
        }
        let mut old = [[0.0; 2]; BLOCK];
        let old = &mut old[..output.len()];
        if let Some(before) = &mut self.before {
            play(before, old);
        }
        for (new, old) in output.iter_mut().zip(old) {
            self.fade = (self.fade + self.step).min(1.0);
            for (new, old) in new.iter_mut().zip(old) {
                *new = super::lerp(*old, *new, self.fade);
            }
        }
    }

    pub fn reset(&mut self, reset: impl Fn(&mut T)) {
        self.now.as_deref_mut().map(reset);
        self.fade = 1.0;
        self.primed = false;
    }
}
