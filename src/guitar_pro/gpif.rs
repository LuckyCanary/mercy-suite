//! The score of versions 6 to 8: an XML file with lists of bars, voices, beats, notes and rhythms,
//! which name each other by number.

use std::collections::HashMap;

use super::xml::{Node, Xml, plain};
use super::{
    GRACE, Kind, MOST_NOTES, MOST_STRINGS, MOST_TRACKS, Mark, Note, Song, Track, Words, Writer,
};

/// Voices can be named again and again, so a small file could be endless.
const MOST_BEATS: usize = 4_000_000;

type List<'a> = HashMap<i64, Node<'a>>;

struct Lists<'a> {
    bars: List<'a>,
    voices: List<'a>,
    beats: List<'a>,
    notes: List<'a>,
    rhythms: List<'a>,
}

fn list<'a>(root: Node<'a>, name: &str) -> List<'a> {
    let nodes = root.get(name).into_iter().flat_map(Node::children);
    nodes.filter_map(|node| Some((node.attribute("id")?.parse().ok()?, node))).collect()
}

pub fn parse(bytes: &[u8]) -> Result<Song, String> {
    let text = String::from_utf8_lossy(bytes);
    let xml = Xml::parse(&text)?;
    let root = xml.root();
    let lists = Lists {
        bars: list(root, "Bars"),
        voices: list(root, "Voices"),
        beats: list(root, "Beats"),
        notes: list(root, "Notes"),
        rhythms: list(root, "Rhythms"),
    };
    let mut song = Song {
        title: plain(root.text_of("Score/Title")),
        artist: plain(root.text_of("Score/Artist")),
        ..Song::default()
    };
    let masters: Vec<Node> =
        root.get("MasterBars").into_iter().flat_map(|bars| bars.all("MasterBar")).collect();
    for bar in &masters {
        let time = bar.text_of("Time").split_once('/');
        let time = time.and_then(|(count, unit)| Some((count.parse().ok()?, unit.parse().ok()?)));
        let (count, unit) = time.unwrap_or((0, 0));
        song.add_bar(count, unit)?;
        if let (Some(section), Some(bar)) = (bar.get("Section"), song.bars.last()) {
            let names = [section.text_of("Letter"), section.text_of("Text")].map(plain);
            let text = names.join(" ").trim().to_owned();
            if !text.is_empty() {
                song.sections.push(Words { at: bar.at, text });
            }
        }
    }
    add_tempos(&mut song, root);
    let mut writers = tracks(root)?;
    let mut beats = 0;
    for (index, master) in masters.iter().enumerate() {
        let ids = master.get("Bars").into_iter().flat_map(Node::numbers::<i64>);
        for (id, writer) in ids.zip(&mut writers) {
            match lists.bars.get(&id).map_or("", |bar| bar.text_of("SimileMark")) {
                "" => {}
                "Simple" => writer.repeat(&song.bars, index, 1)?,
                // One sign over two bars, for the two before.
                _ => writer.repeat(&song.bars, index, 2)?,
            }
            let voices = lists.bars.get(&id).and_then(|bar| bar.get("Voices"));
            let voices = voices.into_iter().flat_map(Node::numbers::<i64>);
            for (voice, id) in voices.take(8).enumerate() {
                let Some(node) = lists.voices.get(&id) else { continue };
                let place = Place { bar: index, voice, at: song.bars[index].at };
                beats += add_voice(writer, *node, &lists, place)?;
                if beats > MOST_BEATS {
                    return Err("This file has too many notes.".to_owned());
                }
            }
        }
    }
    song.tracks = writers.into_iter().map(|writer| writer.track).collect();
    song.finish()
}

fn add_tempos(song: &mut Song, root: Node) {
    let automations = root.find("MasterTrack/Automations");
    for change in automations.into_iter().flat_map(|all| all.all("Automation")) {
        let mut value = change.get("Value").into_iter().flat_map(Node::numbers::<f64>);
        let bar = change.text_of("Bar").parse().ok().and_then(|bar: usize| song.bars.get(bar));
        let (Some(bar), Some(bpm)) = (bar, value.next()) else { continue };
        if change.text_of("Type") != "Tempo" {
            continue;
        }
        // What is counted: eighths, quarters, dotted quarters, halves or dotted halves.
        let unit = match value.next().unwrap_or(2.0) as i32 {
            1 => 0.5,
            3 => 1.5,
            4 => 2.0,
            5 => 3.0,
            _ => 1.0,
        };
        let part = change.text_of("Position").parse().unwrap_or(0.0_f64).clamp(0.0, 1.0);
        let at = bar.at + part * bar.length();
        song.add_tempo(at, bpm * unit);
    }
}

/// One for each staff, in the order in which the bars name them.
fn tracks(root: Node) -> Result<Vec<Writer>, String> {
    let all = list(root, "Tracks");
    let ids = root.find("MasterTrack/Tracks").into_iter().flat_map(Node::numbers::<i64>);
    let mut writers = Vec::new();
    for node in ids.filter_map(|id| all.get(&id)) {
        match node.get("Staves") {
            Some(staves) => {
                let staves = staves.all("Staff").enumerate();
                writers.extend(staves.map(|(number, staff)| track(*node, staff, number)));
            }
            None => writers.push(track(*node, *node, 0)),
        }
        if writers.len() > MOST_TRACKS {
            return Err("This file has too many tracks.".to_owned());
        }
    }
    Ok(writers)
}

fn property<'a>(node: Node<'a>, name: &str) -> Option<Node<'a>> {
    let mut all = node.get("Properties")?.all("Property");
    all.find(|property| property.attribute("name") == Some(name))
}

fn track(node: Node, staff: Node, number: usize) -> Writer {
    let first_sound = node.find("Sounds/Sound/MIDI/Program");
    let program = first_sound.or_else(|| node.find("GeneralMidi/Program"));
    let program = program.and_then(|program| program.numbers().next()).unwrap_or(0);
    let drums = node.text_of("InstrumentSet/Type") == "drumKit"
        || node.get("GeneralMidi").and_then(|midi| midi.attribute("table")) == Some("Percussion")
        || node.text_of("MidiConnection/PrimaryChannel") == "9";
    let tuning = property(staff, "Tuning").and_then(|tuning| tuning.get("Pitches"));
    let strings: Vec<i32> = match tuning {
        Some(tuning) if !drums => {
            tuning.numbers().filter(|open| (1..=127).contains(open)).take(MOST_STRINGS).collect()
        }
        _ => Vec::new(),
    };
    let capo = property(staff, "CapoFret").and_then(|capo| capo.text_of("Fret").parse().ok());
    let mut name = plain(node.text_of("Name")).trim().to_owned();
    if number > 0 {
        name += &format!(" ({})", number + 1);
    }
    let kind = if drums { Kind::Drums } else { Kind::of(program, &strings) };
    let capo = capo.unwrap_or(0).clamp(0, 24);
    Writer::new(Track { name, kind, program, capo, strings, ..Track::default() })
}

#[derive(Clone, Copy)]
struct Place {
    bar: usize,
    voice: usize,
    at: f64,
}

/// Writes a voice of a bar and returns how many beats it has.
fn add_voice(
    writer: &mut Writer,
    voice: Node,
    lists: &Lists,
    mut place: Place,
) -> Result<usize, String> {
    let mut count = 0;
    let beats = voice.get("Beats").into_iter().flat_map(Node::numbers::<i64>);
    for beat in beats.filter_map(|id| lists.beats.get(&id)) {
        count += 1;
        let rhythm = beat.get("Rhythm").and_then(|rhythm| rhythm.attribute("ref")?.parse().ok());
        let rhythm = rhythm.and_then(|id: i64| lists.rhythms.get(&id));
        let length = rhythm.map_or(1.0, |rhythm| length(*rhythm));
        let grace = beat.get("GraceNotes").is_some();
        let marks = beat_marks(*beat) | Mark::Grace.when(grace);
        let ids = beat.get("Notes").into_iter().flat_map(Node::numbers::<i64>);
        let notes = ids.filter_map(|id| lists.notes.get(&id)).take(MOST_STRINGS);
        if grace {
            let notes = notes.filter_map(|node| note(*node, &writer.track, place, 0.0, marks));
            let notes = notes.collect();
            if writer.waiting.len() < MOST_NOTES / MOST_STRINGS {
                writer.waiting.push((length.min(GRACE), notes));
            }
            continue;
        }
        let text = plain(beat.text_of("FreeText")).trim().to_owned();
        if !text.is_empty() {
            writer.track.texts.push(Words { at: place.at, text });
        }
        writer.place_graces(place.voice, place.at)?;
        for node in notes {
            let Some(note) = note(*node, &writer.track, place, length, marks) else { continue };
            let tied = node.get("Tie").and_then(|tie| tie.attribute("destination")) == Some("true");
            if !tied || !writer.tie(place.voice, note.string, note.to, note.marks) {
                writer.add(place.voice, note)?;
            }
        }
        place.at += length;
    }
    writer.place_graces(place.voice, place.at)?;
    Ok(count)
}

fn note(node: Node, track: &Track, place: Place, length: f64, marks: u16) -> Option<Note> {
    let number = |name: &str| -> Option<i32> { property(node, name)?.text_of(name).parse().ok() };
    let fret = number("Fret").filter(|fret| (0..=99).contains(fret))?;
    let from_lowest = usize::try_from(number("String")?).ok()?;
    let open = *track.strings.get(from_lowest)?;
    let has = |name: &str| property(node, name).is_some();
    let is_set = |name: &str| property(node, name).is_some_and(|it| it.get("Enable").is_some());
    let staccato = node.text_of("Accent").parse().is_ok_and(|accent: u32| accent & 1 != 0);
    let marks = marks
        | Mark::Bend.when(is_set("Bended"))
        | Mark::Slide.when(has("Slide"))
        | Mark::HammerPull.when(has("HopoOrigin"))
        | Mark::Vibrato.when(node.get("Vibrato").is_some())
        | Mark::PalmMute.when(is_set("PalmMuted"))
        | Mark::LetRing.when(node.get("LetRing").is_some())
        | Mark::Dead.when(is_set("Muted"))
        | Mark::Staccato.when(staccato)
        | Mark::Ghost.when(node.get("AntiAccent").is_some())
        | Mark::Harmonic.when(has("HarmonicType"))
        | Mark::Trill.when(node.get("Trill").is_some());
    Some(Note {
        from: place.at,
        to: place.at + length,
        bar: place.bar,
        string: track.strings.len() - 1 - from_lowest,
        fret,
        pitch: open + track.capo + fret,
        marks,
    })
}

fn beat_marks(beat: Node) -> u16 {
    Mark::TremoloPicking.when(beat.get("Tremolo").is_some())
        | Mark::Vibrato.when(property(beat, "VibratoWTremBar").is_some())
}

/// In quarters.
fn length(rhythm: Node) -> f64 {
    let whole = match rhythm.text_of("NoteValue") {
        "Long" => 16.0,
        "DoubleWhole" => 8.0,
        "Whole" => 4.0,
        "Half" => 2.0,
        "Eighth" => 0.5,
        "16th" => 0.25,
        "32nd" => 0.125,
        "64th" => 0.0625,
        "128th" => 0.03125,
        "256th" => 0.015625,
        _ => 1.0,
    };
    let number = |node: Node, name: &str| -> Option<f64> { node.attribute(name)?.parse().ok() };
    let dots = rhythm.get("AugmentationDot").and_then(|dot| number(dot, "count")).unwrap_or(0.0);
    let dotted = whole * (2.0 - 0.5_f64.powf(dots.clamp(0.0, 4.0)));
    let tuplets = ["PrimaryTuplet", "SecondaryTuplet"].into_iter();
    tuplets.filter_map(|name| rhythm.get(name)).fold(dotted, |length, tuplet| {
        let ratio = number(tuplet, "num").zip(number(tuplet, "den"));
        let known = 1.0..=99.0;
        let ratio = ratio.filter(|(num, den)| known.contains(num) && known.contains(den));
        ratio.map_or(length, |(num, den)| length * den / num)
    })
}
