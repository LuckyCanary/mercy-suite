//! Hears which notes sound together. This is Spotify's Basic Pitch (Bittner et al., ICASSP 2022,
//! Apache 2.0, see `licenses/basic-pitch.txt`), a small network behind a bank of filters, three to
//! a semitone over almost nine octaves, that finds chords as well as single notes. Its weights are in
//! `basic_pitch.bin`, in the order [`Weights`] reads them.

use std::sync::OnceLock;

use super::guitar::{self, Network};
use super::tab::LATE;
use super::{Note, STEP, technique};
use crate::dsp::Frame;
use crate::dsp::resample::resample_loop;

/// The rate it was trained at.
const RATE: f32 = 22_050.0;
/// It hears about two seconds at a time, in frames this many samples apart.
const WINDOW: usize = 43_844;
const HOP: usize = 256;
const FRAMES: usize = 172;
/// Frames on either side of a window that lack what comes before or after.
const EDGE: usize = 15;
pub const KEYS: usize = 88;
/// The MIDI number of the first key.
pub const LOWEST_KEY: i32 = 21;
/// Three to a semitone.
const PITCHES: usize = 3 * KEYS;
const PER_OCTAVE: usize = 36;
const OCTAVES: usize = 9;
const FILTER: usize = 256;
const BINS: usize = 309;
/// How many bins up the harmonics are: an octave below, the note, and its overtones up to the seventh.
const HARMONICS: [isize; 8] = [-36, 0, 36, 57, 72, 84, 93, 101];
const THREADS: usize = 4;

/// Rows of `width` values, one per frame, for each channel.
struct Map {
    channels: usize,
    width: usize,
    values: Vec<f32>,
}

impl Map {
    fn new(channels: usize, width: usize) -> Self {
        Self { channels, width, values: vec![0.0; channels * FRAMES * width] }
    }

    fn row(&self, channel: usize, frame: usize) -> &[f32] {
        let at = (channel * FRAMES + frame) * self.width;
        &self.values[at..at + self.width]
    }

    fn each(mut self, change: fn(f32) -> f32) -> Self {
        self.values.iter_mut().for_each(|value| *value = change(*value));
        self
    }

    fn with(mut self, other: &Self) -> Self {
        self.channels += other.channels;
        self.values.extend_from_slice(&other.values);
        self
    }
}

fn relu(x: f32) -> f32 {
    x.max(0.0)
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

struct Layer {
    kernel: Vec<f32>,
    bias: Vec<f32>,
    inputs: usize,
    /// Over time and over pitch.
    size: [usize; 2],
    /// Pitches from one output to the next, and how far the first one reaches below the lowest.
    stride: usize,
    pad: usize,
}

impl Layer {
    fn run(&self, input: &Map) -> Map {
        let mut output = Map::new(self.bias.len(), input.width / self.stride);
        let ([times, pitches], width) = (self.size, output.width);
        // A row with room on both sides, so no pitch needs a check.
        let mut row = vec![0.0; input.width + 2 * pitches];
        for from in 0..self.inputs {
            for frame in 0..FRAMES {
                row[pitches..pitches + input.width].copy_from_slice(input.row(from, frame));
                for time in 0..times {
                    let Some(at) = (frame + times / 2).checked_sub(time).filter(|at| *at < FRAMES)
                    else {
                        continue;
                    };
                    for to in 0..self.bias.len() {
                        let start = (to * FRAMES + at) * width;
                        let sums = &mut output.values[start..start + width];
                        let kernel = ((to * self.inputs + from) * times + time) * pitches;
                        for (pitch, weight) in
                            self.kernel[kernel..kernel + pitches].iter().enumerate()
                        {
                            let heard = &row[pitches - self.pad + pitch..];
                            if self.stride == 1 {
                                sums.iter_mut().zip(heard).for_each(|(sum, x)| *sum += weight * x);
                            } else {
                                let heard = heard.iter().step_by(self.stride);
                                sums.iter_mut().zip(heard).for_each(|(sum, x)| *sum += weight * x);
                            }
                        }
                    }
                }
            }
        }
        let each = output.values.chunks_mut(FRAMES * width).zip(&self.bias);
        each.for_each(|(values, bias)| values.iter_mut().for_each(|value| *value += bias));
        output
    }
}

struct Weights {
    real: Vec<f32>,
    imaginary: Vec<f32>,
    halving: Vec<f32>,
    lengths: Vec<f32>,
    contour: [Layer; 2],
    note: [Layer; 2],
    onset: [Layer; 2],
}

impl Weights {
    fn get() -> &'static Self {
        static WEIGHTS: OnceLock<Weights> = OnceLock::new();
        WEIGHTS.get_or_init(Self::read)
    }

    fn read() -> Self {
        let bytes = include_bytes!("basic_pitch.bin").as_chunks().0;
        let mut values = bytes.iter().map(|bytes| f32::from_le_bytes(*bytes));
        let mut take = |count: usize| values.by_ref().take(count).collect::<Vec<f32>>();
        let filters = [take(PER_OCTAVE * FILTER), take(PER_OCTAVE * FILTER)];
        let (halving, lengths) = (take(FILTER), take(BINS));
        let mut layer = |inputs, outputs, size: [usize; 2], stride, pad| Layer {
            kernel: take(outputs * inputs * size[0] * size[1]),
            bias: take(outputs),
            inputs,
            size,
            stride,
            pad,
        };
        let contour = [layer(8, 8, [3, 39], 1, 19), layer(8, 1, [5, 5], 1, 2)];
        let note = [layer(1, 32, [7, 7], 3, 2), layer(32, 1, [7, 3], 1, 1)];
        let onset = [layer(8, 32, [5, 5], 3, 1), layer(33, 1, [3, 3], 1, 1)];
        let [real, imaginary] = filters;
        Self { real, imaginary, halving, lengths, contour, note, onset }
    }

    /// How loud each pitch is in each frame, from 0 for the least to 1 for the most.
    fn listen(&self, window: &[f32]) -> Map {
        let mut spectrum = Map::new(1, BINS);
        let mut sound = window.to_vec();
        for octave in 0..OCTAVES {
            let hop = HOP >> octave;
            let mut padded: Vec<f32> = sound[1..=FILTER / 2].iter().rev().copied().collect();
            padded.extend_from_slice(&sound);
            padded.extend(sound[sound.len() - FILTER / 2 - 1..sound.len() - 1].iter().rev());
            // The filters of the lowest octaves reach below the lowest pitch.
            let lowest = ((OCTAVES - 1 - octave) * PER_OCTAVE) as isize
                - (OCTAVES * PER_OCTAVE - BINS) as isize;
            for frame in 0..FRAMES {
                let heard = &padded[frame * hop..frame * hop + FILTER];
                for filter in 0..PER_OCTAVE {
                    let Ok(bin) = usize::try_from(lowest + filter as isize) else { continue };
                    let part = |filters: &[f32]| dot(&filters[filter * FILTER..], heard);
                    let power = part(&self.real).powi(2) + part(&self.imaginary).powi(2);
                    let decibels = 10.0 * (power * self.lengths[bin].powi(2) + 1e-10).log10();
                    spectrum.values[frame * BINS + bin] = decibels;
                }
            }
            if octave + 1 < OCTAVES {
                let mut wide = vec![0.0; FILTER / 2 - 1];
                wide.extend_from_slice(&sound);
                wide.resize(wide.len() + FILTER / 2 - 1, 0.0);
                sound = wide.windows(FILTER).step_by(2).map(|x| dot(&self.halving, x)).collect();
            }
        }
        let least = spectrum.values.iter().copied().fold(f32::INFINITY, f32::min);
        let most = spectrum.values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let range = if most > least { (most - least).recip() } else { 0.0 };
        spectrum.values.iter_mut().for_each(|value| *value = (*value - least) * range);
        spectrum
    }

    /// The chance of a note starting and of one sounding, by frame and key.
    fn hear(&self, window: &[f32]) -> [Map; 2] {
        let spectrum = self.listen(window);
        let mut stacked = Map::new(HARMONICS.len(), PITCHES);
        for (channel, shift) in HARMONICS.into_iter().enumerate() {
            for frame in 0..FRAMES {
                let from = spectrum.row(0, frame);
                let at = (channel * FRAMES + frame) * PITCHES;
                for (pitch, value) in stacked.values[at..at + PITCHES].iter_mut().enumerate() {
                    let bin = usize::try_from(pitch as isize + shift).ok();
                    let heard = bin.and_then(|bin| from.get(bin));
                    // The scale it learned for the spectrum. Beyond its ends there is nothing.
                    *value = heard.map_or(0.0, |heard| heard * 2.480_741 - 0.876_918_3);
                }
            }
        }
        let [first, second] = &self.contour;
        let contour = second.run(&first.run(&stacked).each(relu)).each(sigmoid);
        let [first, second] = &self.note;
        let note = second.run(&first.run(&contour).each(relu)).each(sigmoid);
        let [first, second] = &self.onset;
        let attack = first.run(&stacked).each(relu);
        let both = Map { channels: 1, width: KEYS, values: note.values.clone() }.with(&attack);
        [second.run(&both).each(sigmoid), note]
    }
}

/// Eight sums side by side, which the compiler turns into one instruction each.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut sums = [0.0f32; 8];
    for (a, b) in a.as_chunks::<8>().0.iter().zip(b.as_chunks::<8>().0) {
        sums.iter_mut().zip(a.iter().zip(b)).for_each(|(sum, (a, b))| *sum += a * b);
    }
    sums.iter().sum()
}

/// A moment of a recording: for every key, the chance that a note starts there, and that one sounds.
#[derive(Clone, Debug)]
pub struct Heard {
    pub seconds: f32,
    pub starts: [f32; KEYS],
    pub sounds: [f32; KEYS],
}

/// Listens to a whole recording. Takes a moment, so never on the audio thread.
pub fn listen(sound: &[f32], rate: f32) -> Vec<Heard> {
    let weights = Weights::get();
    let frames: Vec<_> = sound.iter().map(|x| [*x; 2]).collect();
    let sound: Vec<f32> =
        resample_loop(&frames, rate.into(), RATE.into()).iter().map(|x| x[0]).collect();
    let step = WINDOW - 2 * EDGE * HOP;
    // With silence before it, so that a note right at the start is heard to start.
    let lead = 2 * EDGE * HOP;
    let mut padded = vec![0.0; lead];
    padded.extend_from_slice(&sound);
    let starts: Vec<usize> = (0..padded.len()).step_by(step).collect();
    let hear = |start: usize| {
        let mut window = vec![0.0; WINDOW];
        let end = padded.len().min(start + WINDOW);
        window[..end - start].copy_from_slice(&padded[start..end]);
        let [onset, note] = weights.hear(&window);
        let frames = (EDGE..FRAMES - EDGE).map(move |frame| Heard {
            seconds: ((start + frame * HOP) as f32 - lead as f32) / RATE,
            starts: onset.row(0, frame).try_into().unwrap_or([0.0; KEYS]),
            sounds: note.row(0, frame).try_into().unwrap_or([0.0; KEYS]),
        });
        frames.collect::<Vec<_>>()
    };
    let share = starts.len().div_ceil(THREADS).max(1);
    let windows: Vec<Vec<Heard>> = std::thread::scope(|scope| {
        let hear = &hear;
        let parts: Vec<_> = starts
            .chunks(share)
            .map(|part| scope.spawn(move || part.iter().map(|at| hear(*at)).collect::<Vec<_>>()))
            .collect();
        parts.into_iter().filter_map(|part| part.join().ok()).flatten().collect()
    });
    let mut heard: Vec<Heard> = Vec::new();
    for frame in windows.into_iter().flatten() {
        // Neighbouring windows share a frame.
        if heard.last().is_none_or(|last| frame.seconds > last.seconds + 0.004) {
            heard.push(frame);
        }
    }
    heard
}

/// A start counts from this chance on, and a note goes on while it sounds at least this likely.
/// These and what follows are tuned on 90 recordings of four guitarists in GuitarSet: on two others
/// they find 92% of single lines right and 77% of strummed chords, up from 85% and 71%.
const STARTS: f32 = 0.6;
const SOUNDS: f32 = 0.4;
/// It may drop out for fewer frames than this, and has to last longer than that many.
const DROPOUT: usize = 4;
const SHORTEST: usize = 6;
/// Overtones of a note that starts by then are no notes of their own, unless about as likely.
const OVERTONES: [usize; 5] = [12, 19, 24, 28, 31];
const OVERTONE_SHARE: f32 = 0.7;
const TOGETHER: usize = 3;
/// It hears a start this much early.
const EARLY_SECONDS: f32 = 0.012;
/// What is this much quieter than the loudest playing is hum, or a hand on the strings.
const FLOOR_DB: f32 = 24.0;
/// The keys a bass or a guitar has.
const LOWEST: usize = (28 - LOWEST_KEY) as usize;
const HIGHEST: usize = (88 - LOWEST_KEY) as usize;

struct Struck {
    from: usize,
    to: usize,
    key: usize,
    /// How likely it starts there, and on average that it sounds.
    start: f32,
    likely: f32,
}

/// The notes of what was heard, by frames.
fn strike(heard: &[Heard]) -> Vec<Struck> {
    let mut sounds: Vec<[f32; KEYS]> = heard.iter().map(|frame| frame.sounds).collect();
    let mut notes = Vec::new();
    // From the end, so that a note stops where the same one starts again.
    for frame in (1..heard.len().saturating_sub(1)).rev() {
        for key in (LOWEST..=HIGHEST).rev() {
            let start = |frame: usize| heard[frame].starts[key];
            let is_peak = start(frame) > start(frame - 1) && start(frame) > start(frame + 1);
            if start(frame) < STARTS || !is_peak {
                continue;
            }
            let (mut to, mut silent) = (frame + 1, 0);
            while to < heard.len() - 1 && silent < DROPOUT {
                silent = if sounds[to][key] < SOUNDS { silent + 1 } else { 0 };
                to += 1;
            }
            to -= silent;
            if to <= frame + SHORTEST {
                continue;
            }
            let likely = heard[frame..to].iter().map(|frame| frame.sounds[key]).sum::<f32>();
            // Its neighbours only sounded along.
            sounds[frame..to].iter_mut().for_each(|sounds| sounds[key - 1..=key + 1].fill(0.0));
            let likely = likely / (to - frame) as f32;
            notes.push(Struck { from: frame, to, key, start: start(frame), likely });
        }
    }
    let is_overtone = |note: &Struck| {
        notes.iter().any(|other| {
            note.key.checked_sub(other.key).is_some_and(|apart| OVERTONES.contains(&apart))
                && other.from <= note.from + TOGETHER
                && other.to > note.from + TOGETHER
                && note.likely < OVERTONE_SHARE * other.likely
        })
    };
    let mut kept: Vec<usize> = (0..notes.len()).filter(|at| !is_overtone(&notes[*at])).collect();
    kept.sort_by_key(|at| (notes[*at].from, notes[*at].key));
    let mut notes: Vec<Option<Struck>> = notes.into_iter().map(Some).collect();
    kept.into_iter().filter_map(|at| notes[at].take()).collect()
}

/// The chance that a note was played, learned from the right and wrong ones in 105 recordings of
/// GuitarSet and 125 songs. Of the fifth of the notes that are below 0.7, nearly half are wrong.
fn sure(note: &Struck) -> f32 {
    1.0 / (1.0 + (7.0 - 8.9 * note.start - 1.7 * note.likely).exp())
}

/// The notes of a recording, chords as notes that start together.
pub fn find_notes(frames: &[Frame], rate: f32) -> Vec<Note> {
    let sound: Vec<f32> = frames.iter().map(|x| 0.5 * (x[0] + x[1])).collect();
    let notes = match Network::installed() {
        Some(guitar) => {
            // The program around the plugin may be playing meanwhile.
            let threads = std::thread::available_parallelism().map_or(1, |count| count.get() / 3);
            let heard = guitar.listen(&sound, rate, threads.max(1));
            loud_ones(&sound, rate, guitar::find_notes(&heard))
        }
        None => loud_ones(&sound, rate, notes_in(&listen(&sound, rate))),
    };
    technique::mark(&sound, rate, &notes)
}

fn notes_in(heard: &[Heard]) -> Vec<Note> {
    let seconds = |frame: usize| heard[frame].seconds + EARLY_SECONDS;
    let notes = strike(heard).into_iter().map(|note| {
        // The grid takes off how late the other finder is.
        let from = ((seconds(note.from) + LATE as f32) / STEP).max(0.0);
        let to = (seconds(note.to) / STEP).max(from + 1.0);
        let pitch = (note.key as i32 + LOWEST_KEY) as f32;
        Note { sure: sure(&note), ..Note::new(from as usize, to as usize, pitch) }
    });
    notes.collect()
}

/// Leaves out what is only hum or a hand on the strings.
fn loud_ones(sound: &[f32], rate: f32, mut notes: Vec<Note>) -> Vec<Note> {
    let power = |part: &[f32]| part.iter().map(|x| x * x).sum::<f32>() / part.len() as f32;
    let levels: Vec<f32> = sound.chunks(((2.0 * rate * STEP) as usize).max(1)).map(power).collect();
    let mut sorted = levels.clone();
    sorted.sort_by(f32::total_cmp);
    let Some(loud) = sorted.get(sorted.len() * 98 / 100).filter(|loud| **loud > 1e-10) else {
        return Vec::new();
    };
    let floor = loud * 10.0f32.powf(-FLOOR_DB / 10.0);
    let late = (LATE as f32 / STEP) as usize;
    notes.retain(|note| {
        let from = note.from.saturating_sub(late) / 2;
        levels.iter().skip(from.saturating_sub(1)).take(12).any(|level| *level > floor)
    });
    notes
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// A plucked string with overtones that die away faster the higher they are.
    fn pluck(sound: &mut [f32], rate: f32, seconds: f32, key: i32) {
        let hz = 440.0 * ((key - 69) as f32 / 12.0).exp2();
        let from = (seconds * rate) as usize;
        for (i, sample) in sound[from..].iter_mut().enumerate().take(rate as usize) {
            let t = i as f32 / rate;
            *sample += (1..12)
                .map(|h| h as f32)
                .map(|h| {
                    let wave = (std::f32::consts::TAU * (h * hz * t).fract()).sin();
                    0.1 / h * (-(1.0 + h) * t).exp() * wave
                })
                .sum::<f32>();
        }
    }

    #[test]
    fn it_hears_every_note_of_a_chord_and_nothing_in_silence() {
        let rate = 48_000.0;
        let mut sound = vec![0.0; 4 * rate as usize];
        let chord = [45, 52, 57, 61];
        chord.iter().for_each(|key| pluck(&mut sound, rate, 2.0, *key));
        let heard = listen(&sound, rate);
        assert!((heard.last().unwrap().seconds - 4.0).abs() < 1.7);
        let at = |seconds: f32| {
            let frame = heard.iter().find(|frame| frame.seconds >= seconds).unwrap();
            // From the lowest string up: what is common to a chord can sound like a note below it.
            let keys = (19..KEYS).filter(|key| frame.sounds[*key] > 0.5);
            keys.map(|key| key as i32 + LOWEST_KEY).collect::<Vec<_>>()
        };
        assert_eq!(at(2.2), chord);
        assert_eq!(at(1.0), [0; 0]);
        let start = heard.iter().find(|frame| frame.starts[(45 - LOWEST_KEY) as usize] > 0.4);
        assert!((start.unwrap().seconds - 2.0).abs() < 0.05);
    }

    /// Writes what it hears in a take beside it, for comparing with the original.
    #[test]
    #[ignore = "writes files"]
    fn ear_report() {
        let path = std::env::var("EIGHTFOLD_AUDIO").expect("a WAV file");
        let sound = crate::wav::read(&std::fs::read(path).unwrap()).unwrap();
        let mono: Vec<f32> = sound.frames.iter().map(|x| 0.5 * (x[0] + x[1])).collect();
        let started = std::time::Instant::now();
        let heard = listen(&mono, sound.sample_rate);
        println!("{} frames in {:.1} s", heard.len(), started.elapsed().as_secs_f32());
        let rows = heard.iter().flat_map(|x| {
            std::iter::once(x.seconds).chain(x.starts).chain(x.sounds).flat_map(f32::to_le_bytes)
        });
        std::fs::write(std::env::var("EIGHTFOLD_HEARD").unwrap(), rows.collect::<Vec<u8>>())
            .unwrap();
    }

    /// Of the notes that were played, how many it finds within 50 ms, how many of those it finds
    /// were played, and how many get the string and fret of the tab. `EIGHTFOLD_TABS` is a folder
    /// of WAV files with a text beside each: the strings, then a line for each note with its
    /// seconds, pitch, string and fret. `EIGHTFOLD_PART` such as `0/4` takes every fourth.
    /// `EIGHTFOLD_NEAR` is a fret to play them around.
    #[test]
    #[ignore = "reads files"]
    fn tab_accuracy() {
        let folder = std::env::var("EIGHTFOLD_TABS").expect("a folder");
        let part = std::env::var("EIGHTFOLD_PART").unwrap_or("0/1".to_owned());
        let (part, parts) = part.split_once('/').unwrap();
        let near = std::env::var("EIGHTFOLD_NEAR").ok().map(|fret| fret.parse().unwrap());
        let mut texts: Vec<_> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "txt"))
            .collect();
        texts.sort();
        let texts = texts.iter().skip(part.parse().unwrap()).step_by(parts.parse().unwrap());
        for path in texts {
            let text = std::fs::read_to_string(path).unwrap();
            let mut lines = text.lines();
            let numbers = |line: &str| -> Vec<f64> {
                line.split(' ').filter_map(|word| word.parse().ok()).collect()
            };
            let strings: Vec<i32> =
                numbers(lines.next().unwrap()).into_iter().map(|x| x as i32).collect();
            let played: Vec<Vec<f64>> = lines.map(numbers).filter(|note| note.len() > 3).collect();
            let wav = std::fs::read(path.with_extension("wav")).unwrap();
            let sound = crate::wav::read(&wav).unwrap();
            let mono: Vec<f32> = sound.frames.iter().map(|x| 0.5 * (x[0] + x[1])).collect();
            // What the network hears doesn't change with the rules, and takes the longest.
            let guitar = Network::installed();
            let kept = path.with_extension(if guitar.is_some() { "guitar" } else { "heard" });
            if !kept.exists() {
                let each = match &guitar {
                    Some(guitar) => guitar.listen(&mono, sound.sample_rate, 4),
                    None => listen(&mono, sound.sample_rate),
                };
                let numbers = each.iter().flat_map(|heard| {
                    [&[heard.seconds][..], &heard.starts, &heard.sounds].concat()
                });
                let bytes: Vec<u8> = numbers.flat_map(f32::to_le_bytes).collect();
                std::fs::write(&kept, bytes).unwrap();
            }
            let heard: Vec<f32> = std::fs::read(&kept)
                .unwrap()
                .as_chunks::<4>()
                .0
                .iter()
                .map(|x| f32::from_le_bytes(*x))
                .collect();
            let heard: Vec<Heard> = heard
                .as_chunks::<{ 1 + 2 * KEYS }>()
                .0
                .iter()
                .map(|x| Heard {
                    seconds: x[0],
                    starts: x[1..=KEYS].try_into().unwrap(),
                    sounds: x[1 + KEYS..].try_into().unwrap(),
                })
                .collect();
            let found =
                if guitar.is_some() { guitar::find_notes(&heard) } else { notes_in(&heard) };
            let found = loud_ones(&mono, sound.sample_rate, found);
            if let Ok(folder) = std::env::var("EIGHTFOLD_FOUND") {
                let each = found.iter().map(|note| {
                    let start = note.from as f64 * f64::from(STEP) - LATE;
                    let end = note.to as f64 * f64::from(STEP);
                    format!("{start:.3} {} {end:.3} {:.2}\n", note.pitch, note.sure)
                });
                let name = path.file_name().unwrap();
                std::fs::write(Path::new(&folder).join(name), each.collect::<String>()).unwrap();
            }
            let mut used = vec![false; found.len()];
            let mut hits = 0;
            for note in &played {
                let off = |at: &usize| {
                    let start = found[*at].from as f64 * f64::from(STEP) - LATE;
                    (start - note[0]).abs()
                };
                let is_it = |at: &usize| {
                    !used[*at] && f64::from(found[*at].pitch) == note[1] && off(at) <= 0.05
                };
                let nearest =
                    (0..found.len()).filter(is_it).min_by(|a, b| off(a).total_cmp(&off(b)));
                if let Some(at) = nearest {
                    used[at] = true;
                    hits += 1;
                }
            }
            // The fingering alone, from the right notes.
            let step = |seconds: f64| (seconds / f64::from(STEP)) as usize;
            let exact: Vec<Note> = played
                .iter()
                .map(|note| Note::new(step(note[0]), step(note[0]) + 20, note[1] as f32))
                .collect();
            let places = crate::takes::tab::places_of(&exact, &strings, near);
            let same = played
                .iter()
                .zip(&places)
                .filter(|(note, place)| **place == Some((note[2] as usize, note[3] as i32)));
            println!(
                "SCORE {} {hits} {} {} {}",
                path.file_stem().unwrap().display(),
                played.len(),
                found.len(),
                same.count()
            );
        }
    }
}
