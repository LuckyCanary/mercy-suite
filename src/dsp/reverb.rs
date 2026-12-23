//! A feedback delay network behind a diffuser: the diffuser smears the input into thousands of
//! echoes, the network makes them decay at the requested rate.

use std::f32::consts::{PI, TAU};

use super::delay_line::{DelayLine, Tap};
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Svf};
use super::{BLOCK, Frame, flush, mix_gains};

const LINES: usize = 8;
const DIFFUSERS: usize = 4;
pub const MAX_PRE_DELAY_SECONDS: f32 = 0.2;
const LOW_CUT_HZ: f32 = 100.0;
/// Damping shortens the decay of everything above this.
const DAMPING_HZ: f32 = 3000.0;

/// Loop lengths in seconds at scale 1. Unrelated lengths keep echoes from lining up into a ring.
const LOOP_SECONDS: [f32; LINES] = [0.0317, 0.0373, 0.0431, 0.0489, 0.0563, 0.0631, 0.0719, 0.0797];
/// Slow drift of the loop lengths, too little to hear as pitch, that breaks up metallic ringing.
const DRIFT_HZ: [f32; LINES] = [0.13, 0.29, 0.19, 0.41, 0.23, 0.37, 0.17, 0.31];
const DRIFT_SECONDS: f32 = 0.00025;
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

const MIN_SCALE: f32 = 0.25;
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

#[derive(Clone)]
pub struct ReverbSettings {
    pub pre_delay_seconds: f32,
    pub size: f32,
    /// Time for the tail to fall by 60 dB.
    pub decay_seconds: f32,
    pub damping: f32,
    /// How much of the tail is fed back an octave up, from 0 to 1, so it rises as it fades.
    pub shimmer: f32,
    /// Holds the tail forever and lets no new sound in.
    pub freeze: bool,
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

/// A delay line whose length moves in a straight line across each run of frames.
struct MovingLine {
    line: DelayLine,
    delay: f32,
    target: f32,
    step: f32,
}

impl MovingLine {
    fn new(max_delay: f32) -> Self {
        Self { line: DelayLine::new(max_delay as usize + 1), delay: 0.0, target: 0.0, step: 0.0 }
    }

    fn aim(&mut self, delay: f32, frames: usize) {
        // Starting from the last target keeps rounding errors in the steps from adding up.
        self.delay = if self.target == 0.0 { delay } else { self.target };
        self.step = (delay - self.delay) / frames as f32;
        self.target = delay;
    }

    fn read(&mut self) -> f32 {
        self.delay += self.step;
        self.line.read_between(self.delay)
    }

    fn reset(&mut self) {
        self.line.clear();
        self.target = 0.0;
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

pub struct Reverb {
    sample_rate: f32,
    low_cut: Coefficients,
    low_cut_filters: [Svf; 2],
    pre_delay: [DelayLine; 2],
    pre_delay_tap: Tap,
    diffusers: [[MovingLine; LINES]; DIFFUSERS],
    loops: [MovingLine; LINES],
    dampers: [Damper; LINES],
    damper_follow: f32,
    phases: [f32; LINES],
    size: Smooth,
    /// In octaves of a second.
    decay: Smooth,
    damping: Smooth,
    mix: Smooth,
    level: Smooth,
    shimmer: Shimmer,
    shimmer_amount: Smooth,
    /// Falls to 0 while frozen.
    input_gain: Smooth,
}

impl Reverb {
    pub fn new(sample_rate: f32) -> Self {
        let longest = |seconds: f32| (seconds * MAX_SCALE + DRIFT_SECONDS) * sample_rate;
        Self {
            sample_rate,
            low_cut: Coefficients::high_pass(sample_rate, LOW_CUT_HZ, BUTTERWORTH_Q),
            low_cut_filters: Default::default(),
            pre_delay: std::array::from_fn(|_| {
                DelayLine::new((MAX_PRE_DELAY_SECONDS * sample_rate) as usize + 1)
            }),
            pre_delay_tap: Tap::new(sample_rate),
            diffusers: std::array::from_fn(|stage| {
                std::array::from_fn(|line| MovingLine::new(longest(diffuser_seconds(stage, line))))
            }),
            loops: LOOP_SECONDS.map(|seconds| MovingLine::new(longest(seconds))),
            dampers: Default::default(),
            damper_follow: 1.0 - (-TAU * DAMPING_HZ / sample_rate).exp(),
            phases: std::array::from_fn(|line| line as f32 / LINES as f32),
            size: Smooth::new(sample_rate, 150.0),
            decay: Smooth::new(sample_rate, 50.0),
            damping: Smooth::new(sample_rate, 50.0),
            mix: Smooth::new(sample_rate, 20.0),
            level: Smooth::new(sample_rate, 50.0),
            shimmer: Shimmer::new(sample_rate),
            shimmer_amount: Smooth::new(sample_rate, 50.0),
            input_gain: Smooth::new(sample_rate, 50.0),
        }
    }

    fn aim(&mut self, settings: &ReverbSettings, frames: usize) {
        self.size.set(settings.size);
        let (decay, damping) = if settings.freeze {
            (FROZEN_DECAY_SECONDS, 0.0)
        } else {
            (settings.decay_seconds, settings.damping)
        };
        self.decay.set(decay.log2());
        self.damping.set(damping);
        self.shimmer_amount.set(settings.shimmer);
        self.input_gain.set(if settings.freeze { 0.0 } else { 1.0 });
        self.mix.set(settings.mix);

        let scale = MIN_SCALE * (MAX_SCALE / MIN_SCALE).powf(self.size.advance(frames));
        let decay = self.decay.advance(frames).exp2();
        let treble_share = 1.0 - 0.9 * self.damping.advance(frames);

        for (stage, lines) in self.diffusers.iter_mut().enumerate() {
            for (index, line) in lines.iter_mut().enumerate() {
                let delay = diffuser_seconds(stage, index) * scale * self.sample_rate;
                // Whole samples need no interpolation, which would dull the sound a little.
                let delay = if self.size.is_settled() { delay.round() } else { delay };
                line.aim(delay.max(1.0), frames);
            }
        }

        let drift = DRIFT_SECONDS * self.sample_rate;
        for index in 0..LINES {
            let phase = &mut self.phases[index];
            *phase = (*phase + DRIFT_HZ[index] * frames as f32 / self.sample_rate).fract();
            let seconds = LOOP_SECONDS[index] * scale;
            let delay = seconds * self.sample_rate + drift * (*phase * TAU).sin();
            self.loops[index].aim(delay, frames);
            self.dampers[index].aim(seconds, decay, treble_share);
        }

        // Longer decays pile up more sound. Take back most of that, so Decay changes the length of
        // the tail and not mainly its loudness.
        let average_loop = LOOP_SECONDS.iter().sum::<f32>() / LINES as f32 * scale;
        let survives = 10f32.powf(-6.0 * average_loop / decay);
        // Frozen, the level stays where it was, or the endless decay would turn it down to nothing.
        if !settings.freeze {
            self.level.set((1.0 - survives).powf(0.4));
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

    fn process(&mut self, settings: &ReverbSettings, frames: &mut [Frame]) {
        debug_assert!(frames.len() <= BLOCK);
        self.aim(settings, frames.len());
        let pre_delay = (settings.pre_delay_seconds * self.sample_rate) as usize;

        for frame in frames {
            self.pre_delay_tap.advance(pre_delay);
            let mut input = [0.0; 2];
            let input_gain = self.input_gain.next();
            for channel in 0..2 {
                let line = &mut self.pre_delay[channel];
                line.push(self.low_cut_filters[channel].process(&self.low_cut, frame[channel]));
                input[channel] = input_gain * self.pre_delay_tap.read(line);
            }

            let mut spread: [f32; LINES] = std::array::from_fn(|line| input[line % 2]);
            for (stage, lines) in self.diffusers.iter_mut().enumerate() {
                let mut echoes = [0.0; LINES];
                for (index, line) in lines.iter_mut().enumerate() {
                    line.line.push(spread[index]);
                    echoes[DIFFUSER_ORDER[stage][index]] =
                        line.read() * DIFFUSER_SIGNS[stage][index];
                }
                spread = hadamard(echoes);
            }

            // Read before write, so the loops are one sample longer than their delay.
            let mut tails = [0.0; LINES];
            for ((tail, line), damper) in
                tails.iter_mut().zip(&mut self.loops).zip(&mut self.dampers)
            {
                *tail = damper.process(line.read(), self.damper_follow);
            }
            let shared = tails.iter().sum::<f32>() * 2.0 / LINES as f32;
            let share = SHIMMER_SHARE * self.shimmer_amount.next();
            let risen = if share > 0.0 {
                let mono = (tails[0] - tails[1] + tails[2] - tails[3]) * 0.5;
                share * self.shimmer.process(mono)
            } else {
                0.0
            };
            for (index, ((line, tail), fresh)) in
                self.loops.iter_mut().zip(&tails).zip(&spread).enumerate()
            {
                let sign = if index % 2 == 0 { 1.0 } else { -1.0 };
                let next = fresh + tail - shared + sign * risen;
                // Frozen, nothing takes the octaves away. Rounding off the loudest peaks then stops
                // them building up, without touching normal levels.
                line.line.push(if share > 0.0 { next / (1.0 + 0.1 * next.abs()) } else { next });
            }

            let level = 0.5 * self.level.next();
            let left = level * (tails[0] - tails[2] + tails[4] - tails[6]);
            let right = level * (tails[1] - tails[3] + tails[5] - tails[7]);
            let (dry, wet) = mix_gains(self.mix.next());
            *frame = [dry * frame[0] + wet * left, dry * frame[1] + wet * right];
        }
    }

    fn reset(&mut self) {
        self.low_cut_filters = Default::default();
        self.pre_delay_tap.reset();
        for line in &mut self.pre_delay {
            line.clear();
        }
        for line in self.diffusers.iter_mut().flatten().chain(&mut self.loops) {
            line.reset();
        }
        self.dampers = Default::default();
        self.shimmer.line.clear();
        self.shimmer.filter = Svf::default();
        for smooth in [
            &mut self.size,
            &mut self.decay,
            &mut self.damping,
            &mut self.mix,
            &mut self.level,
            &mut self.shimmer_amount,
            &mut self.input_gain,
        ] {
            smooth.reset();
        }
    }
}
