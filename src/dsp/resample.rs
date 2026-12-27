//! Changes the sample rate with a windowed sinc, of whole recordings and of sound as it plays.

use std::f64::consts::PI;

use super::Frame;

/// A sinc that fades out at its `reach`th zero crossing.
fn windowed_sinc(x: f64, reach: f64) -> f64 {
    if x.abs() >= reach {
        return 0.0;
    }
    let sinc = if x == 0.0 { 1.0 } else { (PI * x).sin() / (PI * x) };
    let turn = PI * x / reach;
    sinc * (0.42 + 0.5 * turn.cos() + 0.08 * (2.0 * turn).cos())
}

/// Works out a recorded response at another rate, which also takes out what the new rate has no
/// room for.
pub fn resample_response(frames: &[Frame], from: f64, to: f64) -> Vec<Frame> {
    const REACH: f64 = 24.0;
    let cutoff = (to / from).min(1.0);
    let reach = REACH / cutoff;
    let count = (frames.len() as f64 * to / from).ceil() as i32;
    let sample = |index: i32| {
        let centre = f64::from(index) * from / to;
        let first = (centre - reach).ceil().max(0.0) as usize;
        let last = ((centre + reach).max(0.0) as usize).min(frames.len() - 1);
        let mut sum = [0.0; 2];
        for (at, frame) in frames.iter().enumerate().take(last + 1).skip(first) {
            let weight = windowed_sinc((at as f64 - centre) * cutoff, REACH);
            for (sum, sample) in sum.iter_mut().zip(frame) {
                *sum += weight * f64::from(*sample);
            }
        }
        // The same sound spreads over more or fewer samples now.
        sum.map(|sum| (sum * cutoff * from / to) as f32)
    };
    let mut resampled: Vec<Frame> = (0..count).map(sample).collect();
    // A sudden start also rings before itself, which would have to be heard before the sound. The
    // first sample takes that over, or the lows would change.
    for early in (-((reach * to / from) as i32)..0).map(sample) {
        for (first, early) in resampled[0].iter_mut().zip(early) {
            *first += early;
        }
    }
    resampled
}

/// Zero crossings on each side for sound as it plays. More would keep more of the highest highs,
/// and add delay: between 44.1 and 48 kHz these reach to 18 kHz.
const REACH: usize = 16;
/// How finely the table splits the way from one sample to the next.
const PHASES: usize = 256;

/// Changes the rate of a stream: takes samples one at a time, and gives those that can be worked
/// out from them.
struct Stream {
    /// For each phase, what to multiply the samples around with, and one more phase to reach the
    /// last from.
    table: Vec<f32>,
    /// Samples on each side of a point that it is worked out from.
    reach: usize,
    /// The latest samples, twice over, so that any run of them lies in one piece.
    heard: Vec<f32>,
    newest: usize,
    /// How far the next point lies before the newest sample, in samples.
    late: f64,
    first_late: f64,
    /// From one point to the next, in samples.
    step: f64,
}

impl Stream {
    /// `late` is where the first point lies: that far before the first sample. `waiting` is how
    /// many samples can come in before any are taken out.
    fn new(from: f64, to: f64, late: f64, waiting: usize) -> Self {
        let cutoff = (to / from).min(1.0);
        let reach = (REACH as f64 / cutoff).ceil() as usize;
        let table = (0..=PHASES)
            .flat_map(|phase| {
                let part = phase as f64 / PHASES as f64;
                // From the sample furthest before the point to the one furthest behind it.
                (0..2 * reach).map(move |index| {
                    let distance = index as f64 - (reach - 1) as f64 - part;
                    (cutoff * windowed_sinc(distance * cutoff, REACH as f64)) as f32
                })
            })
            .collect();
        let length = late.max(0.0) as usize + 2 * reach + waiting + 2;
        // Before the first sample has come in, the point is one further from the newest.
        let late = late - 1.0;
        Self {
            table,
            reach,
            heard: vec![0.0; 2 * length],
            newest: 0,
            late,
            first_late: late,
            step: from / to,
        }
    }

    fn push(&mut self, sample: f32) {
        let length = self.heard.len() / 2;
        self.newest = (self.newest + 1) % length;
        self.heard[self.newest] = sample;
        self.heard[self.newest + length] = sample;
        self.late += 1.0;
    }

    /// The next point, once all the samples around it have come in.
    fn pull(&mut self) -> Option<f32> {
        if self.late < self.reach as f64 {
            return None;
        }
        // The point lies between the samples `whole + 1` and `whole` before the newest.
        let whole = self.late.ceil() as usize - 1;
        let phase = (whole as f64 + 1.0 - self.late) * PHASES as f64;
        let (index, part) = (phase as usize, phase.fract() as f32);
        let taps = 2 * self.reach;
        let end = self.newest + self.heard.len() / 2 + 1 - (whole + 1 - self.reach);
        let near = &self.heard[end - taps..end];
        let (low, high) = self.table[index * taps..][..2 * taps].split_at(taps);
        // Many short sums, which the processor can work on at once.
        let mut sums = [0.0; 8];
        let taps = near.chunks(8).zip(low.chunks(8).zip(high.chunks(8)));
        for (near, (low, high)) in taps {
            for (sum, (near, (low, high))) in
                sums.iter_mut().zip(near.iter().zip(low.iter().zip(high)))
            {
                *sum += near * (low + part * (high - low));
            }
        }
        self.late -= self.step;
        Some(sums.iter().sum())
    }

    fn reset(&mut self) {
        self.heard.fill(0.0);
        self.late = self.first_late;
    }
}

/// Changes the rate of a loop, whose end goes on with its start.
pub fn resample_loop(frames: &[Frame], from: f64, to: f64) -> Vec<Frame> {
    let count = (frames.len() as f64 * to / from).round() as usize;
    // Fits the new length exactly, or the seam would be off by a part of a sample.
    let fitted = count as f64 * from / frames.len().max(1) as f64;
    let side = |side: usize| {
        let mut stream = Stream::new(from, fitted, 0.0, 0);
        let around = stream.reach;
        stream.late = stream.first_late - around as f64;
        let start = frames.len() - around % frames.len();
        let samples = frames.iter().cycle().skip(start).map(move |frame| frame[side]);
        let mut resampled = Vec::with_capacity(count + 1);
        for sample in samples {
            stream.push(sample);
            while let Some(sample) = stream.pull() {
                resampled.push(sample);
            }
            if resampled.len() >= count {
                break;
            }
        }
        resampled
    };
    if count == 0 {
        return Vec::new();
    }
    side(0).into_iter().zip(side(1)).take(count).map(|(left, right)| [left, right]).collect()
}

/// Runs something at a rate of its own, in the middle of a stream at another.
pub struct Detour {
    there: Stream,
    back: Stream,
    /// The samples on the other side that wait for enough of them.
    sounds: Vec<f32>,
    together: usize,
    latency: usize,
}

impl Detour {
    /// For runs of up to `longest` samples, of which the other side gets multiples of `together`.
    pub fn new(outer: f64, inner: f64, longest: usize, together: usize) -> Self {
        let ratio = inner / outer;
        let latency = Self::latency(outer, inner, together);
        let most = (longest as f64 * ratio).ceil() as usize + 1 + together;
        Self {
            there: Stream::new(outer, inner, 0.0, 0),
            back: Stream::new(inner, outer, latency as f64 * ratio, most),
            sounds: Vec::with_capacity(most),
            together,
            latency,
        }
    }

    /// The delay between these rates, in samples of the outer.
    pub fn latency(outer: f64, inner: f64, together: usize) -> usize {
        // Either way the sinc is as wide as the slower rate needs, and up to one inner sample
        // is still to come, besides those that wait.
        let wide = (REACH as f64 * outer / outer.min(inner)).ceil();
        let back = (REACH as f64 * inner / outer.min(inner)).ceil();
        (wide + (back + together as f64) * outer / inner).ceil() as usize + 1
    }

    pub fn process(&mut self, samples: &mut [f32], inside: impl FnOnce(&mut [f32])) {
        for sample in &*samples {
            self.there.push(*sample);
            while self.sounds.len() < self.sounds.capacity()
                && let Some(sound) = self.there.pull()
            {
                self.sounds.push(sound);
            }
        }
        let ready = self.sounds.len() / self.together * self.together;
        if ready > 0 {
            inside(&mut self.sounds[..ready]);
            self.sounds.drain(..ready).for_each(|sound| self.back.push(sound));
        }
        for sample in samples {
            *sample = self.back.pull().unwrap_or_default();
        }
    }

    pub fn delay(&self) -> usize {
        self.latency
    }

    pub fn reset(&mut self) {
        self.sounds.clear();
        self.there.reset();
        self.back.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::BLOCK;

    /// A tone comes back as it was, exactly as late as promised, however it is cut up.
    #[test]
    fn a_detour_only_delays_the_sound() {
        for outer in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0f64] {
            for (inner, together) in [(44_100.0, 1), (48_000.0, 16), (96_000.0, 16), (48_000.0, 1)]
            {
                let mut detour = Detour::new(outer, inner, BLOCK, together);
                let late = detour.delay();
                let mut inside = 0;
                for hz in [100.0, 3_000.0, 15_000.0] {
                    detour.reset();
                    let tone = |i: f64| (i / outer * hz * 2.0 * PI).sin() as f32;
                    let input: Vec<f32> = (0..20_000).map(|i| tone(f64::from(i))).collect();
                    let mut output = input.clone();
                    let mut rest = &mut output[..];
                    for size in [32, 1, 17, 32, 5].into_iter().cycle() {
                        let (run, after) = rest.split_at_mut(size.min(rest.len()));
                        detour.process(run, |sounds| {
                            assert_eq!(sounds.len() % together, 0);
                            inside += sounds.len();
                        });
                        rest = after;
                        if rest.is_empty() {
                            break;
                        }
                    }
                    assert!(output[..late / 2].iter().all(|x| x.abs() < 1e-3));
                    for at in 2_000..input.len() {
                        let error = (output[at] - input[at - late]).abs();
                        assert!(error < 2e-3, "{hz} Hz from {outer} to {inner}: off by {error}");
                    }
                }
                let expected = 60_000.0 * inner / outer;
                assert!((inside as f64 - expected).abs() < 200.0, "{inside} for {expected}");
            }
        }
    }

    #[test]
    fn a_loop_at_another_rate_still_has_no_seam() {
        for (from, to) in [(44_100.0, 48_000.0), (48_000.0, 44_100.0), (96_000.0, 48_000.0)] {
            // Tones that fit half a second exactly.
            let tone =
                |i: usize, rate: f64, hz: f64| (i as f64 / rate * hz * 2.0 * PI).sin() as f32;
            let frame = |i: usize, rate: f64| [tone(i, rate, 442.0), tone(i, rate, 3_000.0)];
            let count = |rate: f64| (rate / 2.0) as usize;
            let there: Vec<Frame> = (0..count(from)).map(|i| frame(i, from)).collect();
            let changed = resample_loop(&there, from, to);
            assert_eq!(changed.len(), count(to));
            for (at, found) in changed.iter().enumerate() {
                for (found, wanted) in found.iter().zip(frame(at, to)) {
                    assert!((found - wanted).abs() < 2e-3, "{at} from {from} to {to}: {found}");
                }
            }
        }
    }

    /// What the slower rate has no room for must not come back as something else.
    #[test]
    fn a_detour_adds_no_other_tones() {
        let mut detour = Detour::new(96_000.0, 48_000.0, BLOCK, 16);
        let mut samples: Vec<f32> = (0..20_000)
            .map(|i| (f64::from(i) * 34_000.0 / 96_000.0 * 2.0 * PI).sin() as f32)
            .collect();
        samples.chunks_mut(BLOCK).for_each(|run| detour.process(run, |_| ()));
        assert!(samples[1_000..].iter().all(|x| x.abs() < 1e-3));
    }
}
