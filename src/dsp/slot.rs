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

    /// Whether two settings are the same. Only asked of what rings out.
    fn is_same(_one: &Self::Settings, _other: &Self::Settings) -> bool {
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
    /// A new sound is about to arrive. What rings out if switched off now does so if it is set
    /// differently, too, while the new one starts.
    fn change_sound(&mut self);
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

/// How long the settings of a new sound may take to arrive after it was announced, in seconds.
const ARRIVAL: f32 = 0.25;

/// An effect with a click-free on/off switch. It costs nothing while it is off and has rung out.
pub struct Slot<E: Effect> {
    voice: Voice<E>,
    /// What rings out of the sound before, for effects that do.
    old: Option<Box<Voice<E>>>,
    sample_rate: f32,
    /// How much longer other settings count as those of a new sound, in seconds.
    changing: f32,
}

struct Voice<E: Effect> {
    effect: E,
    fader: Fader,
    /// How much of the effect is heard. Follows `fader`, but stays up while the effect rings out.
    heard: Fader,
    /// What it was set to when it was last on, so other settings don't bend what fades or rings
    /// out. Files in there are never freed here, as the parameters hold them for longer.
    last: Option<E::Settings>,
    /// Whether it rings out once it is switched off.
    rings: bool,
    /// How long it has been ringing out, and how much of that it was silent, in seconds.
    ringing: f32,
    silent: f32,
}

/// What the voices of a slot play from and into.
struct Sound<'a> {
    seconds: f32,
    dry: &'a [Frame],
    /// How much of the dry sound is left beside them.
    rest: &'a mut [f32],
    mixed: &'a mut [Frame],
}

impl<E: Effect> Voice<E> {
    fn new(sample_rate: f32, effect: E) -> Self {
        Self {
            effect,
            fader: Fader::new(sample_rate),
            heard: Fader::new(sample_rate),
            last: None,
            rings: false,
            ringing: 0.0,
            silent: 0.0,
        }
    }

    fn is_off(&self) -> bool {
        self.fader.is_off() && self.heard.is_off()
    }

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

    fn play(
        &mut self,
        on: bool,
        held: bool,
        rings: bool,
        settings: &E::Settings,
        sound: &mut Sound,
    ) {
        let was_off = self.is_off();
        let on = on && !held;
        self.fader.set(on);
        let mut settings = settings;
        let mut last = None;
        if on {
            self.last = Some(settings.clone());
            self.rings = rings && E::RINGS_OUT.is_some() && E::dies_away(settings);
            (self.ringing, self.silent) = (0.0, 0.0);
        } else {
            last = self.last.take();
            self.rings &= !held && E::RINGS_OUT.is_some_and(|gap| self.silent <= gap);
        }
        if let Some(last) = &last {
            settings = last;
        }
        self.heard.set(on || self.rings);
        if self.is_off() {
            return;
        }
        if was_off {
            self.effect.reset();
        }
        let seconds = sound.seconds;
        // What it was set to can't tell when a tail is too long, so in the end it is faded out.
        let fade = |ringing: f32| (1.0 - (ringing - LONGEST_TAIL) / LAST_FADE).clamp(0.0, 1.0);
        let (from, to) = (fade(self.ringing), fade(self.ringing + seconds));

        let mut wet = [[0.0; 2]; BLOCK];
        let wet = &mut wet[..sound.dry.len()];
        wet.copy_from_slice(sound.dry);
        for (frame, rest) in wet.iter_mut().zip(&mut *sound.rest) {
            let amount = self.fader.next();
            *rest -= amount;
            if E::REPEATS {
                *frame = frame.map(|sample| sample * amount);
            }
        }
        self.effect.process(settings, wet);
        let mut loudest = 0.0f32;
        let count = wet.len() as f32;
        for (index, (mixed, wet)) in sound.mixed.iter_mut().zip(wet).enumerate() {
            let heard = self.heard.next() * lerp(from, to, index as f32 / count);
            for (mixed, wet) in mixed.iter_mut().zip(wet) {
                loudest = loudest.max((heard * *wet).abs());
                *mixed += heard * *wet;
            }
        }
        if !on {
            self.ringing += seconds;
            // While it still fades, the sound at its end is in there too.
            let is_silent = loudest < SILENT && self.fader.is_off();
            self.silent = if is_silent { self.silent + seconds } else { 0.0 };
            self.last = last;
        }
    }
}

impl<E: Effect> Slot<E> {
    pub fn new(sample_rate: f32, effect: E) -> Self {
        let voice = Voice::new(sample_rate, effect);
        Self { voice, old: None, sample_rate, changing: 0.0 }
    }

    /// Gives it a second of the same effect if it is one that rings out, so that it can do so
    /// while a new sound starts.
    pub fn with_spare(mut self, make: impl FnOnce() -> E) -> Self {
        let spare = E::RINGS_OUT.map(|_| Box::new(Voice::new(self.sample_rate, make())));
        self.old = spare;
        self
    }

    pub fn effect(&self) -> &E {
        &self.voice.effect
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
        let seconds = frames.len() as f32 / self.sample_rate;
        let mut waits = None;
        if self.changing > 0.0
            && let Some(old) = &mut self.old
        {
            let last =
                self.voice.last.as_ref().filter(|_| on && !held && rings && self.voice.rings);
            if last.is_none_or(|last| E::is_same(last, settings)) {
                self.changing -= seconds;
            } else if old.is_off() {
                std::mem::swap(&mut self.voice, old);
                self.voice.switch_off();
                self.changing = 0.0;
            } else {
                // The one before that fades out first, and until then nothing changes.
                waits = last.cloned();
            }
        }
        if self.is_off() && !on {
            // The first setting after a reset applies at once.
            self.voice.fader.set(false);
            self.voice.heard.set(false);
            self.voice.last = None;
            return;
        }

        let mut dry = [[0.0; 2]; BLOCK];
        let dry = &mut dry[..frames.len()];
        dry.copy_from_slice(frames);
        let mut rest = [1.0; BLOCK];
        let rest = &mut rest[..frames.len()];
        frames.fill([0.0; 2]);
        let mut sound = Sound { seconds, dry, rest, mixed: frames };
        if let Some(old) = self.old.as_mut().filter(|old| !old.is_off()) {
            old.play(false, held || waits.is_some(), true, settings, &mut sound);
        }
        self.voice.play(on, held, rings, waits.as_ref().unwrap_or(settings), &mut sound);
        for ((frame, dry), rest) in frames.iter_mut().zip(dry).zip(rest) {
            for (sample, dry) in frame.iter_mut().zip(dry) {
                *sample += *dry * *rest;
            }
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
        if on { self.voice.effect.latency(settings) } else { 0 }
    }
}

impl<E: Effect> AnySlot for Slot<E> {
    fn longest_latency(&self) -> usize {
        self.voice.effect.longest_latency()
    }

    fn listen(&mut self, heard: &Heard, late: usize, count: usize) {
        self.voice.effect.listen(heard, late, count);
    }

    fn align(&mut self, phase: f32) {
        self.voice.effect.align(phase);
    }

    fn is_off(&self) -> bool {
        self.voice.is_off() && self.old.as_ref().is_none_or(|old| old.is_off())
    }

    fn change_sound(&mut self) {
        self.changing = ARRIVAL;
    }

    /// Stops at once. The next time it is on it fades in.
    fn switch_off(&mut self) {
        self.voice.switch_off();
        if let Some(old) = &mut self.old {
            old.switch_off();
        }
        self.changing = 0.0;
    }

    fn reset(&mut self) {
        self.voice.reset();
        if let Some(old) = &mut self.old {
            old.switch_off();
        }
        self.changing = 0.0;
    }
}
