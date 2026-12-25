use std::f32::consts::PI;

use super::super::Frame;
use super::super::delay_line::DelayLine;
use super::tracker::{LOWEST_HZ, Tracker};
use super::{HIGHEST_RATIO, LATEST_SECONDS, VOICES};

/// Longer grains sound smoother on held notes, shorter ones smear fast notes less.
const GRAIN_SECONDS: f32 = 0.03;
/// Without a note to follow, how far a new grain's start may move to line up with the sound
/// playing.
const SEARCH_SECONDS: f32 = 0.01;
/// How much sound is compared to find that place.
const MATCH_SECONDS: f32 = 0.005;
/// The rate the search is designed for. Higher rates compare every few samples, which keeps the
/// cost of a search the same.
const SEARCH_RATE: f32 = 48_000.0;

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

/// A voice's two grains, half a grain apart, whose fades add up to 1.
#[derive(Clone, Copy, Default)]
struct Reader {
    grains: [Grain; 2],
    primed: bool,
}

/// Shifts single notes without delaying the plugin. Each voice reads the sound back faster or
/// slower through two grains. While a note plays, a new grain starts a whole number of periods
/// away from where the other grain reads, so both play the same point of the wave and the splice
/// can't be heard, however low the note. Without a note (chords, noise), it starts where the sound
/// best matches what the other grain plays.
pub struct Splicer {
    /// In samples, as are the next three.
    grain: f32,
    search: usize,
    span: usize,
    longest: f32,
    /// Distance between compared samples, and between tried places.
    stride: usize,
    lines: [DelayLine; 2],
    /// Both channels together, for matching and tracking, so both sides splice at the same place.
    mono: DelayLine,
    tracker: Tracker,
    readers: [Reader; VOICES],
}

impl Splicer {
    pub fn new(sample_rate: f32, tracker: Tracker) -> Self {
        let grain = GRAIN_SECONDS * sample_rate;
        let search = (SEARCH_SECONDS * sample_rate) as usize;
        let span = (MATCH_SECONDS * sample_rate) as usize;
        // The fastest voice travels furthest during a grain, a period or a search further out.
        let reach = (2.0 * SEARCH_SECONDS).max(1.0 / LOWEST_HZ) * sample_rate;
        let longest = span as f32 + (HIGHEST_RATIO - 1.0) * grain + reach + 8.0;
        Self {
            grain,
            search,
            span,
            longest,
            stride: ((sample_rate / SEARCH_RATE).round() as usize).max(1),
            lines: std::array::from_fn(|_| {
                DelayLine::new((longest + LATEST_SECONDS * sample_rate) as usize + 4)
            }),
            mono: DelayLine::new(longest as usize + 4),
            tracker,
            readers: Default::default(),
        }
    }

    /// Of the note playing, in samples, if there is a single one.
    pub fn period(&self) -> Option<f32> {
        self.tracker.period()
    }

    /// The shortest delay a grain may start at: it must neither run past the newest sample nor
    /// leave too little sound ahead to compare.
    fn earliest(&self, ratio: f32) -> f32 {
        1.0 + self.span as f32 + ((ratio - 1.0) * self.grain).max(0.0)
    }

    /// Where a new grain starts, as close to the newest sound as it may.
    fn start(&self, ratio: f32, playing: f32) -> f32 {
        let earliest = self.earliest(ratio);
        match self.tracker.period() {
            Some(period) => self.in_step(playing, earliest, period),
            None => self.best_match(playing, earliest as usize) as f32,
        }
    }

    /// A whole number of periods away from `playing`, which reads the same point of the wave.
    /// A slightly wrong period is wrong once per period skipped, so the place is corrected to
    /// where the coming wave differs least from what `playing` reads next. The difference is
    /// smallest exactly in step, however little of the wave is compared. Whole samples are too
    /// coarse: their errors would add up from splice to splice and drift the phase.
    fn in_step(&self, playing: f32, earliest: f32, period: f32) -> f32 {
        let aligned = playing + ((earliest - playing) / period).ceil() * period;
        let slack = (2.0 + 0.02 * (aligned - playing).abs()).min(0.25 * period) as isize;
        // Neither reads newer sound than the newest.
        let span = period.min(earliest.min(playing) - 1.0).max(0.0) as usize;
        let difference = |start: f32| -> f32 {
            (0..span)
                .step_by(2 * self.stride)
                .map(|ahead| {
                    let ahead = ahead as f32;
                    let ours = self.mono.read_between(start - ahead);
                    (ours - self.mono.read_between(playing - ahead)).powi(2)
                })
                .sum()
        };
        let latest = self.longest - 2.0;
        let fits = |offset: f32| (earliest..=latest).contains(&(aligned + offset));
        let mut best = (0.0, f32::MAX);
        for offset in (-slack..=slack).map(|offset| offset as f32).filter(|offset| fits(*offset)) {
            let score = difference(aligned + offset);
            if score < best.1 {
                best = (offset, score);
            }
        }
        // Between whole samples, at the bottom of the parabola through the best and its neighbours.
        let (before, after) = (best.0 - 1.0, best.0 + 1.0);
        let nudge = if fits(before) && fits(after) {
            let (before, after) = (difference(aligned + before), difference(aligned + after));
            let bend = before - 2.0 * best.1 + after;
            if bend > 0.0 { (0.5 * (before - after) / bend).clamp(-0.5, 0.5) } else { 0.0 }
        } else {
            0.0
        };
        aligned + best.0 + nudge
    }

    /// Without a note, the start where the coming sound looks most like what `playing` reads next.
    fn best_match(&self, playing: f32, low: usize) -> usize {
        let high = (low + 2 * self.search).min(self.longest as usize - 2);
        let playing = (playing.round() as usize).max(self.span);
        let similarity = |start: usize| -> f32 {
            (0..self.span)
                .step_by(2 * self.stride)
                .map(|ahead| self.mono.read(playing - ahead) * self.mono.read(start - ahead))
                .sum()
        };
        let mut best = (low, f32::MIN);
        for start in (low..=high).step_by(self.stride) {
            let score = similarity(start);
            if score > best.1 {
                best = (start, score);
            }
        }
        best.0
    }

    /// The voices together, each at its level on either side and that many samples late. A voice
    /// at level 0 on both is skipped.
    pub fn process(
        &mut self,
        ratios: [f32; VOICES],
        levels: [Frame; VOICES],
        late: [f32; VOICES],
        frame: Frame,
    ) -> Frame {
        for (line, sample) in self.lines.iter_mut().zip(frame) {
            line.push(sample);
        }
        let mono = 0.5 * (frame[0] + frame[1]);
        self.mono.push(mono);
        self.tracker.push(mono);

        let mut shifted = [0.0; 2];
        for voice in 0..VOICES {
            let (ratio, levels, late) = (ratios[voice], levels[voice], late[voice]);
            let mut reader = self.readers[voice];
            if levels == [0.0; 2] {
                self.readers[voice].primed = false;
                continue;
            }
            if !reader.primed {
                let start = self.earliest(ratio) + self.search as f32;
                let halfway = start - (ratio - 1.0) * self.grain / 2.0;
                reader.grains =
                    [Grain { delay: start, age: 0.0 }, Grain { delay: halfway, age: 0.5 }];
                reader.primed = true;
            }
            // A shrinking delay reads faster than the sound is written, which raises the pitch.
            for grain in &mut reader.grains {
                grain.age += 1.0 / self.grain;
                grain.delay -= ratio - 1.0;
            }
            for index in 0..2 {
                let age = reader.grains[index].age - 1.0;
                if age >= 0.0 {
                    let start = self.start(ratio, reader.grains[1 - index].delay);
                    reader.grains[index] = Grain { delay: start, age };
                }
            }
            for ((sample, line), level) in shifted.iter_mut().zip(&self.lines).zip(levels) {
                let voice: f32 = reader
                    .grains
                    .iter()
                    .map(|grain| {
                        grain.fade()
                            * line.read_between(grain.delay.clamp(1.0, self.longest) + late)
                    })
                    .sum();
                *sample += level * voice;
            }
            self.readers[voice] = reader;
        }
        shifted
    }

    pub fn reset(&mut self) {
        for line in self.lines.iter_mut().chain([&mut self.mono]) {
            line.clear();
        }
        self.tracker.reset();
        self.readers = Default::default();
    }
}
