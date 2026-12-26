//! Hears the notes of a guitar, more exactly than [`super::ear`] and at far more cost. This is the
//! network of Kong et al., "High-resolution piano transcription with pedals" (2021), as trained on
//! guitars by Riley et al. (2024). Its weights are a file of their own, see [`Network::from_bytes`].

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::ear::{Heard, KEYS, LOWEST_KEY};
use super::matrix::{Matrix, is_fast, mix};
use super::tab::LATE;
use super::{Note, STEP};
use crate::dsp::fft::{Complex, Fft};
use crate::dsp::resample::resample_loop;

/// The rate it was trained at, and how far apart its frames are.
const RATE: f32 = 16_000.0;
const HOP: usize = 160;
const FRAMES_PER_SECOND: f32 = RATE / HOP as f32;
const SPECTRUM: usize = 2048;
const BINS: usize = SPECTRUM / 2 + 1;
/// Bands of the spectrum, evenly spaced to the ear.
const BANDS: usize = 229;
/// What the convolutions find at each pitch, two of them for each of these.
const CHANNELS: [usize; 4] = [48, 64, 96, 128];
/// How many pitches are left after them, as each pair halves the pitches.
const PITCHES: usize = BANDS >> CHANNELS.len();
/// The frames before and after that all convolutions together see.
const AROUND: usize = 2 * CHANNELS.len();
const FEATURES: usize = 768;
/// What the recurrent layers remember, each way.
const MEMORY: usize = 256;
/// The recurrent layers hear ten seconds at a time, as in training. The first and last frames of a
/// window that lack what comes before or after are left to its neighbours.
const WINDOW: usize = 1001;
const MARGIN: usize = 100;
/// Silence after the end, so that the last notes are heard to end.
const TAIL: usize = 100;
/// How many windows are worked on at a time, which is all that a long recording has in memory.
const PART: usize = 12;
/// How many frames of the convolutions are one piece of work.
const PIECE: usize = 250;

const TAG: &[u8] = b"GTR1";

/// Reads 16-bit floats.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn numbers(&mut self, count: usize) -> Result<Vec<f32>, String> {
        let (numbers, rest) =
            self.0.split_at_checked(2 * count).ok_or("The weights are cut off")?;
        self.0 = rest;
        Ok(numbers.as_chunks::<2>().0.iter().map(|x| half(u16::from_le_bytes(*x))).collect())
    }

    fn matrix(&mut self, inputs: usize, outputs: usize) -> Result<Matrix, String> {
        Ok(Matrix::new(inputs, outputs, &self.numbers(inputs * outputs)?))
    }
}

/// A 16-bit float, other than infinity.
fn half(bits: u16) -> f32 {
    let size = f32::from_bits(u32::from(bits & 0x7fff) << 13) * 112.0f32.exp2();
    if bits >> 15 == 1 { -size } else { size }
}

/// Weights and what is added to their sums.
struct Linear {
    matrix: Matrix,
    bias: Vec<f32>,
}

impl Linear {
    fn read(reader: &mut Reader, inputs: usize, outputs: usize) -> Result<Self, String> {
        let matrix = reader.matrix(inputs, outputs)?;
        let mut bias = reader.numbers(outputs)?;
        bias.resize(matrix.width, 0.0);
        Ok(Self { matrix, bias })
    }

    /// Fills rows of `out` with what comes out for the rows of `input`.
    fn run(&self, input: &[f32], step: usize, out: &mut [f32]) {
        out.chunks_exact_mut(self.bias.len()).for_each(|out| out.copy_from_slice(&self.bias));
        self.matrix.add(input, step, out);
    }

    /// The chance of each key, for rows of `input`.
    fn chances(&self, input: &[f32]) -> Vec<f32> {
        let step = 2 * MEMORY;
        let mut out = vec![0.0; input.len() / step * self.matrix.width];
        self.run(input, step, &mut out);
        out.chunks_exact(self.matrix.width)
            .flat_map(|row| &row[..KEYS])
            .map(|x| sigmoid(*x))
            .collect()
    }
}

/// Works out four pitches at a time from six, by Winograd's way to convolve, which takes half the
/// multiplications: the six are mixed into six others, which [`Convolution`] weighs one by one, and
/// what comes out is mixed into the four.
const STRIDE: usize = 4;
const POINTS: usize = 6;
const SPREAD: [[f32; POINTS]; POINTS] = [
    [4.0, 0.0, -5.0, 0.0, 1.0, 0.0],
    [0.0, -4.0, -4.0, 1.0, 1.0, 0.0],
    [0.0, 4.0, -4.0, -1.0, 1.0, 0.0],
    [0.0, -2.0, -1.0, 2.0, 1.0, 0.0],
    [0.0, 2.0, -1.0, -2.0, 1.0, 0.0],
    [0.0, 4.0, 0.0, -5.0, 0.0, 1.0],
];
const WEIGH: [[f32; 3]; POINTS] = [
    [1.0 / 4.0, 0.0, 0.0],
    [-1.0 / 6.0, -1.0 / 6.0, -1.0 / 6.0],
    [-1.0 / 6.0, 1.0 / 6.0, -1.0 / 6.0],
    [1.0 / 24.0, 1.0 / 12.0, 1.0 / 6.0],
    [1.0 / 24.0, -1.0 / 12.0, 1.0 / 6.0],
    [0.0, 0.0, 1.0],
];
const GATHER: [[f32; POINTS]; STRIDE] = [
    [1.0, 1.0, 1.0, 1.0, 1.0, 0.0],
    [0.0, 1.0, -1.0, 2.0, -2.0, 0.0],
    [0.0, 1.0, 1.0, 4.0, 4.0, 0.0],
    [0.0, 1.0, -1.0, 8.0, -8.0, 1.0],
];

/// Sees three pitches of three frames at a time.
struct Convolution {
    inputs: usize,
    /// For the frame before, this one and the next, and each of the [`POINTS`].
    frames: [Vec<Matrix>; 3],
    bias: Vec<f32>,
}

impl Convolution {
    fn read(reader: &mut Reader, inputs: usize, outputs: usize) -> Result<Self, String> {
        let mut frame = || {
            let weights = reader.numbers(3 * inputs * outputs)?;
            let point = |factors: &[f32; 3]| {
                let mixed = weights.chunks_exact(3 * inputs).flat_map(|pitches| {
                    (0..inputs).map(|input| {
                        (0..3).map(|pitch| factors[pitch] * pitches[pitch * inputs + input]).sum()
                    })
                });
                Matrix::new(inputs, outputs, &mixed.collect::<Vec<f32>>())
            };
            Ok::<_, String>(WEIGH.iter().map(point).collect())
        };
        Ok(Self { inputs, frames: [frame()?, frame()?, frame()?], bias: reader.numbers(outputs)? })
    }
}

/// How many frames go through a convolution at once. Its weights and what they weigh then stay in
/// the processor's cache, which matters more than anything else here.
const BLOCK: usize = 8;

/// A convolution as it goes from block to block.
struct Passing<'a> {
    layer: &'a Convolution,
    pitches: usize,
    /// How many times [`STRIDE`] pitches there are.
    groups: usize,
    /// A frame, with silence below the lowest and above the highest pitch.
    frame: Vec<f32>,
    /// The block after the two frames before it, mixed: all of the first point come first.
    seen: Vec<f32>,
    /// How many frames of it are left from before.
    before: usize,
    weighed: Vec<f32>,
    out: Vec<f32>,
    /// Joins every two pitches.
    is_halving: bool,
}

impl<'a> Passing<'a> {
    fn new(layer: &'a Convolution, pitches: usize, is_halving: bool) -> Self {
        let groups = pitches.div_ceil(STRIDE);
        let outputs = layer.bias.len();
        Self {
            layer,
            pitches,
            groups,
            frame: vec![0.0; (groups * STRIDE + 2) * layer.inputs],
            seen: vec![0.0; POINTS * (BLOCK + 2) * groups * layer.inputs],
            // Silence.
            before: 1,
            weighed: vec![0.0; POINTS * BLOCK * groups * outputs],
            out: vec![0.0; BLOCK * pitches * outputs],
            is_halving,
        }
    }

    /// Takes up to a block of frames, and gives what comes out up to the last but one.
    fn push(&mut self, frames: &[f32]) -> &[f32] {
        let (inputs, outputs) = (self.layer.inputs, self.layer.bias.len());
        let (from, to) = (self.groups * inputs, self.groups * outputs);
        let mut count = self.before;
        for frame in frames.chunks_exact(self.pitches * inputs) {
            self.frame[inputs..][..frame.len()].copy_from_slice(frame);
            for (seen, factors) in self.seen.chunks_exact_mut((BLOCK + 2) * from).zip(&SPREAD) {
                let mixed = seen[count * from..][..from].chunks_exact_mut(inputs);
                for (group, mixed) in mixed.enumerate() {
                    mix(mixed, &self.frame[group * STRIDE * inputs..], inputs, factors);
                }
            }
            count += 1;
        }
        let ready = count.saturating_sub(2);
        let points = self.seen.chunks_exact_mut((BLOCK + 2) * from);
        for (point, (seen, weighed)) in
            points.zip(self.weighed.chunks_exact_mut(BLOCK * to)).enumerate()
        {
            let weighed = &mut weighed[..ready * to];
            weighed.fill(0.0);
            for (frame, matrices) in self.layer.frames.iter().enumerate() {
                matrices[point].add(&seen[frame * from..], inputs, weighed);
            }
            seen.copy_within(ready * from..count * from, 0);
        }
        self.before = count - ready;
        for (pitch, out) in
            self.out[..ready * self.pitches * outputs].chunks_exact_mut(outputs).enumerate()
        {
            let (frame, pitch) = (pitch / self.pitches, pitch % self.pitches);
            let at = frame * to + pitch / STRIDE * outputs;
            mix(out, &self.weighed[at..], BLOCK * to, &GATHER[pitch % STRIDE]);
            out.iter_mut().zip(&self.layer.bias).for_each(|(x, bias)| *x = (*x + bias).max(0.0));
        }
        if !self.is_halving {
            return &self.out[..ready * self.pitches * outputs];
        }
        let halves = self.pitches / 2;
        for frame in 0..ready {
            for pitch in 0..halves {
                let from = (frame * self.pitches + 2 * pitch) * outputs;
                let into = (frame * halves + pitch) * outputs;
                for i in 0..outputs {
                    self.out[into + i] = 0.5 * (self.out[from + i] + self.out[from + outputs + i]);
                }
            }
        }
        &self.out[..ready * halves * outputs]
    }
}

/// Pushes a block of frames through layers, as far as they come.
fn push_through(layers: &mut [Passing], frames: &[f32], out: &mut Vec<f32>) {
    let Some((first, rest)) = layers.split_first_mut() else {
        out.extend_from_slice(frames);
        return;
    };
    push_through(rest, first.push(frames), out);
}

/// A layer that remembers, a "gated recurrent unit". Goes through the frames one way.
struct Recurrent {
    /// Three parts each: how much to forget, how much to keep, and what is new.
    heard: Linear,
    remembered: Linear,
}

/// Several windows go through at once, as many as the multiplication likes.
const ABREAST: usize = 6;

impl Recurrent {
    fn read(reader: &mut Reader, inputs: usize) -> Result<Self, String> {
        let heard = reader.matrix(inputs, 3 * MEMORY)?;
        let remembered = reader.matrix(MEMORY, 3 * MEMORY)?;
        Ok(Self {
            heard: Linear { matrix: heard, bias: reader.numbers(3 * MEMORY)? },
            remembered: Linear { matrix: remembered, bias: reader.numbers(3 * MEMORY)? },
        })
    }

    /// What it remembers at each frame of some windows of the same length, one after the other.
    fn run(&self, windows: &[&[f32]], is_backward: bool) -> Vec<Vec<f32>> {
        const STRETCH: usize = 32;
        const PARTS: usize = 3 * MEMORY;
        let inputs = self.heard.matrix.inputs;
        let frames = windows[0].len() / inputs;
        let mut memory = vec![0.0; windows.len() * MEMORY];
        let mut remembered = vec![0.0; windows.len() * PARTS];
        let mut heard = vec![0.0; windows.len() * STRETCH * PARTS];
        let mut all = vec![vec![0.0; frames * MEMORY]; windows.len()];
        let blocks = frames.div_ceil(STRETCH);
        for block in 0..blocks {
            let block = if is_backward { blocks - 1 - block } else { block };
            let start = block * STRETCH;
            let count = STRETCH.min(frames - start);
            for (window, heard) in
                windows.iter().zip(heard.as_chunks_mut::<{ STRETCH * PARTS }>().0)
            {
                self.heard.run(&window[start * inputs..], inputs, &mut heard[..count * PARTS]);
            }
            for at in 0..count {
                let at = if is_backward { count - 1 - at } else { at };
                self.remembered.run(&memory, MEMORY, &mut remembered);
                for (window, memory) in memory.as_chunks_mut::<MEMORY>().0.iter_mut().enumerate() {
                    let heard = &heard[(window * STRETCH + at) * PARTS..];
                    remember(memory, heard, &remembered[window * PARTS..]);
                    all[window][(start + at) * MEMORY..][..MEMORY].copy_from_slice(memory);
                }
            }
        }
        all
    }
}

/// Moves the memory on by a frame.
fn remember(memory: &mut [f32; MEMORY], heard: &[f32], remembered: &[f32]) {
    #[cfg(target_arch = "x86_64")]
    if is_fast() {
        #[target_feature(enable = "avx2,fma")]
        fn fast(memory: &mut [f32; MEMORY], heard: &[f32], remembered: &[f32]) {
            remember_plain(memory, heard, remembered);
        }
        // SAFETY: the processor has these, as just checked.
        return unsafe { fast(memory, heard, remembered) };
    }
    remember_plain(memory, heard, remembered);
}

#[inline(always)]
fn remember_plain(memory: &mut [f32; MEMORY], heard: &[f32], remembered: &[f32]) {
    let ([forget_a, keep_a, new_a], [forget_b, keep_b, new_b]) =
        (thirds(heard), thirds(remembered));
    for i in 0..MEMORY {
        let forget = sigmoid(forget_a[i] + forget_b[i]);
        let keep = sigmoid(keep_a[i] + keep_b[i]);
        let new = 2.0 * sigmoid(2.0 * (new_a[i] + forget * new_b[i])) - 1.0;
        memory[i] = new + keep * (memory[i] - new);
    }
}

#[inline(always)]
fn thirds(values: &[f32]) -> &[[f32; MEMORY]; 3] {
    values.as_chunks().0.as_chunks().0.first().expect("three parts")
}

/// To about seven digits, and without a call, so that many can be worked out side by side.
#[inline(always)]
fn sigmoid(x: f32) -> f32 {
    /// Adding this leaves a whole number in the lowest bits.
    const ROUND: f32 = 12_582_912.0;
    let x = -x.clamp(-80.0, 80.0);
    let shifted = x * std::f32::consts::LOG2_E + ROUND;
    let whole = shifted - ROUND;
    // The logarithm of 2, in two parts for exactness.
    let rest = x - whole * 0.693_359_4 + whole * 2.121_944_4e-4;
    let mut power = 1.987_569_1e-4;
    for factor in [1.398_199_9e-3, 8.333_452e-3, 4.166_579_6e-2, 1.666_666_5e-1, 0.5, 1.0, 1.0] {
        power = power * rest + factor;
    }
    let scale = f32::from_bits((shifted.to_bits() << 23).wrapping_add(1.0f32.to_bits()));
    1.0 / (1.0 + power * scale)
}

/// Both ways through the frames.
type BothWays = [Recurrent; 2];

fn both_ways(reader: &mut Reader, inputs: usize) -> Result<BothWays, String> {
    Ok([Recurrent::read(reader, inputs)?, Recurrent::read(reader, inputs)?])
}

/// Runs layers over windows of their own, and puts what they remember both ways side by side.
fn recur(threads: usize, jobs: &[(&BothWays, Vec<&[f32]>)]) -> Vec<Vec<Vec<f32>>> {
    let mut work = Vec::new();
    for (layers, windows) in jobs {
        for part in windows.chunks(ABREAST) {
            work.extend([(&layers[0], part, false), (&layers[1], part, true)]);
        }
    }
    let done = share(threads, work.len(), |at| {
        let (layer, windows, is_backward) = work[at];
        layer.run(windows, is_backward)
    });
    let mut joined = done.as_chunks::<2>().0.iter().flat_map(|[forward, backward]| {
        forward.iter().zip(backward).map(|(forward, backward)| {
            let frames =
                forward.as_chunks::<MEMORY>().0.iter().zip(backward.as_chunks::<MEMORY>().0);
            frames.flat_map(|(a, b)| [a, b]).flatten().copied().collect::<Vec<f32>>()
        })
    });
    jobs.iter().map(|(_, windows)| joined.by_ref().take(windows.len()).collect()).collect()
}

/// Does pieces of work on several threads, and gives the results in order.
fn share<T: Send>(threads: usize, count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let some = || {
        let mut done = Vec::new();
        loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            if at >= count {
                return done;
            }
            done.push((at, work(at)));
        }
    };
    let mut done: Vec<(usize, T)> = std::thread::scope(|scope| {
        let others: Vec<_> = (1..threads.min(count)).map(|_| scope.spawn(some)).collect();
        let mut done = some();
        for other in others {
            done.extend(other.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)));
        }
        done
    });
    done.sort_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, result)| result).collect()
}

/// Four of these hear different things in the same sound.
struct Stack {
    convolutions: Vec<Convolution>,
    features: Linear,
    recurrent: [BothWays; 2],
    keys: Linear,
}

impl Stack {
    fn read(reader: &mut Reader) -> Result<Self, String> {
        let mut convolutions = Vec::new();
        let mut inputs = 1;
        for outputs in CHANNELS.into_iter().flat_map(|channels| [channels; 2]) {
            convolutions.push(Convolution::read(reader, inputs, outputs)?);
            inputs = outputs;
        }
        Ok(Self {
            convolutions,
            features: Linear::read(reader, PITCHES * inputs, FEATURES)?,
            recurrent: [both_ways(reader, FEATURES)?, both_ways(reader, 2 * MEMORY)?],
            keys: Linear::read(reader, 2 * MEMORY, KEYS)?,
        })
    }

    /// What it sees in frames `from..to` of the bands.
    fn features(&self, bands: &[f32], from: usize, to: usize) -> Vec<f32> {
        let mut layers: Vec<Passing> = self
            .convolutions
            .iter()
            .enumerate()
            .map(|(at, layer)| Passing::new(layer, BANDS >> (at / 2), at % 2 == 1))
            .collect();
        let start = from.saturating_sub(AROUND);
        let end = (to + AROUND).min(bands.len() / BANDS);
        let mut seen = Vec::new();
        for frames in bands[start * BANDS..end * BANDS].chunks(BLOCK * BANDS) {
            push_through(&mut layers, frames, &mut seen);
        }
        if end < to + AROUND {
            // Silence brings out what is still on its way.
            for at in 0..layers.len() {
                let silence = vec![0.0; layers[at].pitches * layers[at].layer.inputs];
                push_through(&mut layers[at..], &silence, &mut seen);
            }
        }
        let inputs = self.features.matrix.inputs;
        let mut features = vec![0.0; (to - from) * FEATURES];
        self.features.run(&seen[(from - start) * inputs..], inputs, &mut features);
        features.iter_mut().for_each(|x| *x = x.max(0.0));
        features
    }
}

/// Which bins a band is made of.
struct Band {
    first: usize,
    weights: Vec<f32>,
    scale: f32,
    offset: f32,
}

pub struct Network {
    bands: Vec<Band>,
    /// These hear which notes sound, start and stop, and how hard they are struck.
    stacks: [Stack; 4],
    /// These put it together.
    starts: (BothWays, Linear),
    sounds: (BothWays, Linear),
}

/// The chances of all keys in a window, one frame after the other.
struct Chances {
    starts: Vec<f32>,
    sounds: Vec<f32>,
}

impl Network {
    pub fn load(path: &Path) -> Result<Self, String> {
        Self::from_bytes(&std::fs::read(path).map_err(|error| error.to_string())?)
    }

    /// The one that came with the plugin, if it did. It is large, and heard with now and then only,
    /// so it isn't kept.
    pub fn installed() -> Option<Self> {
        #[cfg(test)]
        let paths = std::env::var_os("EIGHTFOLD_GUITAR").map(std::path::PathBuf::from);
        #[cfg(not(test))]
        let paths = crate::files::beside_plugin("Mercy Suite guitar.bin");
        paths.into_iter().find_map(|path| Self::load(&path).ok())
    }

    /// Reads a tag, then 16-bit floats: the weights in the order they are used, with those that
    /// even out the levels already part of the ones before them.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let mut reader =
            Reader(bytes.strip_prefix(TAG).ok_or("These are not the weights of the guitar ear")?);
        let filters = reader.numbers(BANDS * BINS)?;
        let (scales, offsets) = (reader.numbers(BANDS)?, reader.numbers(BANDS)?);
        let band = |(filter, (scale, offset)): (&[f32; BINS], (f32, f32))| {
            let first = filter.iter().position(|x| *x != 0.0).unwrap_or(0);
            let end = filter.iter().rposition(|x| *x != 0.0).map_or(first, |last| last + 1);
            Band { first, weights: filter[first..end].to_vec(), scale, offset }
        };
        let bands =
            filters.as_chunks::<BINS>().0.iter().zip(scales.into_iter().zip(offsets)).map(band);
        let bands = bands.collect();
        let mut stack = || Stack::read(&mut reader);
        let stacks = [stack()?, stack()?, stack()?, stack()?];
        let mut last = |inputs| {
            Ok::<_, String>((
                both_ways(&mut reader, inputs)?,
                Linear::read(&mut reader, 2 * MEMORY, KEYS)?,
            ))
        };
        let (starts, sounds) = (last(2 * KEYS)?, last(3 * KEYS)?);
        if !reader.0.is_empty() {
            return Err("The weights are of another network".into());
        }
        Ok(Self { bands, stacks, starts, sounds })
    }

    /// How loud each band is around every [`HOP`]th sample, as the convolutions want it.
    fn bands(&self, sound: &[f32], threads: usize) -> Vec<f32> {
        let fft = Fft::new(SPECTRUM);
        let fade =
            |i: usize| (std::f64::consts::PI * i as f64 / SPECTRUM as f64).sin().powi(2) as f32;
        let fade: Vec<f32> = (0..SPECTRUM).map(fade).collect();
        // Beyond its ends the sound is mirrored.
        let last = sound.len() as isize - 1;
        let sample = |at: isize| sound[(last - (last - at.abs()).abs()) as usize];
        let frames = 1 + sound.len() / HOP;
        let some = |piece: usize| {
            let mut spectrum = vec![Complex::ZERO; SPECTRUM];
            let mut powers = [0.0; BINS];
            let mut all = Vec::with_capacity(PIECE * BANDS);
            for frame in piece * PIECE..frames.min((piece + 1) * PIECE) {
                let start = (frame * HOP) as isize - SPECTRUM as isize / 2;
                for (i, (bin, fade)) in spectrum.iter_mut().zip(&fade).enumerate() {
                    *bin = Complex::new(sample(start + i as isize) * fade, 0.0);
                }
                fft.forward(&mut spectrum);
                for (power, bin) in powers.iter_mut().zip(&spectrum) {
                    *power = bin.re * bin.re + bin.im * bin.im;
                }
                all.extend(self.bands.iter().map(|band| {
                    let powers = powers[band.first..].iter().zip(&band.weights);
                    let power: f32 = powers.map(|(power, weight)| power * weight).sum();
                    10.0 * power.max(1e-10).log10() * band.scale + band.offset
                }));
            }
            all
        };
        share(threads, frames.div_ceil(PIECE), some).concat()
    }

    /// The chances in windows of `length` frames that start at `starts`.
    fn hear(&self, bands: &[f32], starts: &[usize], length: usize, threads: usize) -> Vec<Chances> {
        let (Some(first), Some(last)) = (starts.first(), starts.last()) else {
            return Vec::new();
        };
        let frames = last + length - first;
        let bands = &bands[first * BANDS..][..frames * BANDS];
        let pieces = frames.div_ceil(PIECE);
        let features = share(threads, 4 * pieces, |at| {
            let from = at % pieces * PIECE;
            self.stacks[at / pieces].features(bands, from, frames.min(from + PIECE))
        });
        let features: Vec<Vec<f32>> = features.chunks_exact(pieces).map(<[_]>::concat).collect();
        let window = |all| {
            let window =
                |start| &<[f32]>::as_ref(all)[(start - first) * FEATURES..][..length * FEATURES];
            starts.iter().map(window).collect::<Vec<_>>()
        };
        let jobs: Vec<_> = self
            .stacks
            .iter()
            .zip(&features)
            .map(|(x, all)| (&x.recurrent[0], window(all)))
            .collect();
        let below = recur(threads, &jobs);
        let jobs: Vec<_> =
            self.stacks.iter().zip(&below).map(|(x, all)| (&x.recurrent[1], slices(all))).collect();
        let above = recur(threads, &jobs);
        let chances = |stack: usize| {
            above[stack].iter().map(move |window| self.stacks[stack].keys.chances(window))
        };
        // How hard notes are struck only counts where they start.
        let started: Vec<_> = chances(1)
            .zip(chances(3))
            .map(|(starts, force)| {
                let struck = starts.iter().zip(&force).map(|(start, force)| start.sqrt() * force);
                beside(&[&starts, &struck.collect::<Vec<_>>()])
            })
            .collect();
        let finish = |(layers, keys): &(BothWays, Linear), windows: &[Vec<f32>]| -> Vec<Vec<f32>> {
            recur(threads, &[(layers, slices(windows))])[0]
                .iter()
                .map(|x| keys.chances(x))
                .collect()
        };
        let starts = finish(&self.starts, &started);
        let sounding: Vec<_> = (chances(0).zip(&starts).zip(chances(2)))
            .map(|((sounds, starts), stops)| beside(&[&sounds, starts, &stops]))
            .collect();
        let sounds = finish(&self.sounds, &sounding);
        starts.into_iter().zip(sounds).map(|(starts, sounds)| Chances { starts, sounds }).collect()
    }

    /// Listens to a whole recording. Takes a while, so never on the audio thread.
    pub fn listen(&self, sound: &[f32], rate: f32, threads: usize) -> Vec<Heard> {
        let frames: Vec<_> = sound.iter().map(|x| [*x; 2]).collect();
        let sound = resample_loop(&frames, rate.into(), RATE.into());
        // With silence before it, so that a note right at the start is heard to start.
        let mut led = vec![0.0; LEAD * HOP];
        led.extend(sound.iter().map(|x| x[0]));
        let mut heard = self.listen_at_rate(led, threads);
        heard.iter_mut().for_each(|x| x.seconds -= LEAD as f32 / FRAMES_PER_SECOND);
        heard
    }

    fn listen_at_rate(&self, mut sound: Vec<f32>, threads: usize) -> Vec<Heard> {
        let frames = sound.len() / HOP;
        let padded = (frames + TAIL).max(WINDOW);
        sound.resize(padded * HOP, 0.0);
        let bands = self.bands(&sound, threads);
        let last = padded + 1 - WINDOW;
        let mut starts: Vec<usize> = (0..last).step_by(WINDOW - 2 * MARGIN).collect();
        starts.push(last);
        let mut heard = Vec::with_capacity(padded);
        for starts in starts.chunks(PART) {
            for (start, chances) in starts.iter().zip(self.hear(&bands, starts, WINDOW, threads)) {
                // The later window is right from its margin on.
                heard.truncate(if *start == 0 { 0 } else { start + MARGIN });
                for frame in heard.len()..start + WINDOW {
                    let row =
                        |all: &[f32]| std::array::from_fn(|key| all[(frame - start) * KEYS + key]);
                    heard.push(Heard {
                        seconds: frame as f32 / FRAMES_PER_SECOND,
                        starts: row(&chances.starts),
                        sounds: row(&chances.sounds),
                    });
                }
            }
        }
        heard.truncate(frames);
        heard
    }
}

fn slices(windows: &[Vec<f32>]) -> Vec<&[f32]> {
    windows.iter().map(Vec::as_slice).collect()
}

/// Puts the keys of several windows side by side, frame by frame.
fn beside(windows: &[&[f32]]) -> Vec<f32> {
    (0..windows[0].len() / KEYS)
        .flat_map(|frame| windows.iter().flat_map(move |window| &window[frame * KEYS..][..KEYS]))
        .copied()
        .collect()
}

/// Of silence before a recording, in frames.
const LEAD: usize = 20;
/// A start counts from this chance on, and a note goes on while it sounds at least this likely.
const STARTS: f32 = 0.3;
const SOUNDS: f32 = 0.1;
/// In frames.
const SHORTEST: usize = 3;
/// The keys a guitar has.
const LOWEST: usize = (28 - LOWEST_KEY) as usize;
const HIGHEST: usize = (88 - LOWEST_KEY) as usize;

/// The notes in what was heard, chords as notes that start together.
pub fn find_notes(heard: &[Heard]) -> Vec<Note> {
    let mut notes: Vec<Note> = (LOWEST..=HIGHEST).flat_map(|key| notes_of(heard, key)).collect();
    notes.sort_by(|a, b| (a.from, a.pitch).partial_cmp(&(b.from, b.pitch)).expect("numbers"));
    notes
}

/// The chance that a note was played, by how likely it starts. Learned from the right and wrong ones
/// in the same songs and recordings as in `ear.rs`; of the wrong ones, 60% are below 0.7.
fn sure(start: f32) -> f32 {
    1.0 / (1.0 + (4.4 - 9.1 * start).exp())
}

fn notes_of(heard: &[Heard], key: usize) -> Vec<Note> {
    let start = |frame: usize| heard[frame].starts[key];
    // The chance rises and falls over a few frames around a start.
    let is_peak = |at: &usize| {
        let [before, rise, top, fall, after] = std::array::from_fn(|i| start(at + i - 2));
        top >= STARTS
            && top > rise
            && rise >= before * 0.999
            && top >= fall
            && fall >= after * 0.999
    };
    let peaks: Vec<usize> = (2..heard.len().saturating_sub(2)).filter(is_peak).collect();
    let note = |(at, &peak): (usize, &usize)| {
        let end = peaks.get(at + 1).copied().unwrap_or(heard.len());
        let to = (peak + 1..end).find(|at| heard[*at].sounds[key] < SOUNDS).unwrap_or(end);
        if to - peak < SHORTEST {
            return None;
        }
        // Its slopes are straight, which tells where between the frames it is highest.
        let (rise, top, fall) = (start(peak - 1), start(peak), start(peak + 1));
        let between = 0.5 * (fall - rise) / (top - rise.min(fall)).max(1e-6);
        let steps = |frame: f32| (heard[0].seconds + frame / FRAMES_PER_SECOND) / STEP;
        // The grid takes off how late the other finder is.
        let from = steps(peak as f32 + between.clamp(-0.5, 0.5)) + LATE as f32 / STEP;
        let from = from.round().max(0.0) as usize;
        let to = (steps(to as f32).round() as usize).max(from + 1);
        let pitch = (key as i32 + LOWEST_KEY) as f32;
        Some(Note { sure: sure(top), ..Note::new(from, to, pitch) })
    };
    peaks.iter().enumerate().filter_map(note).collect()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Instant;

    use super::*;

    const THREADS: usize = 4;

    fn silence(frames: usize) -> Vec<Heard> {
        let frame = |at: usize| Heard {
            seconds: at as f32 / FRAMES_PER_SECOND,
            starts: [0.0; KEYS],
            sounds: [0.0; KEYS],
        };
        (0..frames).map(frame).collect()
    }

    /// Heard as starting at a frame, or a part of one later, and sounding until another.
    fn strike(heard: &mut [Heard], pitch: usize, from: f32, to: usize) {
        let key = pitch - LOWEST_KEY as usize;
        for (at, heard) in heard.iter_mut().enumerate() {
            heard.starts[key] += (0.9 - 0.2 * (at as f32 - from).abs()).max(0.0);
            if (from as usize..to).contains(&at) {
                heard.sounds[key] = 0.8;
            }
        }
    }

    fn found(heard: &[Heard]) -> Vec<(usize, usize, f32)> {
        find_notes(heard).iter().map(|note| (note.from, note.to, note.pitch)).collect()
    }

    #[test]
    fn finds_notes_between_frames_and_chords() {
        let mut heard = silence(200);
        strike(&mut heard, 40, 20.0, 60);
        strike(&mut heard, 47, 20.5, 80);
        // The first ends where it is struck again.
        strike(&mut heard, 40, 50.0, 200);
        // Two steps to a frame, and three that the grid takes off.
        assert_eq!(found(&heard), [(43, 100, 40.0), (44, 160, 47.0), (103, 400, 40.0)]);
    }

    #[test]
    fn leaves_out_the_unlikely_the_short_and_what_no_guitar_has() {
        let mut heard = silence(100);
        strike(&mut heard, 50, 20.0, 22);
        strike(&mut heard, 27, 20.0, 60);
        strike(&mut heard, 89, 20.0, 60);
        strike(&mut heard, 60, 20.0, 60);
        heard.iter_mut().for_each(|heard| heard.starts[60 - LOWEST_KEY as usize] *= 0.3);
        assert_eq!(found(&heard), []);
        assert_eq!(found(&silence(3)), []);
    }

    #[test]
    fn works_out_sigmoids_and_halves() {
        for i in -2000..=2000 {
            let x = i as f32 / 20.0;
            let exact = 1.0 / (1.0 + (-f64::from(x)).exp());
            assert!((f64::from(sigmoid(x)) - exact).abs() < 2e-7, "{x}");
        }
        let halves = [0x3c00, 0xc000, 0x3555, 0x0001, 0x8000, 0x7bff].map(half);
        assert_eq!(halves, [1.0, -2.0, 0.333_251_95, 2.0f32.powi(-24), 0.0, 65504.0]);
    }

    #[test]
    fn refuses_other_files() {
        assert!(Network::from_bytes(b"RIFF").is_err());
        assert!(Network::from_bytes(b"GTR1\0\0").is_err());
    }

    fn network() -> Network {
        let path = std::env::var("EIGHTFOLD_GUITAR").expect("EIGHTFOLD_GUITAR is the weights");
        Network::load(Path::new(&path)).unwrap()
    }

    fn floats(path: PathBuf) -> Vec<f32> {
        let bytes = std::fs::read(path).unwrap();
        bytes.as_chunks::<4>().0.iter().map(|x| f32::from_le_bytes(*x)).collect()
    }

    /// The reference hears ten seconds at a time, each on its own, and takes the middle of each.
    #[test]
    #[ignore = "needs the weights, and a folder of sounds with what the reference hears in them"]
    fn hears_as_the_reference() {
        let network = network();
        let folder = std::env::var("EIGHTFOLD_AUDIO").expect("EIGHTFOLD_AUDIO is the folder");
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|extension| extension != "sound") {
                continue;
            }
            let mut sound = floats(path.clone());
            let frames = sound.len() / HOP;
            let own = network.listen_at_rate(sound.clone(), THREADS);
            sound.resize((frames.div_ceil(500) * 500 + 1000) * HOP, 0.0);
            let mut heard = Chances { starts: Vec::new(), sounds: Vec::new() };
            for start in (0..frames).step_by(500) {
                let bands = network.bands(&sound[start * HOP..][..1000 * HOP], THREADS);
                let window = network.hear(&bands, &[0], WINDOW, THREADS).remove(0);
                let from = if start == 0 { 0 } else { 250 };
                for (all, new) in
                    [(&mut heard.starts, window.starts), (&mut heard.sounds, window.sounds)]
                {
                    all.truncate((start + from) * KEYS);
                    all.extend_from_slice(&new[from * KEYS..1000 * KEYS]);
                }
            }
            let name = path.file_name().unwrap().display();
            let differences = |heard: &[f32], extension: &str| {
                let reference = floats(path.with_extension(extension));
                let off = heard.iter().zip(&reference).map(|(a, b)| (a - b).abs());
                (off.clone().sum::<f32>() / reference.len() as f32, off.fold(0.0, f32::max))
            };
            let starts = differences(&heard.starts, "starts");
            let sounds = differences(&heard.sounds, "sounds");
            println!("{name}: same windows, mean and most {starts:?} {sounds:?}");
            let own_starts: Vec<f32> = own.iter().flat_map(|heard| heard.starts).collect();
            let own_sounds: Vec<f32> = own.iter().flat_map(|heard| heard.sounds).collect();
            let (own_starts, own_sounds) =
                (differences(&own_starts, "starts"), differences(&own_sounds, "sounds"));
            println!("{name}: own windows, mean and most {own_starts:?} {own_sounds:?}");
            assert!(starts.0 < 1e-3 && sounds.0 < 1e-3);
        }
    }

    /// Tells how long it takes. With a folder in EIGHTFOLD_OUT, keeps the chances and notes there.
    #[test]
    #[ignore = "prints numbers, and needs the weights"]
    fn guitar_report() {
        let started = Instant::now();
        let network = network();
        println!("weights read in {:.2} s", started.elapsed().as_secs_f32());
        let folder = std::env::var("EIGHTFOLD_OUT").map(PathBuf::from);
        let paths = std::env::var("EIGHTFOLD_AUDIO").expect("EIGHTFOLD_AUDIO lists WAV files");
        for path in paths.split(';').map(Path::new) {
            let audio = crate::wav::read(&std::fs::read(path).unwrap()).unwrap();
            let sound: Vec<f32> = audio.frames.iter().map(|x| 0.5 * (x[0] + x[1])).collect();
            let started = Instant::now();
            let heard = network.listen(&sound, audio.sample_rate as f32, THREADS);
            let took = started.elapsed().as_secs_f32();
            let notes = find_notes(&heard);
            let name = path.file_stem().unwrap().display();
            println!("{name}: {} s in {took:.2} s, {} notes", heard.len() / 100, notes.len());
            if let Ok(folder) = &folder {
                let chances = heard.iter().flat_map(|x| x.starts.iter().chain(&x.sounds));
                let bytes: Vec<u8> = chances.flat_map(|x| x.to_le_bytes()).collect();
                std::fs::write(folder.join(format!("{name}.heard")), bytes).unwrap();
                let lines = notes.iter().map(|x| format!("{} {} {}\n", x.from, x.to, x.pitch));
                std::fs::write(folder.join(format!("{name}.notes")), lines.collect::<String>())
                    .unwrap();
            }
        }
    }
}
