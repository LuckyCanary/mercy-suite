//! Versions 3 to 5: one long row of numbers and texts, where each version adds some. What isn't
//! needed has to be read as well, to find what comes after it.

use super::bytes::Bytes;
use super::{GRACE, Kind, MOST_BARS, MOST_TRACKS, Mark, Note, Song, Track, Writer};

type Done = Result<(), String>;

#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Version {
    Three,
    Four,
    Five,
    FiveTen,
}

impl Version {
    fn of(name: &str) -> Result<Self, String> {
        let number = name.strip_prefix("FICHIER GUITAR PRO ");
        match number.map(|rest| rest.trim_start_matches(['v', 'L'])) {
            Some("5.00") => Ok(Self::Five),
            Some(number) if number.starts_with('3') => Ok(Self::Three),
            Some(number) if number.starts_with('4') => Ok(Self::Four),
            Some(number) if number.starts_with('5') => Ok(Self::FiveTen),
            Some(number) => Err(format!("Guitar Pro {number} files can't be read, only 3 to 8.")),
            None => Err("This isn't a Guitar Pro file.".to_owned()),
        }
    }
}

struct Reader<'a> {
    bytes: Bytes<'a>,
    version: Version,
}

pub fn parse(bytes: &[u8]) -> Result<Song, String> {
    let mut bytes = Bytes::new(bytes);
    let name = bytes.short_text(30).unwrap_or_default();
    Reader { version: Version::of(&name)?, bytes }.song()
}

impl Reader<'_> {
    fn is_five(&self) -> bool {
        self.version >= Version::Five
    }

    fn song(mut self) -> Result<Song, String> {
        let mut song = Song::default();
        for text in 0..if self.is_five() { 9 } else { 8 } {
            let found = self.bytes.text()?;
            match text {
                0 => song.title = found,
                2 => song.artist = found,
                _ => {}
            }
        }
        for _ in 0..self.bytes.count(10_000)? {
            self.bytes.text()?;
        }
        if !self.is_five() {
            // Triplet feel.
            self.bytes.skip(1)?;
        }
        if self.version >= Version::Four {
            self.skip_lyrics()?;
        }
        if self.is_five() {
            self.skip_page_setup()?;
        }
        let tempo = f64::from(self.bytes.i32()?);
        song.add_tempo(0.0, tempo);
        // Whether the tempo is hidden, the key and the octave.
        self.bytes.skip(match self.version {
            Version::Three => 4,
            Version::Four | Version::Five => 5,
            Version::FiveTen => 6,
        })?;
        let mut programs = [0; 64];
        for program in &mut programs {
            *program = self.bytes.i32()?;
            self.bytes.skip(8)?;
        }
        if self.is_five() {
            // Segno, coda and the like, and the reverb.
            self.bytes.skip(19 * 2 + 4)?;
        }
        let (bars, tracks) = (self.bytes.count(MOST_BARS)?, self.bytes.count(MOST_TRACKS)?);
        self.bars(&mut song, bars)?;
        let mut writers = Vec::new();
        for index in 0..tracks {
            writers.push(Writer::new(self.track(index, &programs)?));
        }
        self.bytes.skip(match self.version {
            Version::Three | Version::Four => 0,
            Version::Five => 2,
            Version::FiveTen => 1,
        })?;
        for bar in 0..bars {
            for writer in &mut writers {
                self.bar(&mut song, writer, bar)?;
            }
        }
        song.tracks = writers.into_iter().map(|writer| writer.track).collect();
        song.finish()
    }

    fn skip_lyrics(&mut self) -> Done {
        self.bytes.skip(4)?;
        for _ in 0..5 {
            self.bytes.skip(4)?;
            self.bytes.skip_long_text()?;
        }
        Ok(())
    }

    fn skip_page_setup(&mut self) -> Done {
        // Before the size of the page, 5.10 has the loudness and the equalizer of it all.
        self.bytes.skip(if self.version == Version::FiveTen { 19 + 30 } else { 30 })?;
        // Ten lines for the page, and the name of the tempo.
        for _ in 0..11 {
            self.bytes.text()?;
        }
        Ok(())
    }

    fn bars(&mut self, song: &mut Song, bars: usize) -> Done {
        let (mut count, mut unit) = (4, 4);
        for index in 0..bars {
            if self.is_five() && index > 0 {
                self.bytes.skip(1)?;
            }
            let flags = self.bytes.u8()?;
            let has = |bit: u8| flags & bit != 0;
            if has(0x01) {
                count = u32::from(self.bytes.u8()?);
            }
            if has(0x02) {
                unit = u32::from(self.bytes.u8()?);
            }
            // How often it is repeated, and which ending it is.
            self.bytes.skip(usize::from(has(0x08)))?;
            if !self.is_five() {
                self.bytes.skip(usize::from(has(0x10)))?;
            }
            if has(0x20) {
                self.bytes.text()?;
                self.bytes.skip(4)?;
            }
            if self.is_five() {
                self.bytes.skip(usize::from(has(0x10)))?;
            }
            // The key.
            self.bytes.skip(if has(0x40) { 2 } else { 0 })?;
            if self.is_five() {
                let beams = if has(0x01) || has(0x02) { 4 } else { 0 };
                // Triplet feel comes last.
                self.bytes.skip(beams + usize::from(!has(0x10)) + 1)?;
            }
            song.add_bar(count, unit)?;
        }
        Ok(())
    }

    fn track(&mut self, index: usize, programs: &[i32; 64]) -> Result<Track, String> {
        if self.version == Version::Five || self.version == Version::FiveTen && index == 0 {
            self.bytes.skip(1)?;
        }
        let flags = self.bytes.u8()?;
        let name = self.bytes.short_text(40)?.trim().to_owned();
        let count = self.bytes.count(7)?;
        let mut strings = Vec::new();
        for string in 0..7 {
            let open = self.bytes.i32()?;
            if string < count {
                strings.insert(0, open.clamp(0, 127));
            }
        }
        let (port, channel) = (self.bytes.i32()?, self.bytes.i32()?);
        // The channel of the effects, and the number of frets.
        self.bytes.skip(8)?;
        let capo = self.bytes.i32()?.clamp(0, 24);
        // The colour, and how it sounds in version 5.
        self.bytes.skip(4)?;
        self.bytes.skip(match self.version {
            Version::Three | Version::Four => 0,
            Version::Five => 44,
            Version::FiveTen => 49,
        })?;
        if self.version == Version::FiveTen {
            self.bytes.text()?;
            self.bytes.text()?;
        }
        let channel =
            port.saturating_sub(1).saturating_mul(16).saturating_add(channel.saturating_sub(1));
        let program = usize::try_from(channel).ok().and_then(|channel| programs.get(channel));
        let program = program.copied().unwrap_or(0);
        let mut kind = Kind::of(program, &strings);
        if flags & 1 != 0 || channel % 16 == 9 {
            kind = Kind::Drums;
            strings.clear();
        }
        Ok(Track { name, kind, program, capo, strings, ..Track::default() })
    }

    fn bar(&mut self, song: &mut Song, writer: &mut Writer, bar: usize) -> Done {
        for voice in 0..if self.is_five() { 2 } else { 1 } {
            let mut at = song.bars[bar].at;
            for _ in 0..self.bytes.count(10_000)? {
                at += self.beat(song, writer, (bar, voice, at))?;
            }
        }
        // Where the lines break. The last one can be missing.
        if self.is_five() && !self.bytes.is_at_end() {
            self.bytes.skip(1)?;
        }
        Ok(())
    }

    /// Reads a beat and returns how long it is.
    fn beat(
        &mut self,
        song: &mut Song,
        writer: &mut Writer,
        (bar, voice, at): (usize, usize, f64),
    ) -> Result<f64, String> {
        let flags = self.bytes.u8()?;
        let has = |bit: u8| flags & bit != 0;
        let empty = has(0x40) && self.bytes.u8()? == 0;
        let mut length = 0.5_f64.powi(self.bytes.i8()?.clamp(-2, 6));
        if has(0x01) {
            length *= 1.5;
        }
        if has(0x20) {
            length *= tuplet(self.bytes.i32()?);
        }
        if has(0x02) {
            self.skip_chord()?;
        }
        if has(0x04) {
            self.bytes.text()?;
        }
        let marks = if has(0x08) { self.beat_effects()? } else { 0 };
        if has(0x10)
            && let Some(tempo) = self.mix_change()?
        {
            song.add_tempo(at, tempo);
        }
        let strings = self.bytes.u8()?;
        for string in (0..7).filter(|string| strings & (0x40 >> string) != 0) {
            let note = Note { from: at, to: at + length, bar, string, fret: 0, pitch: 0, marks };
            self.note(writer, voice, note)?;
        }
        if self.is_five() {
            self.bytes.skip(1)?;
            if self.bytes.u8()? & 0x08 != 0 {
                self.bytes.skip(1)?;
            }
        }
        Ok(if empty { 0.0 } else { length })
    }

    fn skip_chord(&mut self) -> Done {
        let new = self.bytes.u8()? & 1 != 0;
        if self.version == Version::Three && new {
            return self.bytes.skip(25 + 35 + 4 + 24 + 36);
        }
        if new || self.is_five() {
            return self.bytes.skip(16 + 26 + 4 + 28 + 32);
        }
        self.bytes.text()?;
        if self.bytes.i32()? != 0 {
            self.bytes.skip(24)?;
        }
        Ok(())
    }

    fn beat_effects(&mut self) -> Result<u16, String> {
        let flags = self.bytes.u8()?;
        let more = if self.version >= Version::Four { self.bytes.u8()? } else { 0 };
        let mut marks = Mark::Vibrato.when(flags & 0x03 != 0);
        if self.version == Version::Three {
            marks |= Mark::Harmonic.when(flags & 0x0c != 0);
        }
        if flags & 0x20 != 0 {
            // Tapping and the like, or in version 3 the whammy bar.
            self.bytes.skip(if self.version == Version::Three { 5 } else { 1 })?;
        }
        if more & 0x04 != 0 {
            self.skip_bend()?;
        }
        // Strokes.
        self.bytes.skip(if flags & 0x40 != 0 { 2 } else { 0 })?;
        self.bytes.skip(usize::from(more & 0x02 != 0))?;
        Ok(marks)
    }

    fn skip_bend(&mut self) -> Done {
        self.bytes.skip(5)?;
        let points = self.bytes.count(1000)?;
        self.bytes.skip(points * 9)
    }

    /// Changes of the instrument, the mix and the tempo, of which only the last one matters.
    fn mix_change(&mut self) -> Result<Option<f64>, String> {
        self.bytes.skip(if self.is_five() { 17 } else { 1 })?;
        // Volume, balance, chorus, reverb, phaser and tremolo.
        let mut lengths = 0;
        for _ in 0..6 {
            lengths += usize::from(self.bytes.i8()? >= 0);
        }
        if self.is_five() {
            self.bytes.text()?;
        }
        let tempo = self.bytes.i32()?;
        self.bytes.skip(lengths)?;
        if tempo >= 0 {
            self.bytes.skip(if self.version == Version::FiveTen { 2 } else { 1 })?;
        }
        // Which tracks it is for, and the wah.
        self.bytes.skip(match self.version {
            Version::Three => 0,
            Version::Four => 1,
            Version::Five | Version::FiveTen => 2,
        })?;
        if self.version == Version::FiveTen {
            self.bytes.text()?;
            self.bytes.text()?;
        }
        Ok((tempo > 0).then_some(f64::from(tempo)))
    }

    fn note(&mut self, writer: &mut Writer, voice: usize, mut note: Note) -> Done {
        let flags = self.bytes.u8()?;
        let has = |bit: u8| flags & bit != 0;
        let kind = if has(0x20) { self.bytes.u8()? } else { 1 };
        if has(0x01) && !self.is_five() {
            self.bytes.skip(2)?;
        }
        self.bytes.skip(usize::from(has(0x10)))?;
        if has(0x20) {
            note.fret = self.bytes.i8()?;
        }
        // Fingers.
        self.bytes.skip(if has(0x80) { 2 } else { 0 })?;
        if self.is_five() {
            self.bytes.skip(if has(0x01) { 9 } else { 1 })?;
        }
        note.marks |= Mark::Ghost.when(has(0x04)) | Mark::Dead.when(kind == 3);
        let grace = if has(0x08) { self.note_effects(&mut note)? } else { None };
        // Notes on strings that aren't there, and those of drums, are only read.
        let strings = &writer.track.strings;
        let Some(index) = strings.len().checked_sub(note.string + 1) else { return Ok(()) };
        let open = strings[index] + writer.track.capo;
        if let Some(fret) = grace.filter(|fret| (0..=99).contains(fret) && note.from >= GRACE) {
            let marks = Mark::Grace.bit();
            let (from, to) = (note.from - GRACE, note.from);
            writer.add(voice, Note { from, to, fret, pitch: open + fret, marks, ..note })?;
        }
        if kind == 2 && writer.tie(voice, note.string, note.to, note.marks) {
            return Ok(());
        }
        // The fret of a tie means nothing.
        if kind == 2 || !(0..=99).contains(&note.fret) {
            note.fret = 0;
        }
        note.pitch = open + note.fret;
        writer.add(voice, note)
    }

    /// Adds the marks to the note and returns the fret of its grace note.
    fn note_effects(&mut self, note: &mut Note) -> Result<Option<i32>, String> {
        let flags = self.bytes.u8()?;
        let more = if self.version >= Version::Four { self.bytes.u8()? } else { 0 };
        let slide = if self.version == Version::Three { flags & 0x04 } else { more & 0x08 };
        note.marks |= Mark::Bend.when(flags & 0x01 != 0)
            | Mark::HammerPull.when(flags & 0x02 != 0)
            | Mark::Slide.when(slide != 0)
            | Mark::LetRing.when(flags & 0x08 != 0)
            | Mark::Staccato.when(more & 0x01 != 0)
            | Mark::PalmMute.when(more & 0x02 != 0)
            | Mark::TremoloPicking.when(more & 0x04 != 0)
            | Mark::Harmonic.when(more & 0x10 != 0)
            | Mark::Trill.when(more & 0x20 != 0)
            | Mark::Vibrato.when(more & 0x40 != 0);
        if flags & 0x01 != 0 {
            self.skip_bend()?;
        }
        let mut grace = None;
        if flags & 0x10 != 0 {
            grace = Some(self.bytes.i8()?);
            self.bytes.skip(if self.is_five() { 4 } else { 3 })?;
        }
        // How fast the tremolo is, and which slide.
        self.bytes.skip(usize::from(more & 0x04 != 0) + usize::from(more & 0x08 != 0))?;
        if more & 0x10 != 0 {
            let harmonic = self.bytes.u8()?;
            self.bytes.skip(match harmonic {
                2 if self.is_five() => 3,
                3 if self.is_five() => 1,
                _ => 0,
            })?;
        }
        self.bytes.skip(if more & 0x20 != 0 { 2 } else { 0 })?;
        Ok(grace)
    }
}

/// How much shorter the notes of a tuplet are.
fn tuplet(notes: i32) -> f64 {
    match notes {
        3 => 2.0 / 3.0,
        5..=7 => 4.0 / f64::from(notes),
        9..=13 => 8.0 / f64::from(notes),
        _ => 1.0,
    }
}
