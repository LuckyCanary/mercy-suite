//! A phrase on the Tab page: its sound without effects, the notes in it, and what can be corrected
//! about them by hand. It can be kept as clips with their tab, which `tab_accuracy` in `ear.rs`
//! measures the finder with.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::tab::{self, LATE, Sheet, SheetNote};
use super::{Grid, Note, STEP};
use crate::wav;

/// Notes less sure than this are pointed out.
const DOUBT: f32 = 0.7;
/// Two of the same pitch this close together, in steps, are written as one.
const TWINS: usize = 12;
/// How long clips should be, in seconds.
const SHORTEST_CLIP: f64 = 5.0;
const LONGEST_CLIP: f64 = 20.0;
/// What is kept around the notes of a clip where nothing else sounds.
const AROUND: f64 = 0.5;
/// What is kept before a note in any case, for its pick.
const PICK: f64 = 0.05;
/// Notes that start this close together aren't cut apart.
const STRUM: f64 = 0.06;
const FADE_SECONDS: f32 = 0.005;

impl Note {
    pub fn is_doubtful(&self) -> bool {
        self.sure < DOUBT
    }

    fn start(&self) -> f64 {
        self.from as f64 * f64::from(STEP) - LATE
    }
}

/// A recording in mono, before any effect.
pub struct Sound {
    pub samples: Vec<f32>,
    pub rate: f32,
}

impl std::fmt::Debug for Sound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} samples at {} Hz", self.samples.len(), self.rate)
    }
}

/// From this step of the tab on, notes are so many steps later in the tab than in the recording.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub from: usize,
    pub by: i64,
}

/// The notes of a phrase, which can be written for any tuning.
#[derive(Clone, Debug)]
pub struct Phrase {
    /// In the order they start.
    pub notes: Vec<Note>,
    pub grid: Grid,
    pub sound: Arc<Sound>,
    /// Empty if the tab goes by the time of the recording.
    pub moves: Vec<Move>,
    /// The fret to play around, or none for wherever such notes are usually played.
    pub near: Option<i32>,
}

/// A part of the recording, in its seconds, and the notes in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub from: f64,
    pub to: f64,
    pub notes: Vec<SheetNote>,
}

/// A phrase with a change, and the note it was about.
pub type Changed = (Phrase, usize);

impl Phrase {
    pub fn sheet(&self, strings: &[i32]) -> Sheet {
        Sheet::new(&self.notes, &self.grid, strings, self.near)
    }

    pub fn music_xml(&self, strings: &[i32]) -> String {
        tab::music_xml_near(&self.notes, &self.grid, strings, self.near).0
    }

    /// Written for another part of the neck. Strings chosen by hand are free again, as they were
    /// chosen for the part before.
    pub fn moved_to(&self, near: Option<i32>) -> Self {
        let mut moved = Self { near, ..self.clone() };
        for note in &mut moved.notes {
            note.open = None;
        }
        moved
    }

    /// How much later a note of the tab is there than in the recording, in seconds.
    fn moved(&self, step: f64) -> f64 {
        let last = self.moves.iter().take_while(|moved| moved.from as f64 <= step).last();
        let by = last.or(self.moves.first()).map_or(0, |moved| moved.by);
        by as f64 * f64::from(STEP)
    }

    /// Where the pick of a note is in the recording, and where it stops sounding, in seconds.
    pub fn played(&self, note: usize) -> (f64, f64) {
        let note = &self.notes[note];
        let moved = self.moved(note.from as f64);
        ((note.start() - moved).max(0.0), note.to as f64 * f64::from(STEP) - moved)
    }

    /// The moment in the recording of a place in the tab.
    pub fn moment(&self, sheet: &Sheet, tick: i32) -> f64 {
        let seconds = sheet.seconds(&self.grid, tick);
        (seconds - self.moved(seconds / f64::from(STEP))).max(0.0)
    }

    /// The place in the tab of a moment in the recording.
    pub fn place(&self, sheet: &Sheet, seconds: f64) -> i32 {
        let moved = |moved: &Move| moved.by as f64 * f64::from(STEP);
        let starts = |x: &&Move| x.from as f64 * f64::from(STEP) - moved(x) <= seconds;
        let last = self.moves.iter().take_while(starts).last();
        let by = last.or(self.moves.first()).map_or(0.0, moved);
        sheet.tick(&self.grid, seconds + by)
    }

    /// With every note held on the string it is shown on, so that a change to one leaves the others
    /// where they are.
    fn held(&self, sheet: &Sheet, strings: &[i32]) -> Self {
        let mut held = self.clone();
        for SheetNote { note, place, .. } in &sheet.notes {
            held.notes[*note].open = place.map(|(string, _)| strings[string]);
        }
        held
    }

    /// Changes a note, or takes it away. Others of its pitch that were written as one with it go.
    fn change(
        &self,
        sheet: &Sheet,
        strings: &[i32],
        at: usize,
        change: impl FnOnce(Note) -> Option<Note>,
    ) -> Changed {
        let mut phrase = self.held(sheet, strings);
        let note = self.notes[at].clone();
        let is_twin = |index: usize, other: &Note| {
            index != at
                && other.target().round() == note.target().round()
                && other.from.abs_diff(note.from) < TWINS
                && sheet.notes.iter().all(|shown| shown.note != index)
        };
        let mut new = Vec::with_capacity(phrase.notes.len());
        let mut place = 0;
        let mut change = Some(change);
        for (index, other) in phrase.notes.into_iter().enumerate() {
            if index == at {
                place = new.len();
                new.extend(change.take().and_then(|change| change(other)));
            } else if !is_twin(index, &other) {
                new.push(other);
            }
        }
        phrase.notes = new;
        (phrase, place)
    }

    /// Puts a note on a string and a fret, if there is such a fret.
    pub fn put(
        &self,
        sheet: &Sheet,
        strings: &[i32],
        at: usize,
        (string, fret): (usize, i32),
    ) -> Option<Changed> {
        let open = *strings.get(string).filter(|_| (0..=tab::HIGHEST_FRET).contains(&fret))?;
        let put = |note: Note| {
            let new = Note::new(note.from, note.to, (open + fret) as f32);
            Some(Note { open: Some(open), ..new })
        };
        Some(self.change(sheet, strings, at, put))
    }

    /// Moves a note to the next string up or down that has its pitch and is free.
    pub fn change_string(
        &self,
        sheet: &Sheet,
        strings: &[i32],
        note: &SheetNote,
        is_up: bool,
    ) -> Option<Changed> {
        let (string, fret) = note.place?;
        let pitch = strings[string] + fret;
        let fits = |to: &usize| {
            let is_taken = sheet.at(note.from, *to).is_some();
            !is_taken && (0..=tab::HIGHEST_FRET).contains(&(pitch - strings[*to]))
        };
        let to = if is_up {
            (string + 1..strings.len()).find(fits)
        } else {
            (0..string).rev().find(fits)
        }?;
        self.put(sheet, strings, note.note, (to, pitch - strings[to]))
    }

    pub fn remove(&self, sheet: &Sheet, strings: &[i32], at: usize) -> Phrase {
        self.change(sheet, strings, at, |_| None).0
    }

    /// Takes a doubtful note for right.
    pub fn trust(&self, sheet: &Sheet, strings: &[i32], at: usize) -> Changed {
        self.change(sheet, strings, at, |note| Some(Note { sure: 1.0, ..note }))
    }

    /// Adds a note at a place of the grid. It is as early or late as the notes around it.
    pub fn add(
        &self,
        sheet: &Sheet,
        strings: &[i32],
        tick: i32,
        (string, fret): (usize, i32),
    ) -> Changed {
        let step = |seconds: f64| ((seconds + LATE) / f64::from(STEP)).round().max(0.0) as usize;
        let on_grid = sheet.seconds(&self.grid, tick);
        let off = |shown: &SheetNote| {
            self.notes[shown.note].start() - sheet.seconds(&self.grid, shown.from)
        };
        let before = sheet.notes.iter().rfind(|shown| shown.from < tick);
        let after = sheet.notes.iter().find(|shown| shown.from > tick);
        let around: Vec<f64> = before.into_iter().chain(after).map(off).collect();
        let late = around.iter().sum::<f64>() / around.len().max(1) as f64;
        let add = |from: usize, to: usize| {
            let mut phrase = self.held(sheet, strings);
            let place = phrase.notes.partition_point(|note| note.from <= from);
            let note = Note::new(from, to, (strings[string] + fret) as f32);
            phrase.notes.insert(place, Note { open: Some(strings[string]), ..note });
            (phrase, place)
        };
        // A note of a chord starts and ends with the others.
        if let Some(chord) = sheet.notes.iter().find(|shown| shown.from == tick) {
            let note = &self.notes[chord.note];
            return add(note.from, note.to);
        }
        let try_at = |seconds: f64| {
            let from = step(seconds);
            let beat = from + step(60.0 / self.grid.tempo);
            let to = after.map_or(beat, |next| beat.min(self.notes[next.note].from));
            add(from, to.max(from + 1))
        };
        let lands = |(phrase, note): &Changed| {
            let shown = phrase.sheet(strings);
            shown
                .notes
                .iter()
                .any(|x| x.note == *note && shown.seconds(&self.grid, x.from) == on_grid)
        };
        Some(try_at(on_grid + late)).filter(lands).unwrap_or_else(|| try_at(on_grid))
    }

    /// Cuts the recording into clips, in pauses where there are any.
    pub fn clips(&self, sheet: &Sheet) -> Vec<Clip> {
        let mut notes: Vec<(f64, f64, SheetNote)> = sheet
            .notes
            .iter()
            .map(|shown| {
                let (from, to) = self.played(shown.note);
                (from, to, *shown)
            })
            .collect();
        notes.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Until when the notes up to each one sound.
        let ends: Vec<f64> = notes
            .iter()
            .scan(0.0f64, |end, note| {
                *end = end.max(note.1);
                Some(*end)
            })
            .collect();
        // How bad it is to cut before a note. Pauses of over a second are good, ringing notes bad.
        let cut = |at: usize| {
            if at == 0 {
                return 0.0;
            }
            let pause = notes[at].0 - ends[at - 1];
            match pause {
                _ if notes[at].0 - notes[at - 1].0 < STRUM => f64::INFINITY,
                0.0.. => 0.25 / (0.25 + pause) - 0.2,
                _ => 1.0 + (-2.0 * pause).min(3.0),
            }
        };
        let length = |from: usize, to: usize| {
            let seconds = ends[to - 1] - notes[from].0;
            0.5 * (SHORTEST_CLIP - seconds).max(0.0) + (seconds - LONGEST_CLIP).max(0.0)
        };
        // The best way to cut up what is before each note, and where its last clip starts.
        let mut ways = vec![(0.0, 0)];
        for to in 1..=notes.len() {
            let costs = (0..to).map(|from| (ways[from].0 + cut(from) + length(from, to), from));
            ways.extend(costs.min_by(|a, b| a.0.total_cmp(&b.0)));
        }
        let mut clips = Vec::new();
        let mut to = notes.len();
        while to > 0 {
            let from = ways[to].1;
            let start = notes[from].0;
            let quiet = from.checked_sub(1).map_or(0.0, |last| ends[last]);
            let next = notes.get(to).map_or(f64::INFINITY, |next| next.0 - PICK);
            let length = self.sound.samples.len() as f64 / f64::from(self.sound.rate);
            clips.push(Clip {
                from: (start - AROUND).max(quiet).min(start - PICK).max(0.0),
                to: (ends[to - 1] + AROUND).min(next).min(length),
                notes: notes[from..to].iter().map(|note| note.2).collect(),
            });
            to = from;
        }
        clips.reverse();
        clips
    }

    /// Writes a clip into the folder: the sound without effects, and beside it a text with the open
    /// strings and then the start, pitch, string, fret and end of each note as it was played.
    pub fn save_clip(
        &self,
        folder: &Path,
        clip: &Clip,
        strings: &[i32],
    ) -> std::io::Result<PathBuf> {
        let opens: Vec<String> = strings.iter().map(i32::to_string).collect();
        let mut text = opens.join(" ") + "\n";
        for SheetNote { note, place, .. } in &clip.notes {
            let Some((string, fret)) = place else { continue };
            let (from, to) = self.played(*note);
            let from = from - clip.from;
            let to = (to.min(clip.to) - clip.from).max(from);
            let pitch = strings[*string] + fret;
            text += &format!("{from:.3} {pitch} {string} {fret} {to:.3}\n");
        }
        let Sound { samples, rate } = &*self.sound;
        let at = |seconds: f64| ((seconds * f64::from(*rate)) as usize).min(samples.len());
        let samples = &samples[at(clip.from)..at(clip.to)];
        let share = |index: usize| {
            let edge = (index + 1).min(samples.len() - index);
            (edge as f32 / (FADE_SECONDS * rate)).min(1.0)
        };
        let frames: Vec<_> = samples.iter().enumerate().map(|(i, x)| [share(i) * x; 2]).collect();
        std::fs::create_dir_all(folder)?;
        // What was heard in a clip is kept beside it as well, and must not be taken for this one's.
        let is_free = |path: &PathBuf| {
            ["wav", "txt", "heard"].iter().all(|kind| !path.with_extension(kind).exists())
        };
        let mut paths = (1..).map(|number| folder.join(format!("Clip {number}.wav")));
        let path = paths.find(is_free).expect("there is always another number");
        std::fs::write(&path, wav::write(*rate as u32, &frames))?;
        std::fs::write(path.with_extension("txt"), text)?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STRINGS: [i32; 6] = [40, 45, 50, 55, 59, 64];
    const RATE: f32 = 8_000.0;

    /// Quarters at 120 bpm: pitch, start and end in seconds.
    fn phrase(notes: &[(i32, f64, f64)]) -> Phrase {
        let step = |seconds: f64| (seconds / f64::from(STEP)).round() as usize;
        let note = |(pitch, from, to): &(i32, f64, f64)| {
            Note::new(step(from + LATE), step(*to), *pitch as f32)
        };
        let last = notes.last().map_or(0.0, |note| note.2);
        let samples = (0..((last + 1.0) * f64::from(RATE)) as usize).map(|i| i as f32).collect();
        Phrase {
            notes: notes.iter().map(note).collect(),
            grid: Grid::new(120.0, 0.0, 4, 4).unwrap(),
            sound: Arc::new(Sound { samples, rate: RATE }),
            near: None,
            moves: Vec::new(),
        }
    }

    fn quarters(pitches: &[i32]) -> Phrase {
        let note = |(at, pitch): (usize, &i32)| {
            let from = 0.5 * at as f64;
            (*pitch, from, from + 0.48)
        };
        phrase(&pitches.iter().enumerate().map(note).collect::<Vec<_>>())
    }

    fn places(phrase: &Phrase) -> Vec<(i32, usize, i32)> {
        let place = |note: &SheetNote| {
            let (string, fret) = note.place.unwrap();
            (note.from / 840, string, fret)
        };
        phrase.sheet(&STRINGS).notes.iter().map(place).collect()
    }

    #[test]
    fn a_corrected_note_stays_put_in_every_file_and_moves_no_other() {
        let first = quarters(&[45, 48, 50, 52]);
        let sheet = first.sheet(&STRINGS);
        let mut expected = places(&first);
        let (second, at) = first.put(&sheet, &STRINGS, 1, (0, 14)).unwrap();
        expected[1] = (1, 0, 14);
        assert_eq!((at, places(&second)), (1, expected.clone()));
        let xml = second.music_xml(&STRINGS);
        let written = "<technical><string>6</string><fret>14</fret></technical>";
        assert_eq!(xml.matches(written).count(), 1, "{xml}");
        let midi = tab::midi(&second.notes, &second.grid);
        assert!(midi.windows(3).any(|event| event == [0x90, 54, 96]));
        assert!(midi.windows(3).all(|event| event != [0x90, 48, 96]));
        assert!(second.put(&sheet, &STRINGS, 1, (0, 25)).is_none(), "there is no such fret");

        // Another tuning has no string that sounds like this one, so it finds another place.
        let lower = [38, 45, 50, 55, 59, 64];
        assert!(second.sheet(&lower).notes.iter().all(|note| note.place.is_some()));
    }

    #[test]
    fn a_note_goes_to_the_next_free_string_with_its_pitch() {
        let first = quarters(&[50]);
        let sheet = first.sheet(&STRINGS);
        let down = |phrase: &Phrase| {
            let sheet = phrase.sheet(&STRINGS);
            phrase.change_string(&sheet, &STRINGS, &sheet.notes[0], false).map(|x| x.0)
        };
        assert_eq!(places(&first), [(0, 1, 5)]);
        let (first, _) = first.change_string(&sheet, &STRINGS, &sheet.notes[0], true).unwrap();
        let sheet = first.sheet(&STRINGS);
        assert_eq!(places(&first), [(0, 2, 0)]);
        assert!(first.change_string(&sheet, &STRINGS, &sheet.notes[0], true).is_none());
        let second = down(&first).unwrap();
        assert_eq!(places(&second), [(0, 1, 5)]);
        let third = down(&second).unwrap();
        assert_eq!(places(&third), [(0, 0, 10)]);
        assert!(down(&third).is_none());

        // With a note on the string between, it goes past it.
        let (chord, _) = first.add(&sheet, &STRINGS, 0, (1, 2));
        let sheet = chord.sheet(&STRINGS);
        let top = sheet.notes.iter().find(|note| note.place == Some((2, 0))).unwrap();
        let (moved, _) = chord.change_string(&sheet, &STRINGS, top, false).unwrap();
        let mut found = places(&moved);
        found.sort_unstable();
        assert_eq!(found, [(0, 0, 10), (0, 1, 2)]);
    }

    #[test]
    fn a_deleted_note_takes_what_was_written_as_one_with_it() {
        let mut first = quarters(&[45, 48, 50]);
        first.notes.insert(2, Note { from: first.notes[1].from + 3, ..first.notes[1].clone() });
        let sheet = first.sheet(&STRINGS);
        assert_eq!(sheet.notes.len(), 3);
        let second = first.remove(&sheet, &STRINGS, 1);
        assert_eq!(second.notes.len(), 2);
        assert_eq!(second.sheet(&STRINGS).notes.len(), 2);
    }

    #[test]
    fn an_added_note_is_as_late_as_those_around_it_or_joins_the_chord() {
        // Played 20 ms late, with the third quarter missed.
        let first = phrase(&[(45, 0.02, 0.5), (48, 0.52, 1.0), (52, 1.52, 2.0)]);
        let sheet = first.sheet(&STRINGS);
        let (second, at) = first.add(&sheet, &STRINGS, 2 * 840, (2, 0));
        assert_eq!(at, 2);
        assert_eq!(places(&second)[2], (2, 2, 0));
        let (from, to) = second.played(at);
        assert!((from - 1.02).abs() < 0.004 && (to - 1.5).abs() < 0.05, "{from} {to}");

        let sheet = second.sheet(&STRINGS);
        let (third, at) = second.add(&sheet, &STRINGS, 840, (2, 5));
        assert_eq!(third.played(at), third.played(1));
        assert_eq!(third.sheet(&STRINGS).notes.iter().filter(|note| note.from == 840).count(), 2);
    }

    #[test]
    fn doubt_is_gone_once_a_note_is_taken_for_right_or_changed() {
        let mut first = quarters(&[45, 48]);
        first.notes.iter_mut().for_each(|note| note.sure = 0.3);
        let sheet = first.sheet(&STRINGS);
        let doubts =
            |phrase: &Phrase| phrase.notes.iter().map(Note::is_doubtful).collect::<Vec<_>>();
        assert_eq!(doubts(&first.trust(&sheet, &STRINGS, 0).0), [false, true]);
        assert_eq!(doubts(&first.put(&sheet, &STRINGS, 1, (1, 4)).unwrap().0), [true, false]);
    }

    /// Eighths from one second to another, with a pause in between.
    fn riffs(parts: &[(f64, f64)]) -> Phrase {
        let mut notes = Vec::new();
        for (from, to) in parts {
            let count = ((to - from) / 0.25).round() as i32;
            notes.extend((0..count).map(|i| {
                let at = from + 0.25 * f64::from(i);
                (45 + i % 5, at, at + 0.24)
            }));
        }
        phrase(&notes)
    }

    #[test]
    fn clips_are_cut_at_pauses_and_neither_short_nor_long() {
        let lengths = |parts: &[(f64, f64)]| {
            let phrase = riffs(parts);
            let sheet = phrase.sheet(&STRINGS);
            let clips = phrase.clips(&sheet);
            let count: usize = clips.iter().map(|clip| clip.notes.len()).sum();
            assert_eq!(count, sheet.notes.len(), "every note is in one clip");
            for pair in clips.windows(2) {
                assert!(pair[0].to <= pair[1].from + 1e-9);
            }
            clips
                .iter()
                .map(|x| ((x.from + 0.4).round() as i32, x.to.round() as i32))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            lengths(&[(1.0, 8.0), (11.0, 21.0), (23.0, 36.0)]),
            [(1, 8), (11, 21), (23, 36)]
        );
        // A short one goes with its neighbour.
        assert_eq!(lengths(&[(1.0, 8.0), (9.0, 11.0)]), [(1, 11)]);
        // Who never pauses is cut anyway.
        let long = lengths(&[(1.0, 51.0)]);
        assert!(long.len() >= 3 && long.iter().all(|(from, to)| (5..=21).contains(&(to - from))));
        assert!(lengths(&[]).is_empty());
    }

    #[test]
    fn a_clip_has_the_sound_and_the_times_as_they_were_played() {
        let folder = std::env::temp_dir().join(format!("mercy clips {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // Something else was heard in a clip that is gone.
        std::fs::write(folder.join("Clip 1.heard"), "").unwrap();
        let mut phrase = riffs(&[(1.0, 7.0), (10.03, 16.0)]);
        // The second riff is six seconds earlier in the tab than in the recording.
        let step = |seconds: f64| (seconds / f64::from(STEP)).round() as usize;
        for note in phrase.notes.iter_mut().filter(|note| note.from > step(9.0)) {
            note.from -= step(2.0);
            note.to -= step(2.0);
        }
        phrase.moves =
            vec![Move { from: 0, by: 0 }, Move { from: step(7.9), by: -(step(2.0) as i64) }];
        let sheet = phrase.sheet(&STRINGS);
        let clips = phrase.clips(&sheet);
        assert_eq!(clips.len(), 2);
        assert!((clips[1].from - 9.53).abs() < 0.01, "{}", clips[1].from);
        let tick = sheet.notes.iter().find(|x| x.note == clips[1].notes[0].note).unwrap().from;
        assert!((phrase.moment(&sheet, tick) - 10.0).abs() < 0.04);
        assert!((phrase.place(&sheet, 10.0) - tick).abs() < 60);

        let path = phrase.save_clip(&folder, &clips[1], &STRINGS).unwrap();
        assert_eq!(path.file_name().unwrap(), "Clip 2.wav");
        let sound = wav::read(&std::fs::read(&path).unwrap()).unwrap();
        // The samples say where they are from.
        assert!((sound.frames[4_000][0] - (9.53 * RATE + 4_000.0)).abs() < 50.0);
        let text = std::fs::read_to_string(path.with_extension("txt")).unwrap();
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some("40 45 50 55 59 64"));
        let first: Vec<f64> =
            lines.next().unwrap().split(' ').map(|x| x.parse().unwrap()).collect();
        assert!((first[0] - 0.5).abs() < 0.01 && first[4] > first[0] && first.len() == 5);
        assert_eq!(first[1], 45.0);
        assert_eq!(STRINGS[first[2] as usize] + first[3] as i32, 45);
        assert_eq!(lines.count() + 1, clips[1].notes.len());
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Writes the clips of the takes in `MERCY_AUDIO` into `target/clips`, with the tab that is
    /// found, and prints how they are cut.
    #[test]
    #[ignore = "writes files"]
    fn clips_report() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/clips");
        for path in std::env::var("MERCY_AUDIO").expect("WAV files").split(';') {
            let phrase = crate::takes::jam::find_notes(Path::new(path), None).unwrap();
            let sheet = phrase.sheet(&STRINGS);
            let doubts = phrase.notes.iter().filter(|note| note.is_doubtful()).count();
            println!("{path}: {} notes, {doubts} doubtful", sheet.notes.len());
            for clip in phrase.clips(&sheet) {
                let path = phrase.save_clip(&folder, &clip, &STRINGS).unwrap();
                let name = path.file_stem().unwrap().display();
                println!("{name}: {:.1} to {:.1}, {} notes", clip.from, clip.to, clip.notes.len());
            }
        }
    }
}
