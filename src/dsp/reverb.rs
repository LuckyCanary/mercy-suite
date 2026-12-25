//! Reverbs of several types. What they share is here: pre-delay, tone, ducking and mix around a
//! [`Network`] of delay lines, which only the type that plays uses. So the types take no more
//! memory or time than the largest of them.

mod hall;
mod natural;
mod plate;
mod spring;

use std::f32::consts::{PI, TAU};

use super::delay_line::{DelayLine, Tap};
use super::ducker::Ducker;
use super::slot::{Effect, Fader};
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::{BLOCK, Frame, flush, lerp, mix_gains};
use plate::Tank;
use spring::Springs;

const LINES: usize = 8;
const DIFFUSERS: usize = 4;
pub const MAX_PRE_DELAY_SECONDS: f32 = 0.2;
/// At this and above the high cut is off.
pub const HIGHEST_CUT_HZ: f32 = 20_000.0;
/// Damping shortens the decay of everything above this.
const DAMPING_HZ: f32 = 3000.0;

/// Loop lengths in seconds at scale 1. Unrelated lengths keep echoes from lining up into a ring.
const LOOP_SECONDS: [f32; LINES] = [0.0317, 0.0373, 0.0431, 0.0489, 0.0563, 0.0631, 0.0719, 0.0797];
/// Slow drift of the loop lengths that breaks up metallic ringing. It is too little to hear as
/// pitch until Modulation adds to it.
const DRIFT_HZ: [f32; LINES] = [0.13, 0.29, 0.19, 0.41, 0.23, 0.37, 0.17, 0.31];
const DRIFT_SECONDS: f32 = 0.00025;
const MODULATION_SECONDS: f32 = 0.00175;
/// The first diffuser spreads echoes over this time at scale 1, each further one over half.
const DIFFUSION_SECONDS: f32 = 0.040;
/// Where in its own eighth of that time each line's echo falls, and which line it moves to.
const DIFFUSER_PLACES: [[f32; LINES]; DIFFUSERS] = [
    [0.62, 0.17, 0.88, 0.41, 0.09, 0.73, 0.34, 0.55],
    [0.28, 0.79, 0.12, 0.66, 0.94, 0.37, 0.51, 0.06],
    [0.83, 0.45, 0.21, 0.97, 0.58, 0.14, 0.70, 0.32],
    [0.39, 0.92, 0.53, 0.08, 0.76, 0.25, 0.64, 0.47],
];
const DIFFUSER_ORDER: [[usize; LINES]; DIFFUSERS] = [
    [3, 6, 0, 5, 7, 1, 4, 2],
    [5, 2, 7, 0, 3, 6, 1, 4],
    [1, 4, 6, 3, 0, 7, 2, 5],
    [6, 1, 3, 4, 2, 5, 0, 7],
];
const DIFFUSER_SIGNS: [[f32; LINES]; DIFFUSERS] = [
    [1.0, -1.0, -1.0, 1.0, 1.0, 1.0, -1.0, -1.0],
    [-1.0, 1.0, 1.0, 1.0, -1.0, -1.0, 1.0, -1.0],
    [1.0, 1.0, -1.0, -1.0, -1.0, 1.0, 1.0, -1.0],
    [-1.0, -1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0],
];

/// The lines have room for the loops and diffusers this many times as long.
const MAX_SCALE: f32 = 2.0;
/// Frozen, the tail is held this long, which is forever to the ear.
const FROZEN_DECAY_SECONDS: f32 = 10_000.0;
/// The shimmer's pitch shifter crossfades between two reads of a line this long.
const SHIMMER_GRAIN_SECONDS: f32 = 0.06;
/// At full shimmer, how much of each pass comes back an octave up as well. Each octave climbs
/// further into the damping, which takes it away again.
const SHIMMER_SHARE: f32 = 0.4;
/// The shimmer is taken from above this. An octave up leaves the lowest sound where it is, so
/// it would only pile up there.
const SHIMMER_LOW_CUT_HZ: f32 = 200.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReverbKind {
    /// Neutral, from a small room to a hall.
    Natural,
    /// Bright, and dense from the first moment.
    Plate,
    /// Springs that chirp and splash.
    Spring,
    /// Large and slow to build up.
    Hall,
}

#[derive(Clone, PartialEq)]
pub struct ReverbSettings {
    pub kind: ReverbKind,
    pub pre_delay_seconds: f32,
    pub size: f32,
    /// Time for the tail to fall by 60 dB.
    pub decay_seconds: f32,
    pub damping: f32,
    pub low_cut_hz: f32,
    /// Off from [`HIGHEST_CUT_HZ`].
    pub high_cut_hz: f32,
    /// How far the delays sway, from hardly at all (0) to a chorus in the tail (1).
    pub modulation: f32,
    /// How much of the tail is fed back an octave up, from 0 to 1, so it rises as it fades.
    pub shimmer: f32,
    /// Holds the tail forever and lets no new sound in.
    pub freeze: bool,
    /// How far the reverb steps back while something is played, from 0 to 1.
    pub ducking: f32,
    pub mix: f32,
}

/// An octave up: two reads of a delay line sweep through it twice as fast as it fills, each
/// faded out where it jumps back while the other is loudest.
struct Shimmer {
    low_cut: Coefficients,
    filter: Svf,
    line: DelayLine,
    grain: f32,
    phase: f32,
}

impl Shimmer {
    fn new(sample_rate: f32) -> Self {
        let grain = SHIMMER_GRAIN_SECONDS * sample_rate;
        Self {
            low_cut: Coefficients::high_pass(sample_rate, SHIMMER_LOW_CUT_HZ, BUTTERWORTH_Q),
            filter: Svf::default(),
            line: DelayLine::new(grain as usize + 2),
            grain,
            phase: 0.0,
        }
    }

    fn process(&mut self, input: f32) -> f32 {
        self.line.push(self.filter.process(&self.low_cut, input));
        self.phase = (self.phase + 1.0 / self.grain).fract();
        let read = |phase: f32| {
            let weight = (PI * phase).sin();
            weight * weight * self.line.read_between(1.0 + (1.0 - phase) * self.grain)
        };
        read(self.phase) + read((self.phase + 0.5).fract())
    }
}

/// A value that moves in a straight line across each run of frames.
#[derive(Clone, Copy, Default)]
struct Ramp {
    now: f32,
    target: f32,
    step: f32,
}

impl Ramp {
    fn aim(&mut self, value: f32, frames: usize) {
        // Starting from the last target keeps rounding errors in the steps from adding up.
        self.now = if self.target == 0.0 { value } else { self.target };
        self.step = (value - self.now) / frames as f32;
        self.target = value;
    }

    fn next(&mut self) -> f32 {
        self.now += self.step;
        self.now
    }
}

/// A delay line whose length moves in a straight line across each run of frames.
struct MovingLine {
    line: DelayLine,
    delay: Ramp,
    max_delay: f32,
}

impl MovingLine {
    fn new(max_delay: f32) -> Self {
        let line = DelayLine::new(max_delay as usize + 1);
        Self { line, delay: Ramp::default(), max_delay }
    }

    fn aim(&mut self, delay: f32, frames: usize) {
        debug_assert!(delay <= self.max_delay + 1.0, "{delay} in a line for {}", self.max_delay);
        self.delay.aim(delay, frames);
    }

    fn read(&mut self) -> f32 {
        let delay = self.delay.next();
        self.line.read_between(delay)
    }

    /// Smears sound without changing how loud any frequency is.
    fn allpass(&mut self, input: f32, gain: f32) -> f32 {
        let delayed = self.read();
        let fed = flush(input - gain * delayed);
        self.line.push(fed);
        delayed + gain * fed
    }

    fn reset(&mut self) {
        self.line.clear();
        self.delay.target = 0.0;
    }
}

/// Loses more treble than bass on every pass, by the amounts that give each its own decay time.
#[derive(Clone, Copy, Default)]
struct Damper {
    bass: f32,
    treble: f32,
    state: f32,
}

impl Damper {
    fn aim(&mut self, loop_seconds: f32, decay_seconds: f32, treble_share: f32) {
        self.bass = 10f32.powf(-3.0 * loop_seconds / decay_seconds);
        self.treble = 10f32.powf(-3.0 * loop_seconds / (decay_seconds * treble_share));
    }

    fn process(&mut self, sample: f32, follow: f32) -> f32 {
        self.state = flush(self.state + follow * (sample - self.state));
        self.treble * sample + (self.bass - self.treble) * self.state
    }
}

/// What a network should do in the next run of frames.
struct Aim {
    size: f32,
    /// Whether the size has stopped moving.
    settled: bool,
    decay_seconds: f32,
    /// How long the treble decays, as a share of the rest.
    treble_share: f32,
    modulation: f32,
    frames: usize,
}

impl Aim {
    /// Whole samples need no interpolation, which would dull the sound a little.
    fn whole(&self, delay: f32) -> f32 {
        if self.settled { delay.round() } else { delay }
    }

    /// An allpass rings on by itself, for longer the more it feeds back. This keeps that well
    /// inside the tail, or it would outlast a short decay.
    fn allpass_gain(&self, most: f32, seconds: f32) -> f32 {
        most.min(10f32.powf(-3.0 * seconds / (0.4 * self.decay_seconds)))
    }

    /// Longer decays pile up more sound. This takes back most of that, so Decay changes the length
    /// of the tail and not mainly its loudness.
    fn level(&self, loop_seconds: f32) -> f32 {
        let survives = 10f32.powf(-6.0 * loop_seconds / self.decay_seconds);
        (1.0 - survives).powf(0.4)
    }
}

/// The delay lines all types share, each putting them to its own use, and what little else each
/// needs. Every type has a method that aims it and returns how loud it should be, and one that
/// turns the sound that goes in into the tail.
struct Network {
    sample_rate: f32,
    diffusers: [[MovingLine; LINES]; DIFFUSERS],
    loops: [MovingLine; LINES],
    dampers: [Damper; LINES],
    damper_follow: f32,
    phases: [f32; LINES],
    /// Of the allpasses inside the loops, for the types that have some.
    allpass_gains: [f32; LINES],
    shimmer: Shimmer,
    tank: Tank,
    springs: Springs,
}

impl Network {
    fn new(sample_rate: f32) -> Self {
        let longest =
            |seconds: f32| (seconds * MAX_SCALE + DRIFT_SECONDS + MODULATION_SECONDS) * sample_rate;
        Self {
            sample_rate,
            diffusers: std::array::from_fn(|stage| {
                std::array::from_fn(|line| MovingLine::new(longest(diffuser_seconds(stage, line))))
            }),
            loops: LOOP_SECONDS.map(|seconds| MovingLine::new(longest(seconds))),
            dampers: Default::default(),
            damper_follow: 1.0 - (-TAU * DAMPING_HZ / sample_rate).exp(),
            phases: std::array::from_fn(|line| line as f32 / LINES as f32),
            allpass_gains: [0.0; LINES],
            shimmer: Shimmer::new(sample_rate),
            tank: Tank::default(),
            springs: Springs::new(sample_rate),
        }
    }

    fn aim(&mut self, kind: ReverbKind, aim: &Aim) -> f32 {
        match kind {
            ReverbKind::Natural => self.aim_natural(aim),
            ReverbKind::Plate => self.aim_plate(aim),
            ReverbKind::Spring => self.aim_spring(aim),
            ReverbKind::Hall => self.aim_hall(aim),
        }
    }

    /// Replaces the sound with its tail. `shares` is how much of it to feed back an octave up.
    fn process(&mut self, kind: ReverbKind, sound: &mut [Frame], shares: &[f32; BLOCK]) {
        match kind {
            ReverbKind::Natural => self.play_natural(sound, shares),
            ReverbKind::Plate => self.play_plate(sound, shares),
            ReverbKind::Spring => self.play_spring(sound, shares),
            ReverbKind::Hall => self.play_hall(sound, shares),
        }
    }

    /// How far a line's drift has moved it, in samples, at the end of the run.
    fn drift(&mut self, index: usize, aim: &Aim) -> f32 {
        let depth = (DRIFT_SECONDS + aim.modulation * MODULATION_SECONDS) * self.sample_rate;
        let phase = &mut self.phases[index];
        *phase = (*phase + DRIFT_HZ[index] * aim.frames as f32 / self.sample_rate).fract();
        depth * (*phase * TAU).sin()
    }

    fn aim_diffusers(&mut self, first: usize, scale: f32, aim: &Aim) {
        for (stage, lines) in self.diffusers.iter_mut().enumerate().skip(first) {
            for (index, line) in lines.iter_mut().enumerate() {
                let delay = diffuser_seconds(stage, index) * scale * self.sample_rate;
                line.aim(aim.whole(delay).max(1.0), aim.frames);
            }
        }
    }

    /// Smears a sound into thousands of echoes, different ones in every line.
    fn diffuse(&mut self, first: usize, input: Frame) -> [f32; LINES] {
        let mut spread: [f32; LINES] = std::array::from_fn(|line| input[line % 2]);
        for (stage, lines) in self.diffusers.iter_mut().enumerate().skip(first) {
            let mut echoes = [0.0; LINES];
            for (index, line) in lines.iter_mut().enumerate() {
                line.line.push(spread[index]);
                echoes[DIFFUSER_ORDER[stage][index]] = line.read() * DIFFUSER_SIGNS[stage][index];
            }
            spread = hadamard(echoes);
        }
        spread
    }

    fn rise(&mut self, share: f32, sound: f32) -> f32 {
        if share > 0.0 { share * self.shimmer.process(sound) } else { 0.0 }
    }

    fn reset(&mut self) {
        for line in self.diffusers.iter_mut().flatten().chain(&mut self.loops) {
            line.reset();
        }
        self.dampers = Default::default();
        self.shimmer.line.clear();
        self.shimmer.filter = Svf::default();
        self.tank = Tank::default();
        self.springs.reset();
    }
}

/// Frozen, nothing takes the shimmer's octaves away. Rounding off the loudest peaks then stops
/// them building up, without touching normal levels.
fn contain(share: f32, sample: f32) -> f32 {
    if share > 0.0 { sample / (1.0 + 0.1 * sample.abs()) } else { sample }
}

pub struct Reverb {
    sample_rate: f32,
    low_cut: Smooth,
    low_cut_glide: Glide,
    low_cut_filters: [Svf; 2],
    pre_delay: [DelayLine; 2],
    pre_delay_tap: Tap,
    network: Network,
    /// The type now playing, which another one replaces once it has faded out.
    playing: Option<ReverbKind>,
    change: Fader,
    high_cut_on: Fader,
    /// In octaves.
    high_cut: Smooth,
    high_cut_glide: Glide,
    high_cut_filters: [Svf; 2],
    ducker: Ducker,
    size: Smooth,
    /// In octaves of a second.
    decay: Smooth,
    damping: Smooth,
    modulation: Smooth,
    mix: Smooth,
    level: Smooth,
    shimmer_amount: Smooth,
    /// Falls to 0 while frozen.
    input_gain: Smooth,
}

impl Reverb {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            low_cut: Smooth::new(sample_rate, 20.0),
            low_cut_glide: Glide::default(),
            low_cut_filters: Default::default(),
            pre_delay: std::array::from_fn(|_| {
                DelayLine::new((MAX_PRE_DELAY_SECONDS * sample_rate) as usize + 1)
            }),
            pre_delay_tap: Tap::new(sample_rate),
            network: Network::new(sample_rate),
            playing: None,
            change: Fader::new(sample_rate),
            high_cut_on: Fader::new(sample_rate),
            high_cut: Smooth::new(sample_rate, 20.0),
            high_cut_glide: Glide::default(),
            high_cut_filters: Default::default(),
            ducker: Ducker::new(sample_rate),
            size: Smooth::new(sample_rate, 150.0),
            decay: Smooth::new(sample_rate, 50.0),
            damping: Smooth::new(sample_rate, 50.0),
            modulation: Smooth::new(sample_rate, 50.0),
            mix: Smooth::new(sample_rate, 20.0),
            level: Smooth::new(sample_rate, 50.0),
            shimmer_amount: Smooth::new(sample_rate, 50.0),
            input_gain: Smooth::new(sample_rate, 50.0),
        }
    }

    /// Takes over the settings, and returns the type to play.
    fn aim(&mut self, settings: &ReverbSettings, frames: usize) -> ReverbKind {
        let mut kind = *self.playing.get_or_insert(settings.kind);
        self.change.set(kind == settings.kind);
        if self.change.is_off() {
            kind = settings.kind;
            self.playing = Some(kind);
            self.network.reset();
            self.change.set(true);
        }

        self.size.set(settings.size);
        let (decay, damping) = if settings.freeze {
            (FROZEN_DECAY_SECONDS, 0.0)
        } else {
            (settings.decay_seconds, settings.damping)
        };
        self.decay.set(decay.log2());
        self.damping.set(damping);
        self.modulation.set(settings.modulation);
        self.shimmer_amount.set(settings.shimmer);
        self.input_gain.set(if settings.freeze { 0.0 } else { 1.0 });
        self.mix.set(settings.mix);

        let size = self.size.advance(frames);
        let aim = Aim {
            size,
            settled: self.size.is_settled(),
            decay_seconds: self.decay.advance(frames).exp2(),
            treble_share: 1.0 - 0.9 * self.damping.advance(frames),
            modulation: self.modulation.advance(frames),
            frames,
        };
        let level = self.network.aim(kind, &aim);
        // Frozen, the level stays where it was, or the endless decay would turn it down to nothing.
        if !settings.freeze {
            self.level.set(level);
        }

        // Not in octaves: rounding there and back would miss the frequency by a hair.
        self.low_cut.set(settings.low_cut_hz);
        let low_cut = self.low_cut.advance(frames);
        let low_cut = Coefficients::high_pass(self.sample_rate, low_cut, BUTTERWORTH_Q);
        self.low_cut_glide.aim(low_cut, frames);
        kind
    }

    /// Off, it leaves the sound exactly as it is.
    fn cut_highs(&mut self, high_cut_hz: f32, wet: &mut [Frame]) {
        self.high_cut_on.set(high_cut_hz < HIGHEST_CUT_HZ);
        if self.high_cut_on.is_off() {
            self.high_cut.reset();
            self.high_cut_glide.reset();
            self.high_cut_filters = Default::default();
            return;
        }
        self.high_cut.set(high_cut_hz.log2());
        let high_cut = self.high_cut.advance(wet.len()).exp2();
        let high_cut = Coefficients::low_pass(self.sample_rate, high_cut, BUTTERWORTH_Q);
        self.high_cut_glide.aim(high_cut, wet.len());
        for frame in wet {
            let high_cut = self.high_cut_glide.next();
            let amount = self.high_cut_on.next();
            for (sample, filter) in frame.iter_mut().zip(&mut self.high_cut_filters) {
                *sample = lerp(*sample, filter.process(&high_cut, *sample), amount);
            }
        }
    }
}

fn diffuser_seconds(stage: usize, line: usize) -> f32 {
    let spread = DIFFUSION_SECONDS / (1 << stage) as f32;
    spread * (line as f32 + DIFFUSER_PLACES[stage][line]) / LINES as f32
}

/// Spreads every line evenly over all others without changing the total energy.
fn hadamard(mut lines: [f32; LINES]) -> [f32; LINES] {
    let mut half = LINES / 2;
    while half > 0 {
        for start in (0..LINES).step_by(2 * half) {
            for i in start..start + half {
                (lines[i], lines[i + half]) =
                    (lines[i] + lines[i + half], lines[i] - lines[i + half]);
            }
        }
        half /= 2;
    }
    lines.map(|line| line * (1.0 / (LINES as f32).sqrt()))
}

impl Effect for Reverb {
    type Settings = ReverbSettings;
    const REPEATS: bool = true;
    const EVEN_POWER: bool = true;
    const RINGS_OUT: Option<f32> = Some(1.0);

    fn is_same(one: &ReverbSettings, other: &ReverbSettings) -> bool {
        one == other
    }

    fn dies_away(settings: &ReverbSettings) -> bool {
        !settings.freeze
    }

    fn mix(settings: &mut ReverbSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &ReverbSettings, frames: &mut [Frame]) {
        debug_assert!(frames.len() <= BLOCK);
        let kind = self.aim(settings, frames.len());
        let pre_delay = (settings.pre_delay_seconds * self.sample_rate) as usize;

        let (mut wet, mut changes, mut shares) = ([[0.0; 2]; BLOCK], [0.0; BLOCK], [0.0; BLOCK]);
        let wet = &mut wet[..frames.len()];
        for (((wet, frame), change), share) in
            wet.iter_mut().zip(&*frames).zip(&mut changes).zip(&mut shares)
        {
            self.pre_delay_tap.advance(pre_delay);
            let low_cut = self.low_cut_glide.next();
            *change = self.change.next();
            *share = SHIMMER_SHARE * self.shimmer_amount.next();
            // A new type starts with a fade, or its first echoes would click.
            let input_gain = self.input_gain.next() * *change;
            for channel in 0..2 {
                let line = &mut self.pre_delay[channel];
                line.push(self.low_cut_filters[channel].process(&low_cut, frame[channel]));
                wet[channel] = input_gain * self.pre_delay_tap.read(line);
            }
        }

        self.network.process(kind, wet, &shares);
        for (wet, change) in wet.iter_mut().zip(changes) {
            let level = 0.5 * self.level.next();
            *wet = wet.map(|sample| level * sample * change);
        }
        self.cut_highs(settings.high_cut_hz, wet);
        self.ducker.process(settings.ducking, frames, wet);

        for (frame, [left, right]) in frames.iter_mut().zip(wet) {
            let (dry, wet) = mix_gains(self.mix.next());
            *frame = [dry * frame[0] + wet * *left, dry * frame[1] + wet * *right];
        }
    }

    fn reset(&mut self) {
        self.low_cut_glide.reset();
        self.low_cut_filters = Default::default();
        self.pre_delay_tap.reset();
        for line in &mut self.pre_delay {
            line.clear();
        }
        self.network.reset();
        self.playing = None;
        self.change.reset();
        self.high_cut_on.reset();
        self.high_cut_glide.reset();
        self.high_cut_filters = Default::default();
        self.ducker.reset();
        for smooth in [
            &mut self.low_cut,
            &mut self.high_cut,
            &mut self.size,
            &mut self.decay,
            &mut self.damping,
            &mut self.modulation,
            &mut self.mix,
            &mut self.level,
            &mut self.shimmer_amount,
            &mut self.input_gain,
        ] {
            smooth.reset();
        }
    }
}
