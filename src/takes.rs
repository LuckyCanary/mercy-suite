//! Moves single notes of a recorded take: the engine of a note editor, tried out before it gets a
//! plugin. Unlike the effects it knows the whole take, so it can be sure of each note.

use crate::dsp::tests::sung_pitch;
use crate::dsp::{Frame, PitchKind, PitchSettings, Shifting, Voice};

/// The pitch is known this often, in seconds.
const STEP: f32 = 0.005;
/// Further from the note than this for so long, in semitones and steps, it is another one.
const NEXT_NOTE: f32 = 0.7;
const NEXT_STEPS: usize = 8;
/// Shorter ones, in steps, are no notes, and shorter gaps don't end one.
const SHORTEST: usize = 12;
const GAP: usize = 6;
/// Drift is what is left of the pitch over this many steps, about two waves of vibrato.
const DRIFT_STEPS: usize = 70;
/// The shifter glides to where it is told, so it is told this much sooner, in seconds.
const AHEAD: f32 = 0.012;

/// A note, from one step to another, and its pitch as a MIDI note with cents.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub from: usize,
    pub to: usize,
    pub pitch: f32,
}

/// What to do with a note.
#[derive(Clone, Copy)]
pub struct Edit {
    /// In semitones.
    pub shift: f32,
    /// How much is left of how it wanders, and of its vibrato. 1 leaves them alone.
    pub drift: f32,
    pub vibrato: f32,
}

pub struct Take {
    /// At each step, as a MIDI note.
    pub curve: Vec<Option<f32>>,
    pub notes: Vec<Note>,
}

fn median(mut values: Vec<f32>) -> f32 {
    values.sort_by(f32::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(0.0)
}

impl Take {
    pub fn listen(sound: &[f32], rate: f32) -> Self {
        let curve: Vec<Option<f32>> = sung_pitch(sound, rate)
            .into_iter()
            .map(|found| found.map(|(period, _)| 69.0 + 12.0 * (rate / period / 440.0).log2()))
            .collect();
        let mut notes = Vec::new();
        let mut start = None;
        // Since when another pitch is heard, or none.
        let (mut other, mut silent) = (0, 0);
        let mut heard: Vec<f32> = Vec::new();
        let mut end = |from: usize, to: usize, heard: &mut Vec<f32>| {
            if to - from >= SHORTEST {
                notes.push(Note { from, to, pitch: median(heard.clone()) });
            }
            heard.clear();
        };
        for (step, pitch) in curve.iter().enumerate() {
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
                    heard.extend(curve[from_here..=step].iter().flatten());
                    (start, other) = (Some(from_here), 0);
                }
            } else {
                other = 0;
                heard.push(*pitch);
            }
        }
        if let Some(from) = start {
            end(from, curve.len() - silent, &mut heard);
        }
        Self { curve, notes }
    }

    /// How far each step has to move for the edits, one per note.
    fn moves(&self, edits: &[Edit]) -> Vec<f32> {
        let mut moves = vec![0.0; self.curve.len()];
        for (note, edit) in self.notes.iter().zip(edits) {
            let mut last = note.pitch;
            let steps: Vec<f32> = self.curve[note.from..note.to]
                .iter()
                .map(|pitch| {
                    // A slide into the next note isn't vibrato.
                    last = pitch.filter(|pitch| (pitch - note.pitch).abs() < 1.5).unwrap_or(last);
                    last
                })
                .collect();
            for (index, pitch) in steps.iter().enumerate() {
                // As far to either side, or the ends would lean.
                let reach = (DRIFT_STEPS / 2).min(index).min(steps.len() - 1 - index);
                let around = &steps[index - reach..=index + reach];
                let slow = around.iter().sum::<f32>() / around.len() as f32;
                moves[note.from + index] = edit.shift
                    - (1.0 - edit.drift) * (slow - note.pitch)
                    - (1.0 - edit.vibrato) * (pitch - slow);
            }
        }
        moves
    }

    pub fn render(&self, sound: &[f32], rate: f32, edits: &[Edit]) -> Vec<f32> {
        let moves = self.moves(edits);
        let mut shifter = crate::dsp::tests::pitch_shifter(rate);
        let at = |sample: usize| {
            let step = (sample as f32 / rate + AHEAD) / STEP;
            let (index, t) = (step as usize, step.fract());
            let get = |index: usize| moves.get(index).copied().unwrap_or(0.0);
            get(index) + t * (get(index + 1) - get(index))
        };
        let mut output = Vec::with_capacity(sound.len());
        for (index, block) in sound.chunks(32).enumerate() {
            let mut frames: Vec<Frame> = block.iter().map(|x| [*x; 2]).collect();
            let voice = Voice { semitones: at(32 * index), level: 1.0, pan: 0.0 };
            let silent = Voice { semitones: 0.0, level: 0.0, pan: 0.0 };
            let settings = PitchSettings {
                kind: PitchKind::Shift,
                octaves: Default::default(),
                shifting: Shifting::Mono,
                voices: [voice, silent, silent],
                scale: None,
                loose: 0.0,
                mix: 1.0,
            };
            shifter(&settings, &mut frames);
            output.extend(frames.iter().map(|frame| frame[0]));
        }
        output
    }
}

mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;
    const KEPT: Edit = Edit { shift: 0.0, drift: 1.0, vibrato: 1.0 };

    /// Sings a pitch over time, or nothing.
    fn sing(seconds: f32, pitch: impl Fn(f32) -> Option<f32>) -> Vec<f32> {
        let (mut phase, mut level) = (0.0f64, 0.0f32);
        let mut last = 60.0;
        (0..(seconds * RATE) as usize)
            .map(|i| {
                let now = pitch(i as f32 / RATE);
                last = now.unwrap_or(last);
                let wanted = if now.is_some() { 0.2 } else { 0.0 };
                level += (wanted - level) * 0.002;
                phase += f64::from(440.0 * ((last - 69.0) / 12.0).exp2() / RATE);
                let wave = |h: f64| (std::f64::consts::TAU * (h * phase).fract()).sin() / h;
                level * (1..=8).map(|h| wave(f64::from(h))).sum::<f64>() as f32
            })
            .collect()
    }

    /// The pitches of a stretch of a take, in seconds.
    fn pitches(take: &Take, from: f32, to: f32) -> Vec<f32> {
        let range = (from / STEP) as usize..(to / STEP) as usize;
        take.curve[range].iter().flatten().copied().collect()
    }

    fn spread(values: &[f32]) -> f32 {
        let mean = values.iter().sum::<f32>() / values.len() as f32;
        (values.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / values.len() as f32).sqrt()
    }

    #[test]
    fn it_finds_the_notes_and_moves_one_alone() {
        // Two joined, a pause, and one with a wide vibrato.
        let sound = sing(3.2, |t| match t {
            t if t < 0.1 => None,
            t if t < 0.8 => Some(55.0),
            t if t < 1.5 => Some(58.0),
            t if t < 1.8 => None,
            t if t < 3.0 => Some(62.0 + 0.5 * (std::f32::consts::TAU * 5.5 * t).sin()),
            _ => None,
        });
        let take = Take::listen(&sound, RATE);
        let found: Vec<f32> = take.notes.iter().map(|note| note.pitch.round()).collect();
        assert_eq!(found, [55.0, 58.0, 62.0], "{:?}", take.notes);
        for (note, (from, to)) in take.notes.iter().zip([(0.1, 0.8), (0.8, 1.5), (1.8, 3.0)]) {
            assert!((note.from as f32 * STEP - from).abs() < 0.05, "{note:?}");
            assert!((note.to as f32 * STEP - to).abs() < 0.05, "{note:?}");
        }
        let edits = [KEPT, Edit { shift: 2.0, ..KEPT }, KEPT];
        let moved = Take::listen(&take.render(&sound, RATE, &edits), RATE);
        for ((from, to), expected) in
            [(0.2, 0.7), (0.95, 1.4), (2.0, 2.8)].into_iter().zip([55.0, 60.0, 62.0])
        {
            let pitch = median(pitches(&moved, from, to));
            assert!((pitch - expected).abs() < 0.12, "{pitch} instead of {expected}");
        }
    }

    #[test]
    fn it_calms_vibrato_and_drift_each_by_itself() {
        let vibrato = |t: f32| 0.4 * (std::f32::consts::TAU * 5.5 * t).sin();
        let drift = |t: f32| 0.35 * (2.0 * (t - 1.5) / 3.0);
        let sound = sing(3.0, |t| Some(57.0 + vibrato(t) + drift(t)));
        let take = Take::listen(&sound, RATE);
        assert_eq!(take.notes.len(), 1);
        let after = |drift: f32, vibrato: f32| {
            let output = take.render(&sound, RATE, &[Edit { shift: 0.0, drift, vibrato }]);
            let heard = pitches(&Take::listen(&output, RATE), 0.4, 2.6);
            // Half a second apart nothing but drift is left on average.
            let share = heard.len() / 4;
            let mean = |part: &[f32]| part.iter().sum::<f32>() / part.len() as f32;
            let (start, end) = (mean(&heard[..share]), mean(&heard[3 * share..]));
            let steady: Vec<f32> = heard
                .iter()
                .enumerate()
                .map(|(i, x)| x - (start + (end - start) * (i as f32 / heard.len() as f32)))
                .collect();
            (end - start, spread(&steady))
        };
        let (wander, shake) = after(1.0, 1.0);
        assert!(wander > 0.3 && shake > 0.22, "as sung: {wander}, {shake}");
        let (wander, shake) = after(1.0, 0.0);
        assert!(wander > 0.3 && shake < 0.08, "without vibrato: {wander}, {shake}");
        let (wander, shake) = after(0.0, 1.0);
        assert!(wander.abs() < 0.08 && shake > 0.22, "without drift: {wander}, {shake}");
    }

    /// Prints the notes of the takes in `EIGHTFOLD_AUDIO`, and renders each into
    /// `EIGHTFOLD_RENDER` in tune and with every other note up two semitones.
    #[test]
    #[ignore = "prints numbers"]
    fn takes_report() {
        let paths = std::env::var("EIGHTFOLD_AUDIO").expect("EIGHTFOLD_AUDIO lists WAV files");
        let folder = std::env::var("EIGHTFOLD_RENDER").expect("EIGHTFOLD_RENDER names a folder");
        for path in paths.split(';') {
            let file = crate::wav::read(&std::fs::read(path).unwrap()).unwrap();
            let rate = file.sample_rate;
            let sound: Vec<f32> = file.frames.iter().map(|x| 0.5 * (x[0] + x[1])).collect();
            let take = Take::listen(&sound, rate);
            let names: Vec<_> = take
                .notes
                .iter()
                .map(|n| format!("{:.1}({:.1}s)", n.pitch, (n.to - n.from) as f32 * STEP))
                .collect();
            println!("{path}: {} notes: {}", names.len(), names.join(" "));
            let tuned = |note: &Note| Edit {
                shift: note.pitch.round() - note.pitch,
                drift: 0.2,
                vibrato: 1.0,
            };
            let tuned: Vec<Edit> = take.notes.iter().map(tuned).collect();
            let moved: Vec<Edit> = tuned
                .iter()
                .enumerate()
                .map(|(i, edit)| Edit { shift: edit.shift + 2.0 * (i % 2) as f32, ..*edit })
                .collect();
            let stem = std::path::Path::new(path).file_stem().unwrap().to_str().unwrap();
            for (name, edits) in [("in tune", tuned), ("every other up 2", moved)] {
                let output = take.render(&sound, rate, &edits);
                let off = |sound: &[f32]| {
                    let notes = Take::listen(sound, rate).notes;
                    median(
                        notes.iter().map(|n| 100.0 * (n.pitch - n.pitch.round()).abs()).collect(),
                    )
                };
                println!("  {name}: {:.0} cents off, was {:.0}", off(&output), off(&sound));
                let frames: Vec<Frame> = output.iter().map(|x| [*x; 2]).collect();
                let wav = crate::wav::write(rate as u32, &frames);
                std::fs::write(format!("{folder}/{stem} {name}.wav"), wav).unwrap();
            }
        }
    }
}
