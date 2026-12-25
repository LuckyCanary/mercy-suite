//! Writes the notes of a take for other programs: as tab in MusicXML, which Guitar Pro opens, and
//! as MIDI.

use std::fmt::Write;

use super::{Note, STEP};

/// How a quarter note is divided, which fits sixteenths and triplets of eighths.
const QUARTER: i32 = 12;
const SIXTEENTH: i32 = 3;
const TRIPLET: i32 = 4;
/// Triplets must fit a beat by this much better than sixteenths, in ticks, or sloppy playing would
/// be full of them.
const TRIPLET_LEAD: f64 = 0.5;
/// The finder is sure of a note about this long after its pick, in seconds.
pub const LATE: f64 = 0.015;
const HIGHEST_FRET: i32 = 24;
const HIGHEST_HAND: i32 = 21;
/// How many frets above the first finger the little one gets, with a stretch.
const REACH: i32 = 4;
/// In MIDI, ticks per quarter note.
const MIDI_QUARTER: f64 = 480.0;

/// Where a take is in the beats of the song, which has to keep its tempo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    /// In quarter notes per minute.
    pub tempo: f64,
    /// Where the take starts, in quarter notes from the start of a bar.
    pub beat: f64,
    /// The time signature.
    pub count: i32,
    pub unit: i32,
}

impl Grid {
    /// Nothing for what can't be written down.
    pub fn new(tempo: f64, beat: f64, count: i32, unit: i32) -> Option<Self> {
        let is_known = (10.0..1000.0).contains(&tempo) && beat.is_finite();
        let is_written = (1..=32).contains(&count) && matches!(unit, 1 | 2 | 4 | 8 | 16);
        (is_known && is_written).then_some(Self { tempo, beat, count, unit })
    }

    fn bar(&self) -> i32 {
        self.count * 4 * QUARTER / self.unit
    }

    /// Of a moment in the take, in ticks.
    fn tick(&self, seconds: f64) -> f64 {
        (self.beat + seconds * self.tempo / 60.0) * f64::from(QUARTER)
    }
}

/// A note on the grid, in ticks from the start of a bar.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Written {
    from: i32,
    to: i32,
    pitch: i32,
}

fn nearest(tick: f64, grid: i32) -> i32 {
    (tick / f64::from(grid)).round() as i32 * grid
}

/// Puts the notes on the grid: each beat gets sixteenths or triplets, whichever its notes are
/// closer to. A note that rings until about the next one lasts until there.
fn write_down(notes: &[Note], grid: &Grid) -> Vec<Written> {
    let start = |note: &Note| grid.tick(note.from as f64 * f64::from(STEP) - LATE);
    let end = |note: &Note| grid.tick(note.to as f64 * f64::from(STEP));
    // Before the first beat of the bar the take starts in, a note may still belong to it.
    let beat_of = |tick: f64| ((tick + 0.5 * f64::from(SIXTEENTH)) / f64::from(QUARTER)).floor();
    let grid_of = |beat: f64| {
        let ticks: Vec<f64> =
            notes.iter().map(start).filter(|tick| beat_of(*tick) == beat).collect();
        let error = |grid: i32| {
            ticks.iter().map(|tick| (tick - f64::from(nearest(*tick, grid))).abs()).sum::<f64>()
                / ticks.len().max(1) as f64
        };
        // One or two notes aren't a triplet yet, unless they stand right on it.
        // Where bars don't end with a beat, one could cross the line.
        let is_even = grid.bar() % QUARTER == 0;
        let is_triplet =
            is_even && ticks.len() >= 2 && error(TRIPLET) + TRIPLET_LEAD < error(SIXTEENTH);
        if is_triplet { TRIPLET } else { SIXTEENTH }
    };
    let mut written: Vec<Written> = Vec::new();
    for note in notes {
        let from = nearest(start(note), grid_of(beat_of(start(note)))).max(0);
        let pitch = note.target().round() as i32;
        if let Some(last) = written.last_mut() {
            // Two on one place are a slip of the finger or of the finder.
            if last.from >= from {
                continue;
            }
            // Short breaks between notes aren't rests.
            let is_joined = last.to + SIXTEENTH >= from;
            last.to = if is_joined { from } else { last.to.min(from) };
        }
        let end = end(note);
        let to = nearest(end, grid_of(beat_of(end))).max(from + 1);
        written.push(Written { from, to, pitch });
    }
    // An end off the grid of its beat, or on the start, moves to the next place.
    let starts: Vec<i32> = written.iter().map(|note| note.from).collect();
    for note in &mut written {
        let beat = note.to.div_euclid(QUARTER);
        let has_triplet = starts.iter().any(|from| {
            from.div_euclid(QUARTER) == beat && from.rem_euclid(QUARTER) % SIXTEENTH != 0
        });
        if !starts.contains(&note.to) {
            let step = if has_triplet { TRIPLET } else { SIXTEENTH };
            note.to = nearest(f64::from(note.to), step);
        }
        if note.to <= note.from {
            let is_triplet = note.from.rem_euclid(QUARTER) % SIXTEENTH != 0
                || has_triplet && note.from.div_euclid(QUARTER) == beat;
            note.to = note.from + if is_triplet { TRIPLET } else { SIXTEENTH };
        }
    }
    written
}

/// Where a note is played: the string, counted from the lowest, the fret, and the fret the first
/// finger is at.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    string: usize,
    fret: i32,
    hand: i32,
}

/// All ways to play a note. A fretted one is within reach of the hand, an open one is played with
/// the hand anywhere.
fn places(pitch: i32, strings: &[i32]) -> Vec<Place> {
    let mut places = Vec::new();
    for (string, open) in strings.iter().enumerate() {
        let fret = pitch - open;
        let hands = match fret {
            0 => 1..=HIGHEST_HAND,
            1..=HIGHEST_FRET => (fret - REACH).max(1)..=fret.min(HIGHEST_HAND),
            _ => continue,
        };
        places.extend(hands.map(|hand| Place { string, fret, hand }));
    }
    places
}

/// The string and fret of each note, so that the hand moves little. Nothing for notes the
/// instrument doesn't have.
fn find_frets(pitches: &[i32], strings: &[i32]) -> Vec<Option<(usize, i32)>> {
    let playable: Vec<(usize, Vec<Place>)> = pitches
        .iter()
        .enumerate()
        .map(|(index, pitch)| (index, places(*pitch, strings)))
        .filter(|(_, places)| !places.is_empty())
        .collect();
    let alone = |Place { fret, hand, .. }: Place| {
        let is_open_high_up = fret == 0 && hand > 4;
        let is_stretched = fret - hand == REACH;
        0.03 * f64::from(hand)
            + if is_open_high_up { 0.5 } else { 0.0 }
            + if is_stretched { 0.6 } else { 0.0 }
    };
    let between = |a: Place, b: Place| {
        let moved = (a.hand - b.hand).abs();
        let shift = if moved > 0 { 1.0 + 0.2 * f64::from(moved) } else { 0.0 };
        shift + 0.1 * a.string.abs_diff(b.string) as f64
    };
    // The cheapest way to each place of each note, and where it came from.
    let mut ways: Vec<Vec<(f64, usize)>> = Vec::new();
    for (index, (_, places)) in playable.iter().enumerate() {
        let costs = places.iter().map(|place| {
            let Some(before) = index.checked_sub(1) else { return (alone(*place), 0) };
            let from = playable[before].1.iter().zip(&ways[before]).enumerate();
            let costs = from.map(|(at, (last, (cost, _)))| (cost + between(*last, *place), at));
            let best = costs.min_by(|a, b| a.0.total_cmp(&b.0)).expect("notes have places");
            (best.0 + alone(*place), best.1)
        });
        let costs = costs.collect();
        ways.push(costs);
    }
    let mut found = vec![None; pitches.len()];
    let last = ways
        .last()
        .and_then(|ways| (0..ways.len()).min_by(|a, b| ways[*a].0.total_cmp(&ways[*b].0)));
    let Some(mut at) = last else { return found };
    for ((index, places), ways) in playable.iter().zip(&ways).rev() {
        found[*index] = Some((places[at].string, places[at].fret));
        at = ways[at].1;
    }
    found
}

/// A note of a tab, in ticks from the start of the bar it is counted from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SheetNote {
    pub from: i32,
    pub to: i32,
    /// The string, counted from the lowest, and the fret. None if the instrument doesn't have it.
    pub place: Option<(usize, i32)>,
}

/// A tab to be drawn, with the same notes as the one for other programs.
#[derive(Clone, Debug)]
pub struct Sheet {
    /// Ticks in a quarter note, a beat and a bar.
    pub quarter: i32,
    pub beat: i32,
    pub bar: i32,
    /// From the first bar with a note.
    pub notes: Vec<SheetNote>,
    pub bars: i32,
}

impl Sheet {
    pub fn new(notes: &[Note], grid: &Grid, strings: &[i32]) -> Self {
        let written = write_down(notes, grid);
        let pitches: Vec<i32> = written.iter().map(|note| note.pitch).collect();
        let frets = find_frets(&pitches, strings);
        let bar = grid.bar();
        let first = written.first().map_or(0, |note| note.from.div_euclid(bar) * bar);
        let last = written.last().map_or(bar, |note| note.to - first);
        let notes = written.iter().zip(frets).map(|(note, place)| SheetNote {
            from: note.from - first,
            to: note.to - first,
            place,
        });
        Self {
            quarter: QUARTER,
            beat: 4 * QUARTER / grid.unit,
            bar,
            notes: notes.collect(),
            bars: (last + bar - 1) / bar,
        }
    }
}

/// The parts of a stretch that can be written as one note each: whole beats together, and what is
/// left of others by itself.
fn pieces(from: i32, to: i32) -> Vec<(i32, i32)> {
    const LENGTHS: [i32; 5] = [48, 36, 24, 12, 0];
    let mut pieces = Vec::new();
    let mut at = from;
    while at < to {
        let next_beat = (at.div_euclid(QUARTER) + 1) * QUARTER;
        let whole = LENGTHS.into_iter().find(|length| at + length <= to).unwrap_or(0);
        let end = match at.rem_euclid(QUARTER) == 0 && whole > 0 {
            true => at + whole,
            false => next_beat.min(to),
        };
        pieces.push((at, end));
        at = end;
    }
    pieces
}

/// Its type, whether it has a dot, and whether it is part of a triplet.
fn value(length: i32) -> (&'static str, bool, bool) {
    match length {
        48 => ("whole", false, false),
        36 => ("half", true, false),
        24 => ("half", false, false),
        12 => ("quarter", false, false),
        9 => ("eighth", true, false),
        8 => ("quarter", false, true),
        6 => ("eighth", false, false),
        4 => ("eighth", false, true),
        _ => ("16th", false, false),
    }
}

const NAMES: [(&str, i32); 12] = [
    ("C", 0),
    ("C", 1),
    ("D", 0),
    ("D", 1),
    ("E", 0),
    ("F", 0),
    ("F", 1),
    ("G", 0),
    ("G", 1),
    ("A", 0),
    ("A", 1),
    ("B", 0),
];

/// Its name, sharps and octave.
fn spell(pitch: i32) -> (&'static str, i32, i32) {
    let (step, alter) = NAMES[pitch.rem_euclid(12) as usize];
    (step, alter, pitch.div_euclid(12) - 1)
}

/// The tab, and how many notes the instrument doesn't have.
pub fn music_xml(notes: &[Note], grid: &Grid, strings: &[i32]) -> (String, usize) {
    let written = write_down(notes, grid);
    let pitches: Vec<i32> = written.iter().map(|note| note.pitch).collect();
    let frets = find_frets(&pitches, strings);
    let missing = frets.iter().filter(|fret| fret.is_none()).count();
    let bar = grid.bar();
    // The bars before the first note are left out.
    let first = written.first().map_or(0, |note| note.from.div_euclid(bar));
    let last = written.last().map_or(first, |note| (note.to - 1).div_euclid(bar));

    let mut xml = String::from(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<!DOCTYPE score-partwise PUBLIC \"-//Recordare//DTD MusicXML 3.1 Partwise//EN\" ",
        "\"http://www.musicxml.org/dtds/partwise.dtd\">\n",
        "<score-partwise version=\"3.1\">\n",
        "<part-list><score-part id=\"P1\"><part-name>Guitar</part-name></score-part></part-list>\n",
        "<part id=\"P1\">\n",
    ));
    // Writing to a string can't fail.
    let mut put = |text: std::fmt::Arguments| xml.write_fmt(text).expect("strings grow");
    for (number, index) in (first..=last).enumerate() {
        put(format_args!("<measure number=\"{}\">\n", number + 1));
        if number == 0 {
            let lines = strings.len();
            put(format_args!(
                "<attributes><divisions>{QUARTER}</divisions><key><fifths>0</fifths></key>\
                 <time><beats>{}</beats><beat-type>{}</beat-type></time>\
                 <clef><sign>TAB</sign><line>5</line></clef>\
                 <staff-details><staff-lines>{lines}</staff-lines>",
                grid.count, grid.unit
            ));
            for (line, open) in strings.iter().enumerate() {
                let (step, alter, octave) = spell(*open);
                put(format_args!(
                    "<staff-tuning line=\"{}\"><tuning-step>{step}</tuning-step>\
                     <tuning-alter>{alter}</tuning-alter>\
                     <tuning-octave>{octave}</tuning-octave></staff-tuning>",
                    line + 1
                ));
            }
            put(format_args!("</staff-details></attributes>\n"));
            let tempo = grid.tempo;
            put(format_args!(
                "<direction placement=\"above\"><direction-type><metronome>\
                 <beat-unit>quarter</beat-unit><per-minute>{tempo:.0}</per-minute></metronome>\
                 </direction-type><sound tempo=\"{tempo}\"/></direction>\n"
            ));
        }
        let (start, end) = (index * bar, (index + 1) * bar);
        // What fills the bar: notes, and rests between them.
        let mut parts: Vec<(i32, i32, Option<usize>)> = Vec::new();
        let mut at = start;
        for (index, note) in written.iter().enumerate() {
            let (from, to) = (note.from.max(start), note.to.min(end));
            if from < to {
                parts.extend((at < from).then_some((at, from, None)));
                parts.push((from, to, Some(index)));
                at = to;
            }
        }
        parts.extend((at < end).then_some((at, end, None)));
        let pieces: Vec<(i32, i32, Option<usize>)> = parts
            .into_iter()
            .flat_map(|(from, to, note)| {
                pieces(from, to).into_iter().map(move |(from, to)| (from, to, note))
            })
            .collect();
        for (from, to, note) in pieces {
            let (kind, has_dot, is_triplet) = value(to - from);
            put(format_args!("<note>"));
            let mut ties = (false, false);
            if let Some(index) = note {
                let (step, alter, octave) = spell(written[index].pitch);
                ties = (from > written[index].from, to < written[index].to);
                put(format_args!("<pitch><step>{step}</step>"));
                if alter != 0 {
                    put(format_args!("<alter>{alter}</alter>"));
                }
                put(format_args!("<octave>{octave}</octave></pitch>"));
            } else {
                put(format_args!("<rest/>"));
            }
            put(format_args!("<duration>{}</duration>", to - from));
            for (is_there, name) in [(ties.0, "stop"), (ties.1, "start")] {
                if is_there {
                    put(format_args!("<tie type=\"{name}\"/>"));
                }
            }
            put(format_args!("<voice>1</voice><type>{kind}</type>"));
            if has_dot {
                put(format_args!("<dot/>"));
            }
            if is_triplet {
                put(format_args!(
                    "<time-modification><actual-notes>3</actual-notes>\
                     <normal-notes>2</normal-notes><normal-type>eighth</normal-type>\
                     </time-modification>"
                ));
            }
            // Triplets fill their beat, as no note is written across the beats beside them.
            let opens = is_triplet && from.rem_euclid(QUARTER) == 0;
            let closes = is_triplet && to.rem_euclid(QUARTER) == 0;
            let fret = note.and_then(|index| frets[index]);
            if ties.0 || ties.1 || opens || closes || fret.is_some() {
                put(format_args!("<notations>"));
                for (is_there, name) in [(ties.0, "stop"), (ties.1, "start")] {
                    if is_there {
                        put(format_args!("<tied type=\"{name}\"/>"));
                    }
                }
                for (is_there, name) in [(opens, "start"), (closes, "stop")] {
                    if is_there {
                        put(format_args!("<tuplet type=\"{name}\"/>"));
                    }
                }
                if let Some((string, fret)) = fret {
                    // They count from the highest.
                    let string = strings.len() - string;
                    put(format_args!(
                        "<technical><string>{string}</string><fret>{fret}</fret></technical>"
                    ));
                }
                put(format_args!("</notations>"));
            }
            put(format_args!("</note>\n"));
        }
        put(format_args!("</measure>\n"));
    }
    put(format_args!("</part>\n</score-partwise>\n"));
    (xml, missing)
}

/// The notes as they were played, not moved to the grid. The first bar is the one the take starts
/// in.
pub fn midi(notes: &[Note], grid: &Grid) -> Vec<u8> {
    let tick = |seconds: f64| {
        let ticks = grid.tick(seconds) / f64::from(QUARTER) * MIDI_QUARTER;
        ticks.round().max(0.0) as u32
    };
    let mut events: Vec<(u32, [u8; 3])> = Vec::new();
    for note in notes {
        let pitch = note.target().round().clamp(0.0, 127.0) as u8;
        let from = tick(note.from as f64 * f64::from(STEP) - LATE);
        let to = tick(note.to as f64 * f64::from(STEP)).max(from + 1);
        events.push((from, [0x90, pitch, 96]));
        events.push((to, [0x80, pitch, 0]));
    }
    // One that ends where the next starts ends first.
    events.sort_by_key(|(tick, event)| (*tick, event[0]));
    let micros = (60e6 / grid.tempo).round() as u32;
    let mut track = vec![0, 0xff, 0x51, 3];
    track.extend(&micros.to_be_bytes()[1..]);
    let unit = grid.unit.ilog2() as u8;
    track.extend([0, 0xff, 0x58, 4, grid.count as u8, unit, 24, 8]);
    let mut last = 0;
    for (tick, event) in events {
        let delta = tick - last;
        // Seven bits at a time, the highest first, all but the last marked.
        let digits = (0..4).rev().map(|digit| (digit, delta >> (7 * digit)));
        let shown = digits.filter(|(digit, rest)| *digit == 0 || *rest > 0);
        track.extend(shown.map(|(digit, rest)| (rest & 0x7f) as u8 | u8::from(digit > 0) << 7));
        track.extend(event);
        last = tick;
    }
    track.extend([0, 0xff, 0x2f, 0]);
    let mut file = b"MThd\0\0\0\x06\0\0\0\x01".to_vec();
    file.extend((MIDI_QUARTER as u16).to_be_bytes());
    file.extend(b"MTrk");
    file.extend((track.len() as u32).to_be_bytes());
    file.extend(track);
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    const STANDARD: [i32; 6] = [40, 45, 50, 55, 59, 64];
    const GRID: Grid = Grid { tempo: 120.0, beat: 0.0, count: 4, unit: 4 };

    /// Notes as the finder hands them over: pitch, start and end in quarter notes at 120, and how
    /// far off they were played, in seconds.
    fn played(notes: &[(i32, f64, f64)], sloppy: f64) -> Vec<Note> {
        let step = |quarters: f64, off: f64| {
            ((quarters * 0.5 + off) / f64::from(STEP)).round().max(0.0) as usize
        };
        let note = |(index, (pitch, from, to)): (usize, &(i32, f64, f64))| {
            let off = if index % 2 == 0 { sloppy } else { -sloppy };
            Note::new(step(*from, LATE + off), step(*to, -0.02), *pitch as f32 + 0.1)
        };
        notes.iter().enumerate().map(note).collect()
    }

    fn ticks(notes: &[Note]) -> Vec<(i32, i32, i32)> {
        write_down(notes, &GRID).iter().map(|note| (note.pitch, note.from, note.to)).collect()
    }

    #[test]
    fn notes_land_on_sixteenths_and_triplets() {
        let third = 1.0 / 3.0;
        let notes = played(
            &[
                (52, 0.0, 0.5),
                (55, 0.5, 0.75),
                (57, 0.75, 1.0),
                (59, 1.0, 1.0 + third),
                (62, 1.0 + third, 1.0 + 2.0 * third),
                (64, 1.0 + 2.0 * third, 2.0),
                (52, 3.0, 6.0),
            ],
            0.012,
        );
        let expected = [
            (52, 0, 6),
            (55, 6, 9),
            (57, 9, 12),
            (59, 12, 16),
            (62, 16, 20),
            (64, 20, 24),
            (52, 36, 72),
        ];
        assert_eq!(ticks(&notes), expected);
    }

    #[test]
    fn every_bar_is_full_and_every_length_can_be_written() {
        // Anything a jam may hold, at odd places and lengths.
        let mut seed = 7u32;
        let mut random = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            f64::from(seed >> 16) / 65_536.0
        };
        for (count, unit) in [(4, 4), (3, 4), (6, 8), (7, 8), (5, 16)] {
            let mut at = 0.3 + random();
            let mut notes = Vec::new();
            for _ in 0..200 {
                let length = 0.12 + 1.2 * random() * random();
                notes.push((40 + (30.0 * random()) as i32, at, at + length));
                at += length + if random() > 0.7 { random() } else { 0.0 };
            }
            let grid = Grid::new(97.0, 1.3, count, unit).unwrap();
            let (xml, _) = music_xml(&played(&notes, 0.0), &grid, &STANDARD);
            for (number, measure) in xml.split("<measure ").skip(1).enumerate() {
                let mut total = 0;
                let mut in_triplet = 0;
                for note in measure.split("<note>").skip(1) {
                    let inside = |from: &str| {
                        let start = note.find(from).unwrap() + from.len();
                        note[start..].split('<').next().unwrap()
                    };
                    let length: i32 = inside("<duration>").parse().unwrap();
                    let kind = match inside("<type>") {
                        "whole" => 48,
                        "half" => 24,
                        "quarter" => 12,
                        "eighth" => 6,
                        _ => 3,
                    };
                    let dotted = if note.contains("<dot/>") { kind * 3 / 2 } else { kind };
                    let is_triplet = note.contains("<time-modification>");
                    let written = if is_triplet { dotted * 2 / 3 } else { dotted };
                    assert_eq!(length, written, "{count}/{unit}, bar {number}: {note}");
                    in_triplet += if is_triplet { length } else { 0 };
                    total += length;
                }
                assert_eq!(total, count * 48 / unit, "{count}/{unit}, bar {number}");
                assert_eq!(
                    in_triplet % 12,
                    0,
                    "{count}/{unit}, bar {number} has part of a triplet"
                );
                assert_eq!(
                    measure.matches("<tuplet type=\"start\"").count(),
                    measure.matches("<tuplet type=\"stop\"").count()
                );
            }
        }
    }

    #[test]
    fn frets_are_right_and_stay_in_one_place() {
        // A minor pentatonic from the fifth fret, as nearly everyone plays it.
        let scale = [45, 48, 50, 52, 55, 57, 60, 62, 64, 67, 69, 72];
        let frets = find_frets(&scale, &STANDARD);
        for (pitch, place) in scale.iter().zip(&frets) {
            let (string, fret) = place.unwrap();
            assert_eq!(STANDARD[string] + fret, *pitch);
        }
        let high = find_frets(&scale[4..], &STANDARD);
        let fretted: Vec<i32> =
            high.iter().map(|place| place.unwrap().1).filter(|f| *f > 0).collect();
        let reach = fretted.iter().max().unwrap() - fretted.iter().min().unwrap();
        assert!(reach <= 5, "the hand moves over {reach} frets: {high:?}");
        assert_eq!(find_frets(&[20, 40], &STANDARD), [None, Some((0, 0))]);
        assert!(find_frets(&[], &STANDARD).is_empty());
    }

    #[test]
    fn the_file_says_what_guitar_pro_needs() {
        // Starts in the second bar, held over the bar line, on a drop D guitar.
        let notes = played(&[(38, 5.0, 6.0), (41, 6.0, 9.0), (20, 9.0, 10.0)], 0.0);
        let strings = [38, 45, 50, 55, 59, 64];
        let (xml, missing) = music_xml(&notes, &GRID, &strings);
        assert_eq!(missing, 1);
        assert_eq!(xml.matches("<measure ").count(), 2, "{xml}");
        for part in [
            "<staff-lines>6</staff-lines><staff-tuning line=\"1\"><tuning-step>D</tuning-step>\
             <tuning-alter>0</tuning-alter><tuning-octave>2</tuning-octave>",
            "<beats>4</beats><beat-type>4</beat-type>",
            "<sound tempo=\"120\"/>",
            "<string>6</string><fret>0</fret>",
            "<string>6</string><fret>3</fret>",
            "<tie type=\"start\"/>",
            "<tie type=\"stop\"/>",
        ] {
            assert!(xml.contains(part), "{part} is missing from {xml}");
        }
    }

    #[test]
    fn midi_has_every_note_at_its_time() {
        let file = midi(&played(&[(52, 0.0, 1.0), (55, 2.0, 3.0)], 0.0), &GRID);
        assert_eq!(&file[..14], b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0");
        let length = u32::from_be_bytes(file[18..22].try_into().unwrap()) as usize;
        assert_eq!(file.len(), 22 + length);
        // A second at 120 is two quarter notes, so the second note comes after 960 ticks.
        let (mut at, mut tick, mut starts) = (22, 0u32, Vec::new());
        while at < file.len() {
            let mut delta = 0;
            loop {
                delta = delta << 7 | u32::from(file[at] & 0x7f);
                at += 1;
                if file[at - 1] < 0x80 {
                    break;
                }
            }
            tick += delta;
            if file[at] == 0xff {
                at += 3 + file[at + 2] as usize;
                continue;
            }
            if file[at] == 0x90 {
                starts.push((tick, file[at + 1]));
            }
            at += 3;
        }
        assert_eq!(starts, [(0, 52), (960, 55)]);
    }
}
