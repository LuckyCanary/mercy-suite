use super::layer::Heard;
use super::subchain::Mix;
use super::{BLOCK, Frame, lerp};

pub trait Effect {
    type Settings: Clone;

    /// Whether the effect repeats sound later. Its input then fades in too when it is switched on,
    /// or the first repeat would start with a click.
    const REPEATS: bool = false;

    /// Whether its mix goes by [`mix_gains`](super::mix_gains), if it has one.
    const EVEN_POWER: bool = false;

    /// The same for effects where it depends on the type.
    fn even_power(_settings: &Self::Settings) -> bool {
        Self::EVEN_POWER
    }

    /// How much of the effect is blended with the sound before it, for those that do so themselves.
    /// All the way up, only the effect must be left.
    fn mix(_settings: &mut Self::Settings) -> Option<&mut f32> {
        None
    }

    /// Replaces up to [`BLOCK`] frames with the processed signal.
    fn process(&mut self, settings: &Self::Settings, frames: &mut [Frame]);

    /// Forgets all sound and jumps to the next settings instead of gliding. Runs on the audio
    /// thread, so it must be cheap.
    fn reset(&mut self);

    /// The delay the effect adds with these settings, in samples.
    fn latency(&self, _settings: &Self::Settings) -> usize {
        0
    }

    /// The most [`latency`](Self::latency) can return.
    fn longest_latency(&self) -> usize {
        0
    }

    /// Hears what every layer hears, as late as the sound of the `count` frames processed next.
    fn listen(&mut self, _heard: &Heard, _late: usize, _count: usize) {}

    /// Puts the wave that follows the tempo at `phase`, from 0 to 1, for the next sample.
    fn align(&mut self, _phase: f32) {}
}

pub fn mix_of<E: Effect>(settings: &E::Settings) -> Option<Mix> {
    let even_power = E::even_power(settings);
    let mut settings = settings.clone();
    E::mix(&mut settings).map(|amount| Mix { amount: *amount, even_power })
}

/// What can be done to a slot without knowing which effect is in it.
pub trait AnySlot {
    fn longest_latency(&self) -> usize;
    fn listen(&mut self, heard: &Heard, late: usize, count: usize);
    fn align(&mut self, phase: f32);
    fn is_off(&self) -> bool;
    fn switch_off(&mut self);
    fn reset(&mut self);
}

/// Linear fade between off (0) and on (1).
pub struct Fader {
    value: f32,
    target: f32,
    step: f32,
    primed: bool,
}

impl Fader {
    pub fn new(sample_rate: f32) -> Self {
        Self { value: 0.0, target: 0.0, step: 1000.0 / (20.0 * sample_rate), primed: false }
    }

    /// The first setting after a [`reset`](Self::reset) applies at once.
    pub fn set(&mut self, on: bool) {
        self.target = if on { 1.0 } else { 0.0 };
        if !self.primed {
            self.value = self.target;
            self.primed = true;
        }
    }

    pub fn next(&mut self) -> f32 {
        let distance = self.target - self.value;
        self.value += distance.clamp(-self.step, self.step);
        self.value
    }

    /// Skips the fade. The next setting fades in again.
    pub fn switch_off(&mut self) {
        self.value = 0.0;
        self.target = 0.0;
        self.primed = true;
    }

    pub fn is_off(&self) -> bool {
        self.value == 0.0 && self.target == 0.0
    }

    pub fn is_fully_on(&self) -> bool {
        self.value == 1.0 && self.target == 1.0
    }

    pub fn reset(&mut self) {
        self.value = 0.0;
        self.target = 0.0;
        self.primed = false;
    }
}

/// An effect with a click-free on/off switch. It costs nothing while it is off.
pub struct Slot<E> {
    pub effect: E,
    fader: Fader,
}

impl<E: Effect> Slot<E> {
    pub fn new(sample_rate: f32, effect: E) -> Self {
        Self { effect, fader: Fader::new(sample_rate) }
    }

    pub fn process(&mut self, on: bool, settings: &E::Settings, frames: &mut [Frame]) {
        let was_off = self.fader.is_off();
        self.fader.set(on);
        if self.fader.is_off() {
            return;
        }
        if was_off {
            self.effect.reset();
        }

        let mut amounts = [0.0; BLOCK];
        let mut wet = [[0.0; 2]; BLOCK];
        let wet = &mut wet[..frames.len()];
        wet.copy_from_slice(frames);
        for (frame, amount) in wet.iter_mut().zip(&mut amounts) {
            *amount = self.fader.next();
            if E::REPEATS {
                *frame = frame.map(|sample| sample * *amount);
            }
        }
        self.effect.process(settings, wet);
        for ((frame, wet), amount) in frames.iter_mut().zip(wet).zip(amounts) {
            for (dry, wet) in frame.iter_mut().zip(wet) {
                *dry = lerp(*dry, *wet, amount);
            }
        }
    }

    /// Leaves the mixing to someone else.
    pub fn process_alone(&mut self, on: bool, settings: &E::Settings, frames: &mut [Frame]) {
        let mut settings = settings.clone();
        if let Some(mix) = E::mix(&mut settings) {
            *mix = 1.0;
        }
        self.process(on, &settings, frames);
    }

    /// The delay it adds, which counts only while it is on.
    pub fn latency(&self, on: bool, settings: &E::Settings) -> usize {
        if on { self.effect.latency(settings) } else { 0 }
    }
}

impl<E: Effect> AnySlot for Slot<E> {
    fn longest_latency(&self) -> usize {
        self.effect.longest_latency()
    }

    fn listen(&mut self, heard: &Heard, late: usize, count: usize) {
        self.effect.listen(heard, late, count);
    }

    fn align(&mut self, phase: f32) {
        self.effect.align(phase);
    }

    fn is_off(&self) -> bool {
        self.fader.is_off()
    }

    /// Stops at once. The next time it is on it fades in.
    fn switch_off(&mut self) {
        self.fader.switch_off();
    }

    fn reset(&mut self) {
        self.effect.reset();
        self.fader.reset();
    }
}
