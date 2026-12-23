use std::f32::consts::PI;

use super::delay_line::DelayLine;
use super::slot::Effect;
use super::smooth::Smooth;
use super::{Frame, mix_gains};

/// Longer grains sound smoother on held notes, shorter ones smear fast notes less.
const GRAIN_SECONDS: f32 = 0.03;
/// How far a new grain's start may move to line up with the sound playing, which covers one
/// period of notes down to 100 Hz.
const SEARCH_SECONDS: f32 = 0.01;
/// How much sound is compared to find that place.
const MATCH_SECONDS: f32 = 0.005;
/// The rate the search is designed for. Higher rates compare every few samples, which keeps the
/// cost of a search the same.
const SEARCH_RATE: f32 = 48_000.0;

pub struct PitchSettings {
    pub semitones: f32,
    pub mix: f32,
}

/// One of two overlapping readers that play the buffer back faster or slower.
#[derive(Clone, Copy, Default)]
struct Grain {
    delay: f32,
    /// From 0 to 1 over the grain's life. It fades in and out with it.
    age: f32,
}

impl Grain {
    fn fade(&self) -> f32 {
        (PI * self.age).sin().powi(2)
    }
}

/// Reads the sound back faster or slower through two grains, half a grain apart, whose fades add
/// up to 1. Each new grain starts where the sound best matches what the other grain is playing,
/// so the waveforms line up where they overlap. Splicing at fixed places instead would jump the
/// phase on every splice and put held notes out of tune. It needs no lookahead, so the plugin's
/// latency stays the same.
pub struct PitchShifter {
    /// In samples, as are the next three.
    grain: f32,
    search: usize,
    span: usize,
    longest: f32,
    /// Distance between compared samples, and between tried places.
    stride: usize,
    ratio: Smooth,
    mix: Smooth,
    lines: [DelayLine; 2],
    /// Both channels together, for matching, so both sides splice at the same place.
    mono: DelayLine,
    grains: [Grain; 2],
    primed: bool,
}

impl PitchShifter {
    pub fn new(sample_rate: f32) -> Self {
        let grain = GRAIN_SECONDS * sample_rate;
        let search = (SEARCH_SECONDS * sample_rate) as usize;
        // Starts sit around a grain back, a further half grain at most for the change of speed.
        let longest = 2.0 * grain + search as f32 + 4.0;
        Self {
            grain,
            search,
            span: (MATCH_SECONDS * sample_rate) as usize,
            longest,
            stride: ((sample_rate / SEARCH_RATE).round() as usize).max(1),
            ratio: Smooth::new(sample_rate, 20.0),
            mix: Smooth::new(sample_rate, 20.0),
            lines: std::array::from_fn(|_| DelayLine::new(longest as usize + 4)),
            mono: DelayLine::new(longest as usize + 4),
            grains: Default::default(),
            primed: false,
        }
    }

    /// The delay a grain starts at so that it ends up a grain back halfway through its life,
    /// whatever its speed.
    fn usual_start(&self, ratio: f32) -> f32 {
        self.grain + (ratio - 1.0) * self.grain / 2.0
    }

    /// The start near the usual one where the sound looks most like what `playing` reads now.
    fn matching_start(&self, ratio: f32, playing: f32) -> f32 {
        // The grain must neither run past the newest sample nor beyond the buffer.
        let travel = (ratio - 1.0) * self.grain;
        let earliest = (1.0 + travel.max(0.0)).max(self.span as f32);
        let latest = self.longest - 2.0 + travel.min(0.0);
        let usual = self.usual_start(ratio).clamp(earliest, latest);
        let low = (usual - self.search as f32).max(earliest) as usize;
        let high = (usual + self.search as f32).min(latest) as usize;
        let playing = (playing.round() as usize).max(self.span);

        let similarity = |start: usize| -> f32 {
            (0..self.span)
                .step_by(2 * self.stride)
                .map(|ahead| self.mono.read(playing - ahead) * self.mono.read(start - ahead))
                .sum()
        };
        let mut best = (usual as usize, f32::MIN);
        for start in (low..=high).step_by(self.stride) {
            let score = similarity(start);
            if score > best.1 {
                best = (start, score);
            }
        }
        best.0 as f32
    }
}

impl Effect for PitchShifter {
    type Settings = PitchSettings;
    const REPEATS: bool = true;

    fn process(&mut self, settings: &PitchSettings, frames: &mut [Frame]) {
        self.ratio.set((settings.semitones / 12.0).exp2());
        self.mix.set(settings.mix);

        for frame in frames {
            let ratio = self.ratio.next();
            if !self.primed {
                let start = self.usual_start(ratio);
                let halfway = start - (ratio - 1.0) * self.grain / 2.0;
                self.grains =
                    [Grain { delay: start, age: 0.0 }, Grain { delay: halfway, age: 0.5 }];
                self.primed = true;
            }
            for (line, sample) in self.lines.iter_mut().zip(*frame) {
                line.push(sample);
            }
            self.mono.push(0.5 * (frame[0] + frame[1]));

            // A shrinking delay reads faster than the sound is written, which raises the pitch.
            for index in 0..2 {
                let grain = &mut self.grains[index];
                grain.age += 1.0 / self.grain;
                grain.delay -= ratio - 1.0;
                if grain.age >= 1.0 {
                    let playing = self.grains[1 - index].delay;
                    let start = self.matching_start(ratio, playing);
                    self.grains[index] = Grain { delay: start, age: self.grains[index].age - 1.0 };
                }
            }

            let (dry, wet) = mix_gains(self.mix.next());
            for (sample, line) in frame.iter_mut().zip(&self.lines) {
                let shifted: f32 = self
                    .grains
                    .iter()
                    .map(|grain| {
                        grain.fade() * line.read_between(grain.delay.clamp(1.0, self.longest))
                    })
                    .sum();
                *sample = dry * *sample + wet * shifted;
            }
        }
    }

    fn reset(&mut self) {
        self.ratio.reset();
        self.mix.reset();
        for line in self.lines.iter_mut().chain([&mut self.mono]) {
            line.clear();
        }
        self.primed = false;
    }
}
