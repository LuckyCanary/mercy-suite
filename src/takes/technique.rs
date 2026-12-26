//! Finds how notes are played: bends, slides and vibrato. It follows the pitch of single notes around
//! where the finder heard them, and looks for the pick at their starts. What isn't sure is left out,
//! and so are hammer-ons and pull-offs: soft picking, and every note of a compressed or distorted
//! guitar, looks too much like them.

use std::f32::consts::{SQRT_2, TAU};

use super::tab::LATE;
use super::{Note, STEP};
use crate::dsp::fft::{Complex, Fft};
use crate::dsp::resample::resample_loop;

/// A string that is bent while it sounds, in half steps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    pub steps: i32,
    pub released: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Technique {
    pub bend: Option<Bend>,
    pub vibrato: bool,
    /// The pitch of the next note, if the finger slides there.
    pub slide: Option<i32>,
}

impl Technique {
    /// What stands behind the fret in a tab of letters.
    pub fn marks(&self) -> String {
        let bend = self.bend.map_or("", |bend| if bend.released { "br" } else { "b" });
        let vibrato = if self.vibrato { "~" } else { "" };
        let slide = if self.slide.is_some() { "/" } else { "" };
        format!("{bend}{vibrato}{slide}")
    }
}

/// Overtones up to 5 kHz tell the pitch well enough, and quickly.
const RATE: f32 = 11_025.0;
const SPECTRUM: usize = 2048;
const OVERTONES: f32 = 4_500.0;
/// The pitch is looked for in steps of this many semitones.
const FINE: f32 = 0.1;
/// Notes that start this close together, in steps, are a chord, whose pitches can't be told apart.
const TOGETHER: usize = 10;
/// The longest gap between two notes on one string that are played with one pick, in steps.
const GAP: usize = 16;
/// Notes that sound together for less than this many steps don't disturb each other.
const BEATING: usize = 20;
/// How far before and after the start of a note to look for how it is reached, in seconds.
const AROUND: f32 = 0.12;
/// A pitch counts as reached this close to it, in semitones.
const CLOSE: f32 = 0.2;
const FARTHEST_SLIDE: i32 = 12;
const FARTHEST_BEND: i32 = 3;
/// About the length of a slot in which the loudness is measured, in seconds.
const SLOT: f32 = 0.0025;

struct Ear {
    sound: Vec<f32>,
    fft: Fft,
    /// The loudness in each slot, of the highs and of everything.
    highs: Vec<f32>,
    levels: Vec<f32>,
    /// The length of a slot in seconds, which is a whole number of samples.
    slot: f32,
}

/// How the start of a note stands out from what was there before.
#[derive(Clone, Copy)]
struct Start {
    highs: f32,
    level: f32,
}

impl Start {
    /// Whether the string sounded on rather than being picked, more or less strictly.
    fn is_soft(self, highs: f32, level: f32) -> bool {
        self.highs < highs && self.level < level
    }
}

/// How the pitch gets from one note to another.
#[derive(Clone, Copy, Debug)]
struct Glide {
    seconds: f32,
    /// The most it goes on within 5 and 15 ms, and the most it turns back, in semitones.
    jump: f32,
    steepest: f32,
    back: f32,
    /// The share of the way that is spent at the frets in between.
    at_frets: f32,
    /// Whether it stays at both ends.
    is_held: bool,
}

/// How a note follows another.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Bend(i32),
    Same,
    Slide,
}

fn peak(values: &[f32]) -> f32 {
    values.iter().copied().fold(0.0, f32::max)
}

impl Ear {
    fn new(sound: &[f32], rate: f32) -> Self {
        let frames: Vec<_> = sound.iter().map(|x| [*x; 2]).collect();
        let slow = resample_loop(&frames, rate.into(), RATE.into());
        let slot = ((SLOT * rate) as usize).max(1);
        let loudness = |part: &[f32]| {
            (part.iter().map(|x| x * x).sum::<f32>() / part.len() as f32).sqrt() + 1e-7
        };
        let edges: Vec<f32> = sound.windows(3).map(|x| x[0] - 2.0 * x[1] + x[2]).collect();
        Self {
            sound: slow.iter().map(|x| x[0]).collect(),
            fft: Fft::new(SPECTRUM),
            highs: edges.chunks(slot).map(loudness).collect(),
            levels: sound.chunks(slot).map(loudness).collect(),
            slot: slot as f32 / rate,
        }
    }

    fn start(&self, seconds: f32) -> Option<Start> {
        let at = (seconds / self.slot) as usize;
        if at < 30 || at + 16 > self.highs.len() {
            return None;
        }
        let before = super::median(self.highs[at - 30..at - 8].to_vec());
        Some(Start {
            highs: peak(&self.highs[at - 6..at + 12]) / before,
            level: peak(&self.levels[at..at + 16]) / peak(&self.levels[at - 16..at - 4]),
        })
    }

    /// How strong each frequency is around a moment.
    fn spectrum(&self, seconds: f32, pitch: f32, spectrum: &mut Vec<Complex>) -> Option<Vec<f32>> {
        // A few waves of the note, or low ones would blur.
        let length = ((4.2 / hertz(pitch)).clamp(0.024, 0.042) * RATE) as usize;
        let from = ((seconds * RATE) as usize).checked_sub(length / 2)?;
        let part = self.sound.get(from..from + length)?;
        spectrum.clear();
        spectrum.extend(part.iter().enumerate().map(|(at, x)| {
            let fade = 0.5 - 0.5 * (TAU * at as f32 / (length - 1) as f32).cos();
            Complex::new(x * fade, 0.0)
        }));
        spectrum.resize(SPECTRUM, Complex::ZERO);
        self.fft.forward(spectrum);
        Some(
            spectrum[..=SPECTRUM / 2]
                .iter()
                .map(|bin| (bin.re * bin.re + bin.im * bin.im).sqrt().sqrt())
                .collect(),
        )
    }

    /// The pitch of what sounds between two pitches, every step of a stretch in seconds.
    fn follow(&self, from: f32, to: f32, lowest: f32, highest: f32) -> Vec<f32> {
        let count = ((highest - lowest) / FINE).round() as usize + 1;
        let pitch = |at: f32| lowest + FINE * at;
        // Higher ones count a little less.
        let overtones = ((OVERTONES / hertz(highest)) as usize).clamp(3, 8);
        let weights: Vec<f32> = (1..=overtones).map(|n| (n as f32).powf(-0.3)).collect();
        let bins: Vec<f32> =
            (0..count).map(|at| hertz(pitch(at as f32)) / RATE * SPECTRUM as f32).collect();
        let mut spectrum = Vec::new();
        // The best way to every pitch at every step, on which leaps cost something.
        let mut ways: Vec<Vec<usize>> = Vec::new();
        let mut fits: Vec<Vec<f32>> = Vec::new();
        let mut sums = vec![0.0f32; count];
        for step in 0..((to - from) / STEP).max(0.0) as usize {
            let seconds = from + step as f32 * STEP;
            let fit = match self.spectrum(seconds, 0.5 * (lowest + highest), &mut spectrum) {
                Some(heard) => fit(&heard, &bins, &weights),
                None => vec![0.0; count],
            };
            let best = peak(&sums) - 0.12;
            let far = sums.iter().position(|sum| *sum - 0.12 >= best).unwrap_or(0);
            let way = |at: usize| {
                let near = at.saturating_sub(30)..(at + 31).min(count);
                let cost = |from: usize| sums[from] - 0.004 * from.abs_diff(at) as f32;
                let near = near.max_by(|a, b| cost(*a).total_cmp(&cost(*b))).unwrap_or(at);
                if cost(near) >= best { (near, cost(near)) } else { (far, best) }
            };
            let each: Vec<(usize, f32)> = (0..count).map(way).collect();
            sums = each.iter().zip(&fit).map(|((_, sum), fit)| sum + fit).collect();
            ways.push(each.into_iter().map(|(from, _)| from).collect());
            fits.push(fit);
        }
        let mut at = (0..count).max_by(|a, b| sums[*a].total_cmp(&sums[*b])).unwrap_or(0);
        let mut path = Vec::new();
        for (way, fit) in ways.iter().zip(&fits).rev() {
            path.push(pitch(at as f32 + summit(fit, at)));
            at = way[at];
        }
        path.reverse();
        path
    }

    /// How the second of two notes on one string is reached, if that can be told.
    fn way(&self, from: &Note, pitch: i32, to: &Note) -> Option<Way> {
        let next = to.pitch.round() as i32;
        let apart = (next - pitch).abs();
        let seconds = start_of(to);
        let start = self.start(seconds)?;
        if apart == 0 {
            return start.is_soft(2.0, 1.1).then_some(Way::Same);
        }
        if apart > FARTHEST_SLIDE || !start.is_soft(3.0, 1.3) {
            return None;
        }
        let (low, high) = (pitch.min(next) as f32 - 0.6, pitch.max(next) as f32 + 0.6);
        let begin = (seconds - AROUND).max(start_of(from));
        let end = (seconds + AROUND).min(to.to as f32 * STEP);
        let path = self.follow(begin, end, low, high);
        let middle = ((seconds - begin) / STEP) as usize;
        let glide = glide(&path, pitch as f32, next as f32, middle)?;
        if apart <= FARTHEST_BEND && glide.is_bend(apart) {
            return Some(Way::Bend(next - pitch));
        }
        let is_slide = glide.seconds >= 0.04 && glide.jump < 1.2 && glide.back > -0.3;
        (apart >= 2 && is_slide && glide.is_held && start.level < 1.0).then_some(Way::Slide)
    }

    /// Whether the pitch swings around the note, or around where it is bent to.
    fn has_vibrato(&self, note: &Note, pitch: i32) -> bool {
        const LONG_ENOUGH: usize = 60;
        /// Half of the slowest wave, and the waves in steps.
        const REACH: usize = 20;
        const WAVES: std::ops::RangeInclusive<usize> = 25..=50;
        let begin = start_of(note) + 0.04;
        let path = self.follow(
            begin,
            note.to as f32 * STEP - 0.03,
            pitch as f32 - 1.0,
            pitch as f32 + 1.0,
        );
        if path.len() < LONG_ENOUGH + 2 * REACH {
            return false;
        }
        let swing: Vec<f32> = (REACH..path.len() - REACH)
            .map(|at| {
                let around = &path[at - REACH..=at + REACH];
                path[at] - around.iter().sum::<f32>() / around.len() as f32
            })
            .collect();
        let power = |part: &[f32]| part.iter().map(|x| x * x).sum::<f32>();
        let alike = |wave: usize| {
            let (early, late) = (&swing[..swing.len() - wave], &swing[wave..]);
            let both = early.iter().zip(late).map(|(a, b)| a * b).sum::<f32>();
            both / (power(early) * power(late)).sqrt().max(1e-9)
        };
        let width = (power(&swing) / swing.len() as f32).sqrt() * SQRT_2;
        let widest = swing.iter().fold(0.0f32, |widest, x| widest.max(x.abs()));
        let regular = WAVES.map(alike).fold(0.0, f32::max);
        (0.1..0.8).contains(&width) && widest < 2.5 * width && regular > 0.6
    }

    /// A bend that the finder heard as one note, from where the pitch is before to where it is
    /// after.
    fn bend_within(&self, note: &Note) -> Option<Bend> {
        /// It has to stay at both pitches for so many steps.
        const HELD: usize = 8;
        let pitch = note.pitch.round() as i32;
        let end = note.to as f32 * STEP;
        let path = self.follow(start_of(note), end, pitch as f32 - 0.6, pitch as f32 + 2.6);
        let is_at = |pitch: i32, part: &[f32]| part.iter().all(|x| (x - pitch as f32).abs() < 0.3);
        for steps in [2, 1] {
            let half = pitch as f32 + 0.5 * steps as f32;
            let rises = |x: &[f32]| x[0] < half && x[1] >= half;
            let Some(middle) = path.windows(2).position(rises) else { continue };
            let Some(glide) = glide(&path, pitch as f32, (pitch + steps) as f32, middle) else {
                continue;
            };
            let reach = (0.5 * glide.seconds / STEP) as usize + 4;
            let before = middle.checked_sub(reach + HELD).map(|at| &path[at..at + HELD]);
            let after = path.get(middle + reach..middle + reach + HELD);
            let is_held = before.is_some_and(|part| is_at(pitch, part))
                && after.is_some_and(|part| is_at(pitch + steps, part));
            if is_held && glide.is_bend(steps) {
                let tail = &path[path.len().saturating_sub(HELD + 4)..path.len() - 4];
                return Some(Bend { steps, released: is_at(pitch, tail) });
            }
        }
        None
    }
}

impl Glide {
    /// A bend is slow and even, where a slide goes from fret to fret.
    fn is_bend(&self, steps: i32) -> bool {
        let (seconds, steepest, jump) = match steps {
            1 => (0.025, 0.35, 0.15),
            _ => (0.04, 0.65, 0.22),
        };
        self.is_held
            && self.seconds >= seconds
            && self.steepest < steepest
            && self.jump < jump
            && self.back > -0.1
            && (steps == 1 || self.at_frets < 0.35)
    }
}

fn hertz(pitch: f32) -> f32 {
    440.0 * 2.0f32.powf((pitch - 69.0) / 12.0)
}

/// When a note starts, without how late the finder is.
fn start_of(note: &Note) -> f32 {
    (note.from as f32 * STEP - LATE as f32).max(0.0)
}

/// How well each pitch fits a spectrum, from the bins of their first overtones.
fn fit(heard: &[f32], bins: &[f32], weights: &[f32]) -> Vec<f32> {
    let loudest = peak(heard) * weights.len() as f32 + 1e-9;
    let strength = |bin: f32| {
        let at = bin as usize;
        let [low, high] = [at, at + 1].map(|at| heard.get(at).copied().unwrap_or(0.0));
        low + (bin - at as f32) * (high - low)
    };
    bins.iter()
        .map(|bin| {
            let each = weights.iter().zip(1..).map(|(weight, n)| weight * strength(bin * n as f32));
            each.sum::<f32>() / loudest
        })
        .collect()
}

/// How far beside a value the peak around it is.
fn summit(values: &[f32], at: usize) -> f32 {
    if at == 0 || at + 1 >= values.len() {
        return 0.0;
    }
    let (left, right) = (values[at - 1], values[at + 1]);
    let curve = left - 2.0 * values[at] + right;
    if curve < 0.0 { (0.5 * (left - right) / curve).clamp(-0.5, 0.5) } else { 0.0 }
}

/// What the path does between two pitches, where it goes from one to the other nearest to `middle`.
fn glide(path: &[f32], from: f32, to: f32, middle: usize) -> Option<Glide> {
    let whole = (to - from).abs();
    let way: Vec<f32> = path.iter().map(|x| (x - from) * (to - from).signum()).collect();
    let crossing = (1..way.len())
        .filter(|at| way[at - 1] < 0.5 * whole && way[*at] >= 0.5 * whole)
        .min_by_key(|at| at.abs_diff(middle))?;
    let first = (0..crossing).rev().find(|at| way[*at] <= CLOSE)?;
    let last = (crossing..way.len()).find(|at| way[*at] >= whole - CLOSE)?;
    let part = &way[first..=last];
    let between = &part[1..part.len() - 1];
    let most = |reach: usize| {
        let ahead = |at: usize| part[(at + reach).min(part.len() - 1)] - part[at];
        (0..part.len()).map(ahead).fold(0.0, f32::max)
    };
    let share = |part: &[f32], is_so: &dyn Fn(f32) -> bool| {
        part.iter().filter(|x| is_so(**x)).count() as f32 / part.len().max(1) as f32
    };
    let before = &way[first.saturating_sub(8)..=first];
    let after = &way[last..way.len().min(last + 9)];
    Some(Glide {
        seconds: between.len() as f32 * STEP,
        jump: most(1),
        steepest: most(3),
        back: part.windows(2).map(|x| x[1] - x[0]).fold(0.0, f32::min),
        at_frets: share(between, &|x| (x - x.round()).abs() < CLOSE),
        is_held: share(before, &|x| x.abs() < 0.3) > 0.7
            && share(after, &|x| (x - whole).abs() < 0.3) > 0.7,
    })
}

/// Marks how the notes are played, which have to be in order. What the finder heard as several
/// notes because the string was bent becomes one.
pub fn mark(sound: &[f32], rate: f32, notes: &[Note]) -> Vec<Note> {
    if notes.is_empty() {
        return Vec::new();
    }
    let ear = Ear::new(sound, rate);
    let is_alone = |at: usize| {
        let near = |other: &Note| other.from.abs_diff(notes[at].from) < TOGETHER;
        !(at > 0 && near(&notes[at - 1]) || notes.get(at + 1).is_some_and(near))
    };
    let mut marked = Vec::new();
    let mut at = 0;
    while at < notes.len() {
        let mut note = notes[at].clone();
        at += 1;
        if !is_alone(at - 1) {
            marked.push(note);
            continue;
        }
        let pitch = note.pitch.round() as i32;
        let mut bent = 0;
        let first = at - 1;
        let mut last = first;
        while at < notes.len() && is_alone(at) && notes[at].from <= notes[last].to + GAP {
            let next = &notes[at];
            let steps = note.technique.bend.map_or(0, |bend| bend.steps);
            let whole = Note { to: next.to.max(note.to), ..note.clone() };
            match ear.way(&notes[last], pitch + bent, next) {
                Some(Way::Bend(way)) if (0..=FARTHEST_BEND).contains(&(bent + way)) => {
                    // A release goes all the way back, and up again is another bend.
                    if way < 0 && bent + way != 0 || way > 0 && bent < steps {
                        break;
                    }
                    bent += way;
                    let released = bent < steps;
                    note.technique.bend = Some(Bend { steps: steps.max(bent), released });
                }
                Some(Way::Same) if steps > 0 || ear.has_vibrato(&whole, pitch) => {}
                Some(Way::Slide) if bent == 0 => {
                    note.technique.slide = Some(next.pitch.round() as i32);
                    break;
                }
                _ => break,
            }
            note.to = whole.to;
            last = at;
            at += 1;
        }
        if note.technique.bend.is_none() {
            note.technique.bend = ear.bend_within(&note);
        }
        let target = pitch + note.technique.bend.map_or(0, |bend| bend.steps);
        // Two strings together beat like one that swings.
        let sounds_along = |other: &Note| {
            other.from + BEATING < note.to
                && other.to > note.from + BEATING
                && !notes[first..=last].contains(other)
        };
        let is_single = !notes.iter().any(sounds_along);
        note.technique.vibrato = is_single
            && (ear.has_vibrato(&note, pitch)
                || target != pitch && ear.has_vibrato(&notes[last], target));
        marked.push(note);
    }
    marked
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    const RATE: f32 = 44_100.0;

    /// A plucked string for each pick, whose pitch goes on as `pitch` says from there.
    fn play(picks: &[f32], seconds: f32, pitch: impl Fn(f32) -> f32) -> Vec<f32> {
        let mut phase = 0.0;
        (0..(seconds * RATE) as usize)
            .map(|at| {
                let now = at as f32 / RATE;
                let Some(pick) = picks.iter().rev().find(|pick| **pick <= now) else { return 0.0 };
                let since = now - pick;
                phase += hertz(pitch(now)) / RATE;
                let string: f32 = (1..=6)
                    .map(|n| (TAU * phase * n as f32).sin() / n as f32 * (-since * n as f32).exp())
                    .sum();
                // The scrape of the pick.
                let noise = ((at * 7919 % 1000) as f32 / 500.0 - 1.0) * (-since * 400.0).exp();
                0.2 * string + 0.2 * noise
            })
            .collect()
    }

    fn note(from: f32, to: f32, pitch: f32) -> Note {
        Note::new(((from + LATE as f32) / STEP) as usize, (to / STEP) as usize, pitch)
    }

    /// Even, over so many seconds.
    fn rise(now: f32, from: f32, seconds: f32) -> f32 {
        let part = ((now - from) / seconds).clamp(0.0, 1.0);
        0.5 - 0.5 * (0.5 * TAU * part).cos()
    }

    fn techniques(sound: &[f32], notes: &[Note]) -> Vec<(f32, Technique)> {
        mark(sound, RATE, notes).iter().map(|note| (note.pitch, note.technique)).collect()
    }

    #[test]
    fn a_bend_is_one_note_and_may_be_released() {
        let bent = |released| Technique {
            bend: Some(Bend { steps: 2, released }),
            ..Technique::default()
        };
        let up = play(&[0.2], 1.4, |now| 64.0 + 2.0 * rise(now, 0.5, 0.15));
        let split = [note(0.2, 0.57, 64.0), note(0.58, 1.3, 66.0)];
        assert_eq!(techniques(&up, &split), [(64.0, bent(false))]);
        assert_eq!(techniques(&up, &[note(0.2, 1.3, 64.0)]), [(64.0, bent(false))]);

        let back = |now| 64.0 + 2.0 * (rise(now, 0.5, 0.15) - rise(now, 0.9, 0.15));
        let split = [note(0.2, 0.57, 64.0), note(0.58, 0.97, 66.0), note(0.98, 1.3, 64.0)];
        assert_eq!(techniques(&play(&[0.2], 1.4, back), &split), [(64.0, bent(true))]);
    }

    #[test]
    fn a_slide_leads_to_the_next_note_and_other_starts_do_not() {
        let notes = [note(0.2, 0.59, 64.0), note(0.6, 1.2, 66.0)];
        let first = Technique { slide: Some(66), ..Technique::default() };
        let slid = [(64.0, first), (66.0, Technique::default())];
        // From fret to fret.
        let slide = |now: f32| 64.0 + ((now - 0.55) / 0.06).ceil().clamp(0.0, 2.0);
        assert_eq!(techniques(&play(&[0.2], 1.3, slide), &notes), slid);

        let plain = notes.each_ref().map(|note| (note.pitch, Technique::default()));
        let at_once = |now: f32| if now < 0.6 { 64.0 } else { 66.0 };
        for picks in [&[0.2][..], &[0.2, 0.6]] {
            assert_eq!(techniques(&play(picks, 1.3, at_once), &notes), plain);
        }
    }

    #[test]
    fn vibrato_is_heard_and_a_steady_note_has_none() {
        let swing = |now: f32| 64.0 + 0.3 * (TAU * 5.5 * now).sin();
        let vibrato = Technique { vibrato: true, ..Technique::default() };
        let whole = [note(0.2, 1.4, 64.0)];
        assert_eq!(techniques(&play(&[0.2], 1.5, swing), &whole), [(64.0, vibrato)]);
        let split = [note(0.2, 0.7, 64.0), note(0.71, 1.4, 64.0)];
        assert_eq!(techniques(&play(&[0.2], 1.5, swing), &split), [(64.0, vibrato)]);
        let steady = techniques(&play(&[0.2], 1.5, |_| 64.0), &whole);
        assert_eq!(steady, [(64.0, Technique::default())]);
    }

    /// For each technique, how many notes it is written at, how many of those are right, and how
    /// many it should be written at. `EIGHTFOLD_TABS` is a folder as for `tab_accuracy`, with the
    /// end of each note and its techniques behind the fret. `EIGHTFOLD_FOUND` may be the folder
    /// that `tab_accuracy` wrote the notes to, which saves finding them again. `EIGHTFOLD_PART`
    /// such as `0/4` takes every fourth.
    #[test]
    #[ignore = "reads files"]
    fn technique_accuracy() {
        const NAMES: [&str; 3] = ["bend", "slide", "vibrato"];
        let folder = std::env::var("EIGHTFOLD_TABS").expect("a folder");
        let part = std::env::var("EIGHTFOLD_PART").unwrap_or("0/1".to_owned());
        let (part, parts) = part.split_once('/').unwrap();
        let is_text = |path: &std::path::PathBuf| path.extension().is_some_and(|x| x == "txt");
        let files = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
        let mut texts: Vec<_> = files.filter(is_text).collect();
        texts.sort();
        let mut counts = [[0; 3]; NAMES.len()];
        let texts = texts.iter().skip(part.parse().unwrap()).step_by(parts.parse().unwrap());
        for path in texts {
            let text = std::fs::read_to_string(path).unwrap();
            let labels: Vec<(f32, f32, f32, &str)> = text
                .lines()
                .skip(1)
                .map(|line| {
                    let words: Vec<&str> = line.split(' ').collect();
                    let number = |at: usize| words[at].parse().unwrap();
                    (number(0), number(4), number(1), words[5])
                })
                .collect();
            let sound = std::fs::read(path.with_extension("wav")).unwrap();
            let sound = crate::wav::read(&sound).unwrap();
            let rate = sound.sample_rate;
            let marked = if let Ok(folder) = std::env::var("EIGHTFOLD_FOUND") {
                let found = Path::new(&folder).join(path.file_name().unwrap());
                let found = std::fs::read_to_string(found).unwrap();
                let read = |line: &str| {
                    let words: Vec<f32> = line.split(' ').map(|x| x.parse().unwrap()).collect();
                    note(words[0] + 0.5 * STEP, words[2] + 0.5 * STEP, words[1])
                };
                let mono: Vec<f32> = sound.frames.iter().map(|x| 0.5 * (x[0] + x[1])).collect();
                mark(&mono, rate, &found.lines().map(read).collect::<Vec<_>>())
            } else {
                crate::takes::ear::find_notes(&sound.frames, rate)
            };
            let has = |label: &str, name: &str| label.split(',').any(|word| word == name);
            for (name, count) in NAMES.iter().zip(&mut counts) {
                count[2] += labels.iter().filter(|label| has(label.3, name)).count();
            }
            for (index, note) in marked.iter().enumerate() {
                let Technique { bend, vibrato, slide } = note.technique;
                let is_there = [bend.is_some(), slide.is_some(), vibrato];
                let (from, to) = (start_of(note), note.to as f32 * STEP);
                for at in (0..NAMES.len()).filter(|at| is_there[*at]) {
                    let is_right = labels.iter().any(|(start, end, pitch, label)| {
                        has(label, NAMES[at])
                            && (pitch - note.pitch).abs() < 3.0
                            && from < end + 0.05
                            && to > start - 0.05
                    });
                    counts[at][0] += 1;
                    counts[at][1] += usize::from(is_right);
                    let (name, file) = (NAMES[at], path.file_stem().unwrap().display());
                    let next = marked.get(index + 1).map_or(0.0, start_of);
                    let pitches = (note.pitch, slide.unwrap_or(0));
                    println!("{file} {from:.3} {to:.3} {pitches:?} {name} {next:.3} {is_right}");
                }
            }
        }
        for (name, [written, right, labelled]) in NAMES.iter().zip(counts) {
            println!("TOTAL {name}: {right} of {written} written are right, {labelled} labelled");
        }
    }
}
