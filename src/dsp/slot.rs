use super::layer::Heard;
use super::subchain::Mix;
use super::{BLOCK, Frame, lerp};

pub trait Effect {
    type Settings: Clone;

    /// Whether the effect repeats sound later. Its input then fades in too when it is switched on,
    /// or the first repeat would start with a click.
    const REPEATS: bool = false;

    /// How long the effect can be silent and still have sound to come, in seconds. Such an effect
    /// rings out when it is switched off: it takes no new sound, and what it holds dies away.
    const RINGS_OUT: Option<f32> = None;

    /// Whether what it holds dies away at all with these settings.
    fn dies_away(_settings: &Self::Settings) -> bool {
        true
    }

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

/// Quieter than this (-90 dB), what rings out counts as silent.
const SILENT: f32 = 3e-5;
/// What rings longer than this is faded out, over the second time, or it might never end.
const LONGEST_TAIL: f32 = 20.0;
const LAST_FADE: f32 = 3.0;

/// An effect with a click-free on/off switch. It costs nothing while it is off and has rung out.
pub struct Slot<E: Effect> {
    pub effect: E,
    sample_rate: f32,
    fader: Fader,
    /// How much of the effect is heard. Follows `fader`, but stays up while the effect rings out.
    heard: Fader,
    /// What it was set to when it was last on, so other settings don't bend what rings out.
    last: Option<E::Settings>,
    /// How long it has been ringing out, and how much of that it was silent, in seconds.
    ringing: f32,
    silent: f32,
}

impl<E: Effect> Slot<E> {
    pub fn new(sample_rate: f32, effect: E) -> Self {
        Self {
            effect,
            sample_rate,
            fader: Fader::new(sample_rate),
            heard: Fader::new(sample_rate),
            last: None,
            ringing: 0.0,
            silent: 0.0,
        }
    }

    /// While it is `held` it is off for a moment, to move or to make room, and doesn't ring out.
    pub fn process(&mut self, on: bool, held: bool, settings: &E::Settings, frames: &mut [Frame]) {
        self.play(on, held, true, settings, frames);
    }

    fn play(
        &mut self,
        on: bool,
        held: bool,
        rings: bool,
        settings: &E::Settings,
        frames: &mut [Frame],
    ) {
        let was_off = self.is_off();
        let on = on && !held;
        self.fader.set(on);
        let mut settings = settings;
        let mut last = None;
        if let Some(gap) = E::RINGS_OUT {
            if on {
                self.last = (rings && E::dies_away(settings)).then(|| settings.clone());
                (self.ringing, self.silent) = (0.0, 0.0);
            } else {
                last = self.last.take().filter(|_| !held && self.silent <= gap);
            }
        }
        if let Some(last) = &last {
            settings = last;
        }
        self.heard.set(on || last.is_some());
        if self.is_off() {
            return;
        }
        if was_off {
            self.effect.reset();
        }
        let seconds = frames.len() as f32 / self.sample_rate;
        // What it was set to can't tell when a tail is too long, so in the end it is faded out.
        let fade = |ringing: f32| (1.0 - (ringing - LONGEST_TAIL) / LAST_FADE).clamp(0.0, 1.0);
        let (from, to) = (fade(self.ringing), fade(self.ringing + seconds));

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
        let mut loudest = 0.0f32;
        let count = frames.len() as f32;
        for (index, ((frame, wet), amount)) in frames.iter_mut().zip(wet).zip(amounts).enumerate() {
            let heard = self.heard.next() * lerp(from, to, index as f32 / count);
            for (dry, wet) in frame.iter_mut().zip(wet) {
                loudest = loudest.max((heard * *wet).abs());
                *dry = *dry * (1.0 - amount) + heard * *wet;
            }
        }
        if last.is_some() {
            self.ringing += seconds;
            // While it still fades, the sound at its end is in there too.
            let is_silent = loudest < SILENT && self.fader.is_off();
            self.silent = if is_silent { self.silent + seconds } else { 0.0 };
            self.last = last;
        }
    }

    /// Leaves the mixing to someone else.
    pub fn process_alone(
        &mut self,
        on: bool,
        held: bool,
        settings: &E::Settings,
        frames: &mut [Frame],
    ) {
        let mut settings = settings.clone();
        if let Some(mix) = E::mix(&mut settings) {
            *mix = 1.0;
        }
        self.play(on, held, false, &settings, frames);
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
        self.fader.is_off() && self.heard.is_off()
    }

    /// Stops at once. The next time it is on it fades in.
    fn switch_off(&mut self) {
        self.fader.switch_off();
        self.heard.switch_off();
        self.last = None;
    }

    fn reset(&mut self) {
        self.effect.reset();
        self.fader.reset();
        self.heard.reset();
        self.last = None;
    }
}
