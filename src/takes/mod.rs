//! A plugin of its own that moves single notes of a recorded take. It records what the track plays,
//! and from then on plays the take with the changed notes in its place.

mod control;
pub mod ear;
mod guitar;
mod hand;
pub mod jam;
mod matrix;
pub mod phrase;
mod plugin;
mod service;
mod shift;
pub mod tab;
pub mod tabber;
mod technique;
#[cfg(test)]
mod tests;

pub use control::{LONGEST_SECONDS, Stage, TakeControl, View};
pub use plugin::{EDITS, MercyNotes, TakeParams};
pub use service::answer;
pub use tab::Grid;

use crate::dsp::{Frame, sung_pitch};
use shift::Move;
use technique::Technique;

/// Quiet takes are listened to as if they peaked here, but raised no further than this.
const PEAK: f32 = 0.5;
const MOST_GAIN: f32 = 100.0;
/// The pitch is known this often, in seconds.
pub const STEP: f32 = 0.005;
/// A little below the low E of a bass.
const LOWEST_HZ: f32 = 38.0;
/// Further from the note than this for so long, in semitones and steps, it is another one.
const NEXT_NOTE: f32 = 0.7;
const NEXT_STEPS: usize = 8;
/// Shorter ones, in steps, are no notes, and shorter gaps don't end one.
const SHORTEST: usize = 12;
const GAP: usize = 6;
/// Drift is what is left of the pitch over this many steps, about two waves of vibrato.
const DRIFT_STEPS: usize = 70;
/// The pitch is only sure a little after a note starts and until it gets faint. Up to this many
/// steps before and after belong to it as well.
const ATTACK_STEPS: usize = 12;
const RELEASE_STEPS: usize = 40;

/// A note, from one step to another, and what to do with it.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub from: usize,
    pub to: usize,
    /// As it was played, as a MIDI note with cents.
    pub pitch: f32,
    /// In semitones.
    pub shift: f32,
    /// How much is left of how it wanders, and of its vibrato. 1 leaves them alone.
    pub drift: f32,
    pub vibrato: f32,
    /// How sure the finder is that it was played, from 0 to 1.
    pub sure: f32,
    /// The string it was put on by hand, as the note that string has when open.
    pub open: Option<i32>,
    /// How it is played, for the tab.
    technique: Technique,
}

impl Note {
    fn new(from: usize, to: usize, pitch: f32) -> Self {
        Self {
            from,
            to,
            pitch,
            shift: 0.0,
            drift: 1.0,
            vibrato: 1.0,
            sure: 1.0,
            open: None,
            technique: Technique::default(),
        }
    }

    pub fn is_changed(&self) -> bool {
        (self.shift, self.drift, self.vibrato) != (0.0, 1.0, 1.0)
    }

    /// Where it ends up.
    pub fn target(&self) -> f32 {
        self.pitch + self.shift
    }

    pub fn reset(&mut self) {
        (self.shift, self.drift, self.vibrato) = (0.0, 1.0, 1.0);
    }

    /// Moves it to the nearest semitone from where it is.
    pub fn tune(&mut self) {
        self.shift = self.target().round() - self.pitch;
    }
}

fn median(mut values: Vec<f32>) -> f32 {
    values.sort_by(f32::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(0.0)
}

/// A recording and its pitch at each step, as a MIDI note.
pub struct Take {
    pub rate: f32,
    pub sound: Vec<Frame>,
    pub curve: Vec<Option<f32>>,
}

/// A stretch of a take that sounds different now, from this sample on.
pub struct Patch {
    pub from: usize,
    pub frames: Vec<Frame>,
}

impl Take {
    pub fn new(sound: Vec<Frame>, rate: f32) -> Self {
        let mut mono: Vec<f32> = sound.iter().map(|x| 0.5 * (x[0] + x[1])).collect();
        let peak = mono.iter().fold(0.0f32, |peak, x| peak.max(x.abs()));
        let gain = (PEAK / peak.max(1e-9)).clamp(1.0, MOST_GAIN);
        mono.iter_mut().for_each(|sample| *sample *= gain);
        let curve = sung_pitch(&mono, rate, LOWEST_HZ)
            .into_iter()
            .map(|found| found.map(|(period, _)| 69.0 + 12.0 * (rate / period / 440.0).log2()))
            .collect();
        Self { rate, sound, curve }
    }

    pub fn seconds(&self) -> f32 {
        self.sound.len() as f32 / self.rate
    }

    pub fn find_notes(&self) -> Vec<Note> {
        let mut notes = Vec::new();
        let mut start = None;
        // Since when another pitch is heard, or none.
        let (mut other, mut silent) = (0, 0);
        let mut heard: Vec<f32> = Vec::new();
        let mut end = |from: usize, to: usize, heard: &mut Vec<f32>| {
            if to - from >= SHORTEST {
                notes.push(Note::new(from, to, median(heard.clone())));
            }
            heard.clear();
        };
        for (step, pitch) in self.curve.iter().enumerate() {
            let Some(from) = start else {
                if let Some(pitch) = pitch {
                    (start, other, silent) = (Some(step), 0, 0);
                    heard.push(*pitch);
                }
                continue;
            };
            let Some(pitch) = pitch else {
                silent += 1;
                if silent > GAP {
                    end(from, step + 1 - silent, &mut heard);
                    start = None;
                }
                continue;
            };
            silent = 0;
            // Against the latest part of the note, as singers wander.
            let recent = heard[heard.len().saturating_sub(DRIFT_STEPS)..].to_vec();
            if (pitch - median(recent)).abs() > NEXT_NOTE {
                other += 1;
                if other >= NEXT_STEPS {
                    let from_here = step + 1 - other;
                    end(from, from_here, &mut heard);
                    heard.extend(self.curve[from_here..=step].iter().flatten());
                    (start, other) = (Some(from_here), 0);
                }
            } else {
                other = 0;
                heard.push(*pitch);
            }
        }
        if let Some(from) = start {
            end(from, self.curve.len() - silent, &mut heard);
        }
        notes
    }

    /// The pitch of a note at each of its steps as it was played, and as it will be.
    pub fn bend(&self, note: &Note) -> Vec<(f32, f32)> {
        let mut last = note.pitch;
        let steps: Vec<f32> = self.curve[note.from..note.to]
            .iter()
            .map(|pitch| {
                // A slide into the next note isn't vibrato.
                last = pitch.filter(|pitch| (pitch - note.pitch).abs() < 1.5).unwrap_or(last);
                last
            })
            .collect();
        let bend = |(index, pitch): (usize, &f32)| {
            // As far to either side, or the ends would lean.
            let reach = (DRIFT_STEPS / 2).min(index).min(steps.len() - 1 - index);
            let around = &steps[index - reach..=index + reach];
            let slow = around.iter().sum::<f32>() / around.len() as f32;
            let wander = note.drift * (slow - note.pitch);
            (*pitch, note.target() + wander + note.vibrato * (pitch - slow))
        };
        steps.iter().enumerate().map(bend).collect()
    }

    /// Whether the note lies within the take, in case the file is another one now.
    pub fn holds(&self, note: &Note) -> bool {
        note.from < note.to && note.to <= self.curve.len()
    }

    /// What sounds different with these notes, which are in order. Everything else stays exactly as
    /// it was recorded.
    pub fn render(&self, notes: &[Note]) -> Vec<Patch> {
        let mut moves: Vec<Option<Move>> = vec![None; self.curve.len()];
        for (index, note) in notes.iter().enumerate() {
            if !note.is_changed() || !self.holds(note) {
                continue;
            }
            let bend = self.bend(note);
            let before = index.checked_sub(1).map_or(0, |index| notes[index].to);
            let after = notes.get(index + 1).map_or(moves.len(), |next| next.from);
            let from = note.from.saturating_sub(ATTACK_STEPS).max(before.min(note.from));
            let to = (note.to + RELEASE_STEPS).min(after.max(note.to)).min(moves.len());
            for (step, entry) in moves.iter_mut().enumerate().take(to).skip(from) {
                let inside = step.clamp(note.from, note.to - 1) - note.from;
                let (pitch, target) = bend[inside];
                *entry = Some(Move { pitch, semitones: target - pitch });
            }
        }
        shift::patches(&self.sound, self.rate, &moves)
    }
}
