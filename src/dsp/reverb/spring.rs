//! Springs side by side, two for each side of the sound, after "Parametric Spring Reverberation Effect" by Välimäki, Parker
//! and Abel (2010). In a spring high notes travel slower than low ones, so each echo arrives as a
//! chirp, and more drawn out every time. A long row of stretched allpasses does that here.

use super::{Aim, BLOCK, BUTTERWORTH_Q, Coefficients, Frame, Network, Svf, contain, flush};

const SPRINGS: usize = 4;
/// There and back once at scale 1, in seconds, by the loop line each spring borrows.
const LENGTHS: [(usize, f32); SPRINGS] = [(2, 0.0411), (3, 0.0477), (4, 0.0563), (5, 0.0601)];
const MIN_SCALE: f32 = 0.6;
const MAX_SCALE: f32 = 1.5;
const SECTIONS: usize = 80;
const STRETCH_GAIN: f32 = 0.62;
/// Springs carry little above this. The chirp rises up to it.
const TOP_HZ: f32 = 4_300.0;
/// The decay time holds here. Higher notes take longer per round, and fade as much in each.
const MIDDLE_HZ: f32 = 1_000.0;
/// Springs lose their highs sooner even without Damping. It also evens out the time per round.
const TREBLE_SHARE: f32 = 0.7;
/// Makes it as loud as the natural reverb.
const LEVEL: f32 = 1.6;

/// One sample of each spring. Going through the allpasses together takes hardly longer than one.
type Sample = [f32; SPRINGS];

/// Holds back high notes more than low ones, without changing how loud they are.
struct Row {
    /// Each allpass works on every so many samples, which brings its top down to [`TOP_HZ`].
    stretch: usize,
    /// The last `stretch` samples that went into each allpass, and that came out of the last.
    history: Vec<Sample>,
}

impl Row {
    fn process(&mut self, sound: &mut [Sample]) {
        let mut histories = self.history.chunks_exact_mut(self.stretch);
        let Some(input) = histories.next() else { return };
        // What went into an allpass `stretch` samples ago, for the whole run, and what came out.
        let mut before = [[0.0; SPRINGS]; BLOCK];
        for (index, before) in before[..sound.len()].iter_mut().enumerate() {
            *before = delayed(input, sound, index);
        }
        remember(input, sound);
        for output in histories {
            for index in 0..sound.len() {
                let fed_back = delayed(output, sound, index);
                for spring in 0..SPRINGS {
                    let difference = sound[index][spring] - fed_back[spring];
                    sound[index][spring] = STRETCH_GAIN * difference + before[index][spring];
                }
                before[index] = fed_back;
            }
            remember(output, sound);
        }
    }
}

/// The sample as long before the one at `index` as `history` is, which goes before `sound`.
fn delayed(history: &[Sample], sound: &[Sample], index: usize) -> Sample {
    match index.checked_sub(history.len()) {
        Some(index) => sound[index],
        None => history[index],
    }
}

/// Keeps the last samples in `history`.
fn remember(history: &mut [Sample], sound: &[Sample]) {
    let fresh = history.len().min(sound.len());
    history.rotate_left(fresh);
    let kept = history.len() - fresh;
    for (old, new) in history[kept..].iter_mut().zip(&sound[sound.len() - fresh..]) {
        *old = new.map(flush);
    }
}

pub struct Springs {
    row: Row,
    /// How long the row holds back [`MIDDLE_HZ`].
    row_seconds: f32,
    top: Coefficients,
    filters: [[Svf; 2]; 2],
}

impl Springs {
    pub fn new(sample_rate: f32) -> Self {
        let stretch = (0.5 * sample_rate / TOP_HZ).round().max(1.0);
        let row = Row {
            stretch: stretch as usize,
            history: vec![[0.0; SPRINGS]; (SECTIONS + 1) * stretch as usize],
        };
        let turn = std::f32::consts::TAU * MIDDLE_HZ / sample_rate * stretch;
        let squared = STRETCH_GAIN * STRETCH_GAIN;
        let held_back = (1.0 - squared) / (1.0 + 2.0 * STRETCH_GAIN * turn.cos() + squared);
        Self {
            row,
            row_seconds: SECTIONS as f32 * stretch * held_back / sample_rate,
            top: Coefficients::low_pass(sample_rate, TOP_HZ, BUTTERWORTH_Q),
            filters: Default::default(),
        }
    }

    pub fn reset(&mut self) {
        self.row.history.fill([0.0; SPRINGS]);
        self.filters = Default::default();
    }
}

impl Network {
    pub(super) fn aim_spring(&mut self, aim: &Aim) -> f32 {
        let scale = MIN_SCALE * (MAX_SCALE / MIN_SCALE).powf(aim.size);
        let mut total = 0.0;
        for (spring, (line, length)) in LENGTHS.into_iter().enumerate() {
            let seconds = length * scale;
            let delay = seconds * self.sample_rate + self.drift(line, aim);
            self.loops[line].aim(delay, aim.frames);
            let round = seconds + self.springs.row_seconds;
            let treble_share = TREBLE_SHARE * aim.treble_share;
            self.dampers[spring].aim(round, aim.decay_seconds, treble_share);
            total += round;
        }
        LEVEL * aim.level(total / SPRINGS as f32)
    }

    /// A spring is far longer than a run of frames, so the whole run can be read before any of it
    /// is written, and goes through the allpasses in one go.
    pub(super) fn play_spring(&mut self, sound: &mut [Frame], shares: &[f32; BLOCK]) {
        let mut picked = [[0.0; SPRINGS]; BLOCK];
        let mut tails = [[0.0; SPRINGS]; BLOCK];
        for (spring, (line, _)) in LENGTHS.into_iter().enumerate() {
            let line = &mut self.loops[line];
            for index in 0..sound.len() {
                let delay = line.delay.next();
                // Heard at the far end, half a round away.
                picked[index][spring] = line.line.read_between(0.5 * delay - index as f32);
                let passed = line.line.read_between(delay - index as f32);
                tails[index][spring] = self.dampers[spring].process(passed, self.damper_follow);
            }
        }
        let entering = &mut tails[..sound.len()];
        for ((sample, frame), share) in entering.iter_mut().zip(&*sound).zip(shares) {
            // The springs hang from the same plate, which passes some of each on to the others.
            let shared = 2.0 / SPRINGS as f32 * sample.iter().sum::<f32>();
            let risen = self.rise(*share, sample[0] - sample[1]);
            for (spring, sample) in sample.iter_mut().enumerate() {
                let sign = if spring % 2 == 0 { 1.0 } else { -1.0 };
                let next = frame[spring % 2] + *sample - shared + sign * risen;
                *sample = contain(*share, next);
            }
        }
        self.springs.row.process(entering);
        for (spring, (line, _)) in LENGTHS.into_iter().enumerate() {
            for sample in entering.iter() {
                self.loops[line].line.push(sample[spring]);
            }
        }
        let top = self.springs.top;
        for (frame, picked) in sound.iter_mut().zip(&picked) {
            for (side, sample) in frame.iter_mut().enumerate() {
                let both = picked[side] - picked[side + 2];
                *sample = self.springs.filters[side]
                    .iter_mut()
                    .fold(both, |sample, filter| filter.process(&top, sample));
            }
        }
    }
}
