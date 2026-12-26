//! Reads songs from Guitar Pro files, from version 3 to 8, for `reaper/Play Along.lua`. Places are
//! in quarters from the start of the song. Bars come as they are written: repeats aren't played out,
//! so that the bar numbers are those of the tab.

mod archive;
mod bytes;
mod gpif;
mod old;
mod service;
#[cfg(test)]
mod tests;
mod xml;

use std::path::Path;

/// Far more than any real song has. Broken files could ask for any amount.
const LARGEST_FILE: u64 = 64 << 20;
const MOST_BARS: usize = 10_000;
const MOST_TRACKS: usize = 256;
const MOST_NOTES: usize = 1_000_000;
const MOST_STRINGS: usize = 16;
/// Closer than this, in quarters, is the same place.
const SAME: f64 = 1e-4;
/// Grace notes are no longer than this, in quarters.
const GRACE: f64 = 0.125;

#[derive(Debug, Default)]
pub struct Song {
    pub title: String,
    pub artist: String,
    /// The first one is at 0.
    pub tempos: Vec<Tempo>,
    pub bars: Vec<Bar>,
    /// Names of parts of the song, from the bars where they start. Not read from versions 3 to 5.
    pub sections: Vec<Words>,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tempo {
    pub at: f64,
    /// Quarters per minute.
    pub bpm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub at: f64,
    pub count: u32,
    pub unit: u32,
}

impl Bar {
    pub fn length(&self) -> f64 {
        f64::from(self.count) * 4.0 / f64::from(self.unit)
    }

    pub fn end(&self) -> f64 {
        self.at + self.length()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    Guitar,
    Bass,
    Drums,
    #[default]
    Other,
}

/// Something written over the tab, at a place in quarters.
#[derive(Debug, Clone, PartialEq)]
pub struct Words {
    pub at: f64,
    pub text: String,
}

#[derive(Debug, Default)]
pub struct Track {
    pub name: String,
    pub kind: Kind,
    /// The MIDI program, from 0.
    pub program: i32,
    pub capo: i32,
    /// The open strings from the lowest, without the capo. Empty for drums and the like.
    pub strings: Vec<i32>,
    /// By start, and from the lowest string.
    pub notes: Vec<Note>,
    /// Such as chord names. Not read from versions 3 to 5.
    pub texts: Vec<Words>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub from: f64,
    pub to: f64,
    /// From 0.
    pub bar: usize,
    /// From 0, the highest.
    pub string: usize,
    /// From the capo.
    pub fret: i32,
    /// As it sounds, with the capo.
    pub pitch: i32,
    /// `Mark`s, as bits.
    pub marks: u16,
}

/// How a note is played, in the order of the bits.
#[derive(Clone, Copy, Debug)]
pub enum Mark {
    Bend,
    Slide,
    HammerPull,
    Vibrato,
    PalmMute,
    LetRing,
    Dead,
    /// Held on by a tie.
    Tied,
    /// Before or on the beat of another note, taking no time of its own in the bar.
    Grace,
    Staccato,
    Ghost,
    Harmonic,
    TremoloPicking,
    Trill,
}

pub const MARK_NAMES: [&str; 14] = [
    "bend",
    "slide",
    "hammer_pull",
    "vibrato",
    "palm_mute",
    "let_ring",
    "dead",
    "tied",
    "grace",
    "staccato",
    "ghost_note",
    "harmonic",
    "tremolo_picking",
    "trill",
];

impl Mark {
    pub fn bit(self) -> u16 {
        1 << self as u16
    }

    /// The bit, if so.
    fn when(self, so: bool) -> u16 {
        if so { self.bit() } else { 0 }
    }
}

impl Note {
    pub fn has(&self, mark: Mark) -> bool {
        self.marks & mark.bit() != 0
    }
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Guitar => "guitar",
            Self::Bass => "bass",
            Self::Drums => "drums",
            Self::Other => "other",
        }
    }

    /// What plays a MIDI program on these strings. Some tabs leave the program of a guitar at the
    /// piano, or tune a guitar's track like a bass.
    fn of(program: i32, strings: &[i32]) -> Self {
        let lowest = strings.iter().min().copied().unwrap_or(127);
        match program {
            _ if strings.is_empty() => Self::Other,
            32..=39 => Self::Bass,
            24..=31 if strings.len() <= 5 && lowest < 34 => Self::Bass,
            24..=31 => Self::Guitar,
            0 if strings.len() >= 6 => Self::Guitar,
            _ => Self::Other,
        }
    }
}

impl Song {
    /// Puts a bar after the others.
    fn add_bar(&mut self, count: u32, unit: u32) -> Result<(), String> {
        if self.bars.len() >= MOST_BARS || !(1..=128).contains(&count) || !(1..=64).contains(&unit)
        {
            return Err(format!("Bar {} has a time that makes no sense.", self.bars.len() + 1));
        }
        let at = self.bars.last().map_or(0.0, Bar::end);
        self.bars.push(Bar { at, count, unit });
        Ok(())
    }

    fn add_tempo(&mut self, at: f64, bpm: f64) {
        if (5.0..=1000.0).contains(&bpm) {
            self.tempos.push(Tempo { at, bpm });
        }
    }

    /// Sorts everything and leaves out what can't be played: tempos that change nothing, and what is
    /// written past the end of a bar.
    fn finish(mut self) -> Result<Self, String> {
        if self.bars.is_empty() || self.tracks.is_empty() {
            return Err("There is no music in this file.".to_owned());
        }
        self.tempos.sort_by(|a, b| a.at.total_cmp(&b.at));
        // Of several at the same place, the last one counts.
        let mut tempos: Vec<Tempo> = Vec::new();
        for tempo in std::mem::take(&mut self.tempos) {
            if tempos.last().is_some_and(|last| tempo.at - last.at < SAME) {
                tempos.pop();
            }
            if tempos.last().is_none_or(|last| last.bpm != tempo.bpm) {
                tempos.push(tempo);
            }
        }
        if tempos.is_empty() {
            tempos.push(Tempo { at: 0.0, bpm: 120.0 });
        }
        tempos[0].at = 0.0;
        self.tempos = tempos;
        for track in &mut self.tracks {
            let bars = &self.bars;
            track.notes.retain(|note| note.from < bars[note.bar].end() - SAME);
            track.notes.sort_by(|a, b| a.from.total_cmp(&b.from).then(b.string.cmp(&a.string)));
        }
        Ok(self)
    }
}

/// Puts the notes of a track together, voice by voice.
struct Writer {
    track: Track,
    /// The last note of each voice on each string, which a tie goes on with.
    last: Vec<[Option<usize>; MOST_STRINGS]>,
    /// Grace notes that wait for the beat they belong to, with their lengths.
    waiting: Vec<(f64, Vec<Note>)>,
}

impl Writer {
    fn new(track: Track) -> Self {
        Self { track, last: Vec::new(), waiting: Vec::new() }
    }

    /// The last note on a string, of the same voice if there is one, else of any.
    fn held(&self, voice: usize, string: usize) -> Option<usize> {
        let own = self.last.get(voice).and_then(|strings| *strings.get(string)?);
        own.or_else(|| self.last.iter().filter_map(|strings| *strings.get(string)?).max())
    }

    fn add(&mut self, voice: usize, note: Note) -> Result<(), String> {
        if self.track.notes.len() >= MOST_NOTES {
            return Err("This file has too many notes.".to_owned());
        }
        if note.string >= self.track.strings.len().min(MOST_STRINGS) {
            return Ok(());
        }
        if self.last.len() <= voice {
            self.last.resize(voice + 1, [None; MOST_STRINGS]);
        }
        if !note.has(Mark::Grace) {
            self.last[voice][note.string] = Some(self.track.notes.len());
        }
        self.track.notes.push(note);
        Ok(())
    }

    /// Holds the last note on a string until `to`. False if there is none.
    fn tie(&mut self, voice: usize, string: usize, to: f64, marks: u16) -> bool {
        let Some(index) = self.held(voice, string) else { return false };
        let note = &mut self.track.notes[index];
        note.to = note.to.max(to);
        note.marks |= marks | Mark::Tied.bit();
        true
    }

    /// Writes the notes of an earlier bar again.
    fn repeat(&mut self, bars: &[Bar], bar: usize, back: usize) -> Result<(), String> {
        let Some(before) = bar.checked_sub(back) else { return Ok(()) };
        let later = bars[bar].at - bars[before].at;
        // Bars come in order, so the notes of the earlier one are near the end.
        let notes = self.track.notes.iter().rev().take_while(|note| note.bar >= before);
        let mut notes: Vec<Note> = notes.filter(|note| note.bar == before).cloned().collect();
        notes.reverse();
        for note in notes {
            self.add(0, Note { from: note.from + later, to: note.to + later, bar, ..note })?;
        }
        Ok(())
    }

    /// The waiting grace notes end where their beat starts.
    fn place_graces(&mut self, voice: usize, beat: f64) -> Result<(), String> {
        let mut till = beat;
        for (length, notes) in std::mem::take(&mut self.waiting).into_iter().rev() {
            let from = (till - length).max(0.0);
            // There is no room before the first beat of the song.
            if from == till {
                break;
            }
            for note in notes {
                self.add(voice, Note { from, to: till, ..note })?;
            }
            till = from;
        }
        Ok(())
    }
}

/// Reads a file of any version, going by what is in it rather than by its name.
pub fn open(path: &Path) -> Result<Song, String> {
    let size =
        std::fs::metadata(path).map_err(|error| format!("Can't open the file: {error}"))?.len();
    if size > LARGEST_FILE {
        return Err("This file is too large for a tab.".to_owned());
    }
    let bytes = std::fs::read(path).map_err(|error| format!("Can't open the file: {error}"))?;
    parse(&bytes)
}

pub fn parse(bytes: &[u8]) -> Result<Song, String> {
    if bytes.is_empty() {
        return Err("This file is empty.".to_owned());
    }
    if bytes.starts_with(b"PK") {
        return gpif::parse(&archive::unzip(bytes, "score.gpif")?);
    }
    if bytes.starts_with(b"BCFZ") || bytes.starts_with(b"BCFS") {
        return gpif::parse(&archive::from_gpx(bytes, "score.gpif")?);
    }
    if bytes.starts_with(b"ptab") {
        return Err("Power Tab files can't be read, only Guitar Pro's.".to_owned());
    }
    old::parse(bytes)
}
