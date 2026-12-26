//! Writes the notes of a take for other programs: as tab in MusicXML, which Guitar Pro opens, and
//! as MIDI.

use std::fmt::Write;

use super::hand::Grip;
use super::technique::Technique;
use super::{Note, STEP};

/// How a quarter note is divided, which fits every one of `DIVISIONS`.
pub(super) const QUARTER: i32 = 840;
const SIXTEENTH: i32 = QUARTER / 4;
/// What a beat may be divided into, and how unlikely that is before any note is seen.
const DIVISIONS: [(i32, f64); 6] = [(4, 0.0), (3, 1.0), (6, 1.5), (5, 2.0), (8, 2.0), (7, 4.0)];
/// The same for two beats together, from the first of a bar on.
const WIDE_DIVISIONS: [(i32, f64); 3] = [(3, 3.0), (5, 2.5), (7, 6.0)];
/// A beat mostly goes on as the one before.
const CHANGE: f64 = 2.0;
/// How far off notes are played and found, in seconds.
const SLOPPY: f64 = 0.015;
/// Where a note is off by more, something else is wrong with it.
const WORST: f64 = 6.0;
/// Players run ahead of the click or drag behind it, and come back: by up to this, in seconds and in
/// quarters, in steps of so many seconds.
const FURTHEST: (f64, f64) = (0.12, 0.25);
const DRIFT_STEP: f64 = 0.01;
/// How unlikely a step more or less is from one beat to the next, and being this far off, in seconds.
const DRIFT_CHANGE: f64 = 1.0;
const DRIFT_USUAL: f64 = 0.08;
/// Two notes on one place, of which one would be lost.
const CLASH: f64 = 6.0;
/// The finder is sure of a note about this long after its pick, in seconds.
pub const LATE: f64 = 0.015;
pub const HIGHEST_FRET: i32 = 24;
const HIGHEST_HAND: i32 = 21;
/// How many frets above the first finger the little one gets, with a stretch.
const REACH: i32 = 4;
/// A slide that would have to change the string, or a bend or vibrato of an open one.
const IMPOSSIBLE: f64 = 1.0;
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

    /// The moment in the take of a place in ticks.
    fn seconds(&self, tick: f64) -> f64 {
        (tick / f64::from(QUARTER) - self.beat) * 60.0 / self.tempo
    }
}

/// A note or a chord on the grid, in ticks from the start of a bar.
#[derive(Clone, Debug, PartialEq)]
struct Written {
    from: i32,
    to: i32,
    /// From the lowest.
    pitches: Vec<i32>,
    /// Which note of the take each is, and the string it was put on by hand, as in [`Note::open`].
    notes: Vec<usize>,
    opens: Vec<Option<i32>>,
    /// Of a single note.
    technique: Technique,
}

/// Notes that start this close to the first of them are one chord, as a strum takes a moment.
const STRUM_STEPS: usize = 12;

fn chords(notes: &[Note]) -> Vec<&[Note]> {
    /// What starts this close together is a chord in any case. Later notes are part of a strum if
    /// the others ring on for as long again, as they don't in a fast run.
    const AT_ONCE: usize = 5;
    let mut chords = Vec::new();
    let mut rest = notes;
    while let Some(first) = rest.first() {
        let belongs = |at: &usize| {
            let from = rest[*at].from;
            let rings = |note: &Note| note.to >= from + STRUM_STEPS;
            from <= first.from + AT_ONCE
                || from < first.from + STRUM_STEPS && rest[..*at].iter().all(rings)
        };
        let count = 1 + (1..rest.len()).take_while(belongs).count();
        let (chord, after) = rest.split_at(count);
        chords.push(chord);
        rest = after;
    }
    chords
}

fn nearest(tick: f64, grid: i32) -> i32 {
    (tick / f64::from(grid)).round() as i32 * grid
}

/// How surprising a note is at this place of a beat with so many.
fn surprise(division: i32, place: i32) -> f64 {
    let share = match (division, place.rem_euclid(division)) {
        (4, 0) => 0.4,
        (4, 2) => 0.3,
        (4, _) => 0.15,
        (8, 0) => 0.3,
        (8, 4) => 0.2,
        (8, 2 | 6) => 0.1,
        (8, _) => 0.075,
        _ => 1.0 / f64::from(division),
    };
    -share.ln()
}

/// A way to divide a beat. A tuplet over two beats is one for each of them.
#[derive(Clone, Copy, PartialEq)]
struct Division {
    /// Between two places, in ticks.
    step: i32,
    unlikely: f64,
    /// Of a tuplet over two beats, which of them this is.
    half: Option<usize>,
}

impl Division {
    fn all(grid: &Grid) -> Vec<Self> {
        // Where bars don't end with a beat, a tuplet could cross the line.
        let fits = |division: i32| division % 4 == 0 || grid.bar() % QUARTER == 0;
        let of_beats = DIVISIONS.into_iter().filter(|(division, _)| fits(*division));
        let of_beats = of_beats.map(|(division, unlikely)| Self {
            step: QUARTER / division,
            unlikely,
            half: None,
        });
        let wide = WIDE_DIVISIONS.into_iter().filter(|_| has_pairs(grid));
        let wide = wide.flat_map(|(division, unlikely)| {
            let step = 2 * QUARTER / division;
            [0, 1].map(|half| Self { step, unlikely: unlikely / 2.0, half: Some(half) })
        });
        of_beats.chain(wide).collect()
    }

    /// How surprising the notes of a beat are, by their ticks.
    fn cost(self, ticks: &[f64], sloppy: f64) -> f64 {
        let mut cost = if ticks.is_empty() { 0.0 } else { self.unlikely };
        let mut last = None;
        for tick in ticks {
            let place = nearest(*tick, self.step);
            let off = (tick - f64::from(place)) / sloppy;
            cost += (0.5 * off * off).min(WORST);
            cost += match self.half {
                None => surprise(QUARTER / self.step, place / self.step),
                Some(_) => (f64::from(QUARTER) / f64::from(self.step)).ln(),
            };
            cost += if last == Some(place) { CLASH } else { 0.0 };
            last = Some(place);
        }
        cost
    }

    /// What it costs to go on with another one in the beat after, if that is possible.
    fn change(self, next: Self) -> Option<f64> {
        let goes_on = self.step == next.step;
        match (self.half, next.half) {
            (Some(0), Some(1)) => goes_on.then_some(0.0),
            (Some(0), _) | (_, Some(1)) => None,
            _ => Some(if goes_on { 0.0 } else { CHANGE }),
        }
    }
}

/// Whether all bars have an even number of beats, so that every second beat from the start of the
/// take's first bar can start a tuplet over two of them.
fn has_pairs(grid: &Grid) -> bool {
    grid.bar() % (2 * QUARTER) == 0
}

/// How a beat was played: the steps into which it is divided, and how late it is, in ticks.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Beat {
    step: i32,
    late: f64,
}

/// Which beat a place belongs to. Shortly before a beat, a note belongs to it.
fn beat_of(tick: f64) -> i32 {
    const EARLY: f64 = 1.0 / 16.0;
    (tick / f64::from(QUARTER) + EARLY).floor() as i32
}

/// The beats of a take, by the ticks of its notes: divided into what the notes are close to, unless
/// something simpler, or what the beats around have, is about as close. The beats may come early or
/// late, as long as that changes slowly.
fn find_beats(starts: &[f64], grid: &Grid) -> Vec<Beat> {
    /// How many steps of drift there can be from one beat to the next.
    const JUMP: usize = 5;
    let Some(last) = starts.last() else { return Vec::new() };
    let divisions = Division::all(grid);
    let quarter = f64::from(QUARTER);
    let in_ticks = |seconds: f64| seconds * grid.tempo / 60.0 * quarter;
    let sloppy = in_ticks(SLOPPY);
    let furthest = in_ticks(FURTHEST.0).min(FURTHEST.1 * quarter);
    let reach = (furthest / in_ticks(DRIFT_STEP)) as i32;
    let drifts: Vec<f64> =
        (-reach..=reach).map(|step| f64::from(step) * in_ticks(DRIFT_STEP)).collect();
    let mut count = (beat_of(last + furthest) + 1).max(1) as usize;
    // A tuplet over two beats may only have notes in the first.
    count += if has_pairs(grid) { count % 2 } else { 0 };
    // The first note of a beat if everything is this late.
    let first_of = |beat: usize, late: f64| match beat {
        0 => 0,
        _ => starts.partition_point(|tick| beat_of(tick - late) < beat as i32),
    };
    // The cheapest way to each division at each drift, and for each beat from where it comes.
    let (kinds, all) = (divisions.len(), divisions.len() * drifts.len());
    let mut totals = vec![0.0; all];
    let mut origins: Vec<Vec<usize>> = Vec::with_capacity(count);
    let mut firsts: Vec<usize> = vec![0; drifts.len()];
    for beat in 0..count {
        let nexts: Vec<usize> = drifts.iter().map(|late| first_of(beat + 1, *late)).collect();
        let mut origin = vec![0; all];
        let mut reached = vec![f64::INFINITY; all];
        for (drift, late) in drifts.iter().enumerate() {
            let ticks: Vec<f64> =
                starts[firsts[drift]..nexts[drift]].iter().map(|tick| tick - late).collect();
            let off = late / in_ticks(DRIFT_USUAL);
            for (kind, division) in divisions.iter().enumerate() {
                if division.half.is_some_and(|half| half != beat % 2) {
                    continue;
                }
                let at = drift * kinds + kind;
                let mut best = (0, if beat == 0 { 0.0 } else { f64::INFINITY });
                let near = drift.saturating_sub(JUMP)..(drift + JUMP + 1).min(drifts.len());
                // No note may be in both beats or in none.
                for other in near.filter(|other| beat > 0 && firsts[*other] == firsts[drift]) {
                    let drifted = other.abs_diff(drift) as f64 * DRIFT_CHANGE;
                    for (last, before) in divisions.iter().enumerate() {
                        let Some(change) = before.change(*division) else { continue };
                        let from = other * kinds + last;
                        let total = totals[from] + change + drifted;
                        best = if total < best.1 { (from, total) } else { best };
                    }
                }
                origin[at] = best.0;
                reached[at] = best.1 + 0.5 * off * off + division.cost(&ticks, sloppy);
            }
        }
        origins.push(origin);
        totals = reached;
        firsts = nexts;
    }
    let mut at = (0..all).min_by(|a, b| totals[*a].total_cmp(&totals[*b])).unwrap_or_default();
    let mut beats: Vec<Beat> = Vec::with_capacity(count);
    for origin in origins.iter().rev() {
        beats.push(Beat { step: divisions[at % kinds].step, late: drifts[at / kinds] });
        at = origin[at];
    }
    beats.reverse();
    beats
}

/// Puts the notes on the grid. A note that rings until about the next one lasts until there. Also
/// returns the step of the grid in each beat with a note, in ticks.
fn write_down(notes: &[Note], grid: &Grid) -> (Vec<Written>, Vec<i32>) {
    let chords = chords(notes);
    let start = |chord: &&[Note]| grid.tick(chord[0].from as f64 * f64::from(STEP) - LATE);
    // What most of its notes last, as one string may ring on.
    let end = |chord: &[Note]| {
        let mut ends: Vec<usize> = chord.iter().map(|note| note.to).collect();
        ends.sort_unstable();
        grid.tick(ends[ends.len() / 2] as f64 * f64::from(STEP)).max(0.0)
    };
    let starts: Vec<f64> = chords.iter().map(start).collect();
    let beats = find_beats(&starts, grid);
    // The beat of each start, and which beats have any.
    let mut own_beats = Vec::with_capacity(starts.len());
    let mut has_notes = vec![false; beats.len()];
    for tick in &starts {
        let from = own_beats.last().copied().unwrap_or(0);
        let is_in = |beat: &usize| beat_of(tick - beats[*beat].late) <= *beat as i32;
        let beat = (from..beats.len()).find(is_in).unwrap_or(beats.len().saturating_sub(1));
        has_notes[beat] = true;
        own_beats.push(beat);
    }
    // Where nothing starts, no tuplet is needed for a note to end in.
    let step = |beat: usize| match has_notes.get(beat) {
        Some(true) => beats[beat].step,
        _ => SIXTEENTH,
    };
    let mut written: Vec<Written> = Vec::new();
    let mut count = 0;
    for ((chord, tick), beat) in chords.iter().zip(&starts).zip(own_beats) {
        let late = beats[beat].late;
        let first = count;
        count += chord.len();
        let from = nearest(tick - late, step(beat)).max(0);
        // Two on one place are a slip of the finger or of the finder.
        if written.last().is_some_and(|last| last.from >= from) {
            continue;
        }
        let mut heads: Vec<(i32, Option<i32>, usize)> = chord
            .iter()
            .enumerate()
            .map(|(at, note)| (note.target().round() as i32, note.open, first + at))
            .collect();
        // Once for each pitch, or for each string that it was put on.
        heads.sort_unstable_by_key(|(pitch, open, at)| (*pitch, open.is_none(), *open, *at));
        heads.dedup_by(|next, last| next.0 == last.0 && (next.1.is_none() || next.1 == last.1));
        let end = (end(chord) - late).max(0.0);
        let to = nearest(end, step((end / f64::from(QUARTER)) as usize));
        let shortest = from + step((from / QUARTER) as usize);
        let technique = match chord {
            [note] => note.technique,
            _ => Technique::default(),
        };
        written.push(Written {
            from,
            to: to.max(shortest),
            pitches: heads.iter().map(|head| head.0).collect(),
            notes: heads.iter().map(|head| head.2).collect(),
            opens: heads.iter().map(|head| head.1).collect(),
            technique,
        });
    }
    for at in 1..written.len() {
        let next = written[at].from;
        let last = &mut written[at - 1];
        // Short breaks between notes aren't rests.
        last.to = if last.to + SIXTEENTH >= next { next } else { last.to };
    }
    let steps = (0..beats.len()).map(step).collect();
    (written, steps)
}

/// Where a note is played: the string, counted from the lowest, and the fret. None if there is no
/// place for it.
type Place = Option<(usize, i32)>;

/// A way to play a note or a chord, and the fret the first finger is at.
#[derive(Clone, Debug, PartialEq)]
struct Shape {
    places: Vec<Place>,
    hand: i32,
}

impl Shape {
    fn grip(&self) -> Grip<'_> {
        Grip { places: &self.places, hand: self.hand }
    }

    fn string(&self) -> usize {
        self.places.iter().flatten().map(|(string, _)| *string).next().unwrap_or(0)
    }

    /// How unusual it is, wherever the hand came from. These numbers and those of `change` are
    /// learned from 186 tabs and four of the guitarists in GuitarSet. For other artists they put
    /// 76% of the notes on the string they are written on, for two other guitarists 70% of single
    /// lines and 82% of chords on the string they were played on.
    fn cost(&self) -> f64 {
        let places = || self.places.iter().flatten();
        let each = places().map(|(_, fret)| {
            let usual = match fret {
                0 if self.hand > 4 => 0.248,
                0 => -0.125,
                1..=4 => -0.121,
                5..=7 => -0.114,
                8..=9 => -0.078,
                10..=12 => -0.012,
                13..=15 => 0.042,
                16..=19 => 0.143,
                _ => 0.265,
            };
            let stretch = match fret - self.hand {
                3 => 0.420,
                REACH => 0.208,
                _ => 0.0,
            };
            usual + stretch
        });
        // Strings in between have to be muted.
        let skipped = places()
            .zip(places().skip(1))
            .map(|(a, b)| b.0.abs_diff(a.0).saturating_sub(1))
            .sum::<usize>();
        // One finger can hold the lowest fret on several strings, the others take one each.
        let fingers = places().filter(|(_, fret)| *fret > self.hand).count()
            + usize::from(places().any(|(_, fret)| *fret == self.hand));
        each.sum::<f64>() + 0.225 * skipped as f64 + 1.286 * fingers.saturating_sub(4) as f64
            - 0.013 * f64::from(self.hand)
    }

    /// How unusual it is to go on to this one.
    fn change(&self, next: &Self) -> f64 {
        let moved = f64::from((self.hand - next.hand).abs());
        let shift = if moved > 0.0 { 0.051 * moved - 0.032 } else { 0.0 };
        shift + 0.036 * self.string().abs_diff(next.string()) as f64
    }
}

/// All ways to play a chord, each note on a string above the one before. A fretted note is within
/// reach of the hand, an open one is played with the hand anywhere.
fn shapes(pitches: &[i32], strings: &[i32]) -> Vec<Shape> {
    fn add(pitches: &[i32], strings: &[i32], from: usize, shape: &mut Shape, all: &mut Vec<Shape>) {
        let Some((pitch, rest)) = pitches.split_first() else {
            return all.push(shape.clone());
        };
        for (string, open) in strings.iter().enumerate().skip(from) {
            let fret = pitch - open;
            let is_near = (shape.hand..=shape.hand + REACH).contains(&fret);
            if fret == 0 || is_near && fret <= HIGHEST_FRET {
                shape.places.push(Some((string, fret)));
                add(rest, strings, string + 1, shape, all);
                shape.places.pop();
            }
        }
    }
    let mut all = Vec::new();
    for hand in 1..=HIGHEST_HAND {
        let mut shape = Shape { places: Vec::new(), hand };
        add(pitches, strings, 0, &mut shape, &mut all);
    }
    all
}

/// Keeps the notes that were put on a string by hand there.
fn hold(shapes: &mut Vec<Shape>, held: &[Place]) {
    let fits = |shape: &Shape| {
        held.iter().zip(&shape.places).all(|(held, place)| held.is_none() || held == place)
    };
    if shapes.iter().any(fits) {
        return shapes.retain(fits);
    }
    // No hand is known to play this, but it was asked for. Others make room on the string.
    for shape in shapes {
        let is_free = |(string, _): &(usize, i32)| held.iter().flatten().all(|x| x.0 != *string);
        for (held, place) in held.iter().zip(&mut shape.places) {
            *place = held.or(place.filter(is_free));
        }
    }
}

/// The strings and frets of each note or chord, so that the hand moves little. What the instrument
/// or a hand can't play is left out, the highest note first.
///
/// `near` is a fret that the first finger should stay around, or none for wherever such notes are
/// usually played.
fn find_frets(
    written: &[Written],
    strings: &[i32],
    near: Option<i32>,
    tempo: f64,
) -> Vec<Vec<Place>> {
    let playable: Vec<Vec<Shape>> = written
        .iter()
        .map(|Written { pitches, opens, .. }| {
            let held: Vec<Place> = pitches
                .iter()
                .zip(opens)
                .map(|(pitch, open)| {
                    let string = strings.iter().position(|string| Some(*string) == *open)?;
                    let fret = pitch - strings[string];
                    (0..=HIGHEST_FRET).contains(&fret).then_some((string, fret))
                })
                .collect();
            let has = |pitch: &i32| {
                strings.iter().any(|open| (0..=HIGHEST_FRET).contains(&(pitch - open)))
            };
            let mut kept: Vec<usize> =
                (0..pitches.len()).filter(|index| has(&pitches[*index])).collect();
            loop {
                let chosen: Vec<i32> = kept.iter().map(|index| pitches[*index]).collect();
                let mut found = shapes(&chosen, strings);
                if found.is_empty() {
                    kept.pop();
                    continue;
                }
                for shape in &mut found {
                    let mut places = vec![None; pitches.len()];
                    kept.iter()
                        .zip(&shape.places)
                        .for_each(|(index, place)| places[*index] = *place);
                    shape.places = places;
                }
                hold(&mut found, &held);
                return found;
            }
        })
        .collect();
    // The cheapest way to each shape of each chord, and where it came from.
    let mut ways: Vec<Vec<(f64, usize)>> = Vec::new();
    for (index, shapes) in playable.iter().enumerate() {
        let Technique { bend, vibrato, .. } = written[index].technique;
        let costs = shapes.iter().map(|shape| {
            let is_open = shape.places.iter().flatten().any(|(_, fret)| *fret == 0);
            let is_impossible = is_open && (bend.is_some() || vibrato);
            let hold =
                near.map_or_else(|| shape.cost(), |near| shape.grip().cost(near, strings.len()));
            let cost = hold + if is_impossible { IMPOSSIBLE } else { 0.0 };
            let Some(before) = index.checked_sub(1) else { return (cost, 0) };
            let from = playable[before].iter().zip(&ways[before]).enumerate();
            let slides = written[before].technique.slide.is_some();
            let ticks = f64::from(written[index].from - written[before].from);
            let seconds = ticks / f64::from(QUARTER) * 60.0 / tempo;
            let costs = from.map(|(at, (last, (cost, _)))| {
                let breaks = slides && last.string() != shape.string();
                let change = match near {
                    Some(_) => last.grip().change(&shape.grip(), seconds),
                    None => last.change(shape),
                };
                (cost + change + if breaks { IMPOSSIBLE } else { 0.0 }, at)
            });
            let best = costs.min_by(|a, b| a.0.total_cmp(&b.0)).expect("chords have shapes");
            (best.0 + cost, best.1)
        });
        let costs = costs.collect();
        ways.push(costs);
    }
    let last = ways
        .last()
        .and_then(|ways| (0..ways.len()).min_by(|a, b| ways[*a].0.total_cmp(&ways[*b].0)));
    let Some(mut at) = last else { return Vec::new() };
    let mut found = Vec::new();
    for (shapes, ways) in playable.iter().zip(&ways).rev() {
        found.push(shapes[at].places.clone());
        at = ways[at].1;
    }
    found.reverse();
    found
}

/// Where each note of a take is played.
#[cfg(test)]
pub(super) fn places_of(
    notes: &[Note],
    strings: &[i32],
    near: Option<i32>,
) -> Vec<Option<(usize, i32)>> {
    let written: Vec<Written> = chords(notes)
        .into_iter()
        .map(|chord| {
            let mut pitches: Vec<i32> =
                chord.iter().map(|note| note.pitch.round() as i32).collect();
            pitches.sort_unstable();
            pitches.dedup();
            let (notes, opens) = (Vec::new(), vec![None; pitches.len()]);
            let from =
                (chord[0].from as f64 * f64::from(super::STEP) * 2.0 * f64::from(QUARTER)) as i32;
            let technique = Technique::default();
            Written { from, to: from, pitches, notes, opens, technique }
        })
        .collect();
    let frets = find_frets(&written, strings, near, 120.0);
    let find = |(chord, (written, places)): (&[Note], (Written, Vec<Place>))| {
        let place = |note: &Note| {
            let at = written.pitches.iter().position(|pitch| *pitch == note.pitch.round() as i32);
            at.and_then(|at| places[at])
        };
        chord.iter().map(place).collect::<Vec<_>>()
    };
    chords(notes).into_iter().zip(written.clone().into_iter().zip(frets)).flat_map(find).collect()
}

/// A note of a tab, in ticks from the start of the bar it is counted from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SheetNote {
    /// Which note of the take it is.
    pub note: usize,
    pub from: i32,
    pub to: i32,
    /// The string, counted from the lowest, and the fret. None if the instrument doesn't have it.
    pub place: Option<(usize, i32)>,
    /// With a slide only if the next note is on the same string.
    pub technique: Technique,
}

/// A tab to be drawn, with the same notes as the one for other programs.
#[derive(Clone, Debug)]
pub struct Sheet {
    /// Ticks in a beat and a bar.
    pub beat: i32,
    pub bar: i32,
    /// From the first bar with a note.
    pub notes: Vec<SheetNote>,
    pub bars: i32,
    /// Where that bar is, in ticks, and the step of the grid in each beat with a note.
    first: i32,
    steps: Vec<i32>,
}

impl Sheet {
    /// Played around a fret if there is one, as for [`music_xml_near`].
    pub fn new(notes: &[Note], grid: &Grid, strings: &[i32], near: Option<i32>) -> Self {
        let (written, steps) = write_down(notes, grid);
        let frets = find_frets(&written, strings, near, grid.tempo);
        let bar = grid.bar();
        let first = written.first().map_or(0, |note| note.from.div_euclid(bar) * bar);
        let last = written.last().map_or(bar, |note| note.to - first);
        let slides = find_slides(&written, &frets);
        let notes = written.iter().zip(frets).zip(slides).flat_map(|((chord, places), slides)| {
            let (from, to) = (chord.from - first, chord.to - first);
            let places = chord.notes.iter().zip(places);
            let slide = chord.technique.slide.filter(|_| slides);
            let technique = Technique { slide, ..chord.technique };
            places.map(move |(note, place)| SheetNote { note: *note, from, to, place, technique })
        });
        Self {
            beat: 4 * QUARTER / grid.unit,
            bar,
            notes: notes.collect(),
            bars: (last + bar - 1) / bar,
            first,
            steps,
        }
    }

    /// The note on a string at a place.
    pub fn at(&self, tick: i32, string: usize) -> Option<&SheetNote> {
        let is_there = |place: (usize, i32)| place.0 == string;
        self.notes.iter().find(|note| note.from == tick && note.place.is_some_and(is_there))
    }

    /// The fret to start from for a note that was missed: that of the nearest one, first on its
    /// string.
    pub fn likely_fret(&self, tick: i32, string: usize) -> i32 {
        let places = self.notes.iter().filter_map(|note| Some((note.from, note.place?)));
        let nearest = places.min_by_key(|(from, place)| {
            let other = if place.0 == string { 0 } else { self.beat };
            (from - tick).abs() + other
        });
        nearest.map_or(0, |(_, (_, fret))| fret)
    }

    /// The nearest place that a note can be at.
    pub fn nearest(&self, tick: i32) -> i32 {
        let tick = (tick + self.first).max(0);
        let beat = (tick / QUARTER) as usize;
        let step = self.steps.get(beat).copied().unwrap_or(SIXTEENTH);
        nearest(f64::from(tick), step) - self.first
    }

    /// Where a moment of the take is, in ticks.
    pub fn tick(&self, grid: &Grid, seconds: f64) -> i32 {
        grid.tick(seconds).round() as i32 - self.first
    }

    /// The moment in the take of a place in ticks.
    pub fn seconds(&self, grid: &Grid, tick: i32) -> f64 {
        grid.seconds(f64::from(tick + self.first))
    }
}

/// How many ticks belong together where the grid has this step: a beat, or two for a tuplet over both.
fn span(step: i32) -> i32 {
    if QUARTER % step == 0 { QUARTER } else { 2 * QUARTER }
}

/// The parts of a stretch that can be written as one note each: whole beats together, and what is
/// left of others by itself, in steps of what the beat is divided into.
fn pieces(from: i32, to: i32, step: impl Fn(i32) -> i32) -> Vec<(i32, i32)> {
    let mut pieces = Vec::new();
    let mut at = from;
    while at < to {
        let mut end = at;
        while end - at < 4 * QUARTER {
            let span = span(step(end.div_euclid(QUARTER)));
            if end.rem_euclid(span) != 0 || end + span > to.min(at + 4 * QUARTER) {
                break;
            }
            end += span;
        }
        if end == at {
            let step = step(at.div_euclid(QUARTER));
            let span = span(step);
            let steps = (((at.div_euclid(span) + 1) * span).min(to) - at) / step;
            end += [6, 4, 3, 2].into_iter().find(|count| *count <= steps).unwrap_or(1) * step;
        }
        pieces.push((at, end));
        at = end;
    }
    pieces
}

/// The step of a beat where notes and rests start and end at these places.
fn step_of(places: &[i32], beat: i32, has_pairs: bool) -> i32 {
    let fits_all = |places: &[i32], step: i32| places.iter().all(|place| place % step == 0);
    let within = |from: i32, length: i32| -> Vec<i32> {
        let places = places.iter().map(|place| place - from * QUARTER);
        places.filter(|place| (0..length).contains(place)).collect()
    };
    // Over two beats, if nothing is on the second of them.
    let pair = within(beat - beat.rem_euclid(2), 2 * QUARTER);
    if has_pairs && pair.iter().any(|place| *place != 0) && !pair.contains(&QUARTER) {
        let steps = WIDE_DIVISIONS.map(|(division, _)| 2 * QUARTER / division);
        if let Some(step) = steps.into_iter().find(|step| fits_all(&pair, *step)) {
            return step;
        }
    }
    let own = within(beat, QUARTER);
    let steps = [8, 3, 6, 5, 7].map(|division| QUARTER / division);
    steps.into_iter().find(|step| fits_all(&own, *step)).unwrap_or(1)
}

/// So many notes in the time of so many of this type.
type Tuplet = (i32, i32, &'static str);

/// The type of a note, whether it has a dot, and the tuplet it is part of.
fn value(length: i32, step: i32) -> (&'static str, bool, Option<Tuplet>) {
    const TYPES: [&str; 6] = ["32nd", "16th", "eighth", "quarter", "half", "whole"];
    let (tuplet, thirty_seconds) = match QUARTER / step {
        // Whole beats are never in a tuplet.
        _ if length % QUARTER == 0 => (None, length / (QUARTER / 8)),
        _ if span(step) > QUARTER => match 2 * QUARTER / step {
            3 => (Some((3, 2, "quarter")), 8 * length / step),
            division => (Some((division, 4, "eighth")), 4 * length / step),
        },
        3 => (Some((3, 2, "eighth")), 4 * length / step),
        division @ 5..=7 => (Some((division, 4, "16th")), 2 * length / step),
        _ => (None, length / step),
    };
    let has_dot = thirty_seconds % 3 == 0;
    let plain = if has_dot { thirty_seconds / 3 * 2 } else { thirty_seconds };
    (TYPES[(plain.max(1).ilog2() as usize).min(5)], has_dot, tuplet)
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

/// Which notes slide into the next one: only on the same string, and without a break.
fn find_slides(written: &[Written], frets: &[Vec<Place>]) -> Vec<bool> {
    let mut slides: Vec<_> = written
        .windows(2)
        .zip(frets.windows(2))
        .map(|(notes, places)| {
            let pitch = notes[0].technique.slide;
            let string = |places: &[Place]| places.first().copied().flatten().map(|place| place.0);
            let is_whole = notes[0].to == notes[1].from
                && pitch.is_some_and(|pitch| {
                    notes[0].pitches != [pitch] && notes[1].pitches == [pitch]
                });
            let is_one_string = string(&places[0]).is_some_and(|x| string(&places[1]) == Some(x));
            is_whole && is_one_string
        })
        .collect();
    slides.push(false);
    slides
}

/// The tab, and how many notes the instrument doesn't have.
pub fn music_xml(notes: &[Note], grid: &Grid, strings: &[i32]) -> (String, usize) {
    music_xml_near(notes, grid, strings, None)
}

/// The same, played around a fret if there is one. See [`super::hand`].
pub fn music_xml_near(
    notes: &[Note],
    grid: &Grid,
    strings: &[i32],
    near: Option<i32>,
) -> (String, usize) {
    let (written, _) = write_down(notes, grid);
    let frets = find_frets(&written, strings, near, grid.tempo);
    let missing = frets.iter().flatten().filter(|place| place.is_none()).count();
    let slides = find_slides(&written, &frets);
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
        let places: Vec<i32> = parts.iter().flat_map(|(from, to, _)| [*from, *to]).collect();
        let step = |beat: i32| step_of(&places, beat, has_pairs(grid));
        let pieces: Vec<(i32, i32, Option<usize>)> = parts
            .into_iter()
            .flat_map(|(from, to, note)| {
                pieces(from, to, step).into_iter().map(move |(from, to)| (from, to, note))
            })
            .collect();
        for (from, to, note) in pieces {
            let step = step(from.div_euclid(QUARTER));
            let (kind, has_dot, tuplet) = value(to - from, step);
            // Tuplets fill their beats, as no note is written across those beside them.
            let opens = tuplet.is_some() && from.rem_euclid(span(step)) == 0;
            let closes = tuplet.is_some() && to.rem_euclid(span(step)) == 0;
            let ties = note.map_or((false, false), |index| {
                (from > written[index].from, to < written[index].to)
            });
            let techniques = note
                .map_or(String::new(), |index| write_techniques(&written, &slides, index, ties));
            // A rest, or every note of the chord, with what is written once at the first.
            let heads: Vec<Option<(i32, Place)>> = note.map_or(vec![None], |index| {
                let notes = written[index].pitches.iter().zip(&frets[index]);
                notes.map(|(pitch, place)| Some((*pitch, *place))).collect()
            });
            for (number, head) in heads.into_iter().enumerate() {
                put(format_args!("<note>{}", if number > 0 { "<chord/>" } else { "" }));
                if let Some((pitch, _)) = head {
                    let (step, alter, octave) = spell(pitch);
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
                if let Some((count, instead, kind)) = tuplet {
                    put(format_args!(
                        "<time-modification><actual-notes>{count}</actual-notes>\
                         <normal-notes>{instead}</normal-notes><normal-type>{kind}</normal-type>\
                         </time-modification>"
                    ));
                }
                let (opens, closes) = (opens && number == 0, closes && number == 0);
                let place = head.and_then(|(_, place)| place);
                if ties.0 || ties.1 || opens || closes || place.is_some() {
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
                    if let Some((string, fret)) = place {
                        // They count from the highest.
                        let string = strings.len() - string;
                        put(format_args!(
                            "<technical><string>{string}</string><fret>{fret}</fret></technical>\
                             {techniques}"
                        ));
                    }
                    put(format_args!("</notations>"));
                }
                if note.is_some_and(|index| written[index].technique.vibrato) {
                    // Where Guitar Pro looks for it.
                    put(format_args!("<?GP <root><vibrato type=\"Slight\"/></root>?>"));
                }
                put(format_args!("</note>\n"));
            }
        }
        put(format_args!("</measure>\n"));
    }
    put(format_args!("</part>\n</score-partwise>\n"));
    (xml, missing)
}

/// How a single note is played, for one of the parts it is written in, which are tied to the part
/// before and after.
fn write_techniques(
    written: &[Written],
    slides: &[bool],
    index: usize,
    ties: (bool, bool),
) -> String {
    let mut text = String::new();
    let Technique { bend, vibrato, .. } = written[index].technique;
    if let Some(bend) = bend.filter(|_| !ties.0) {
        let steps = bend.steps;
        text += &format!("<technical><bend><bend-alter>{steps}</bend-alter></bend>");
        if bend.released {
            text += &format!("<bend><bend-alter>-{steps}</bend-alter><release/></bend>");
        }
        text += "</technical>";
    }
    let mut slide = |end: &str| {
        text += &format!("<slide line-type=\"solid\" number=\"1\" type=\"{end}\"/>");
    };
    // The last part goes on to the first one of the next note.
    if index > 0 && slides[index - 1] && !ties.0 {
        slide("stop");
    }
    if slides[index] && !ties.1 {
        slide("start");
    }
    if vibrato {
        text += "<ornaments><wavy-line type=\"start\"/><wavy-line type=\"stop\"/></ornaments>";
    }
    text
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
        write_down(notes, &GRID)
            .0
            .iter()
            .map(|note| (note.pitches[0], note.from, note.to))
            .collect()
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
            (52, 0, 420),
            (55, 420, 630),
            (57, 630, 840),
            (59, 840, 1120),
            (62, 1120, 1400),
            (64, 1400, 1680),
            (52, 2520, 5040),
        ];
        assert_eq!(ticks(&notes), expected);
    }

    /// Four beats of each kind, played by a hand that is off by about 10 ms. A dozen takes, as
    /// seven or eight notes in a beat are hard to tell apart at 150, where they are 50 ms apart.
    #[test]
    fn each_beat_gets_the_tuplet_that_was_played() {
        for (tempo, least) in [(80.0, 99), (120.0, 99), (150.0, 95)] {
            let grid = Grid::new(tempo, 0.0, 4, 4).unwrap();
            let kinds = [4, 5, 2, 3, 1, 6, 8, 5, 4, 7];
            let (mut right, mut all) = (0, 0);
            for take in 1..=12 {
                let mut seed = take * 7_919u32;
                let mut random = || {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    f64::from(seed >> 16) / 65_536.0
                };
                let (mut notes, mut expected) = (Vec::new(), Vec::new());
                for beat in 0..4 * kinds.len() {
                    let count = kinds[beat / 4];
                    for at in 0..count {
                        let off = 0.020 * (random() + random() + random() - 1.5);
                        let start = |at: i32| {
                            (beat as f64 + f64::from(at) / f64::from(count)) * 60.0 / tempo
                        };
                        let step = |seconds: f64| (seconds / f64::from(STEP)).max(0.0) as usize;
                        let from = step(start(at) + LATE + off);
                        notes.push(Note::new(from, step(start(at + 1) - 0.005), 50.0 + at as f32));
                        expected.push(beat as i32 * QUARTER + at * (QUARTER / count));
                    }
                }
                let written = write_down(&notes, &grid).0;
                right += written.iter().filter(|note| expected.contains(&note.from)).count();
                all += expected.len();
            }
            assert!(right * 100 >= all * least, "{right} of {all} at {tempo}");
        }
    }

    #[test]
    fn tuplets_go_over_two_beats() {
        let mut seed = 5u32;
        let mut random = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            f64::from(seed >> 16) / 65_536.0
        };
        for tempo in [80.0, 120.0, 150.0] {
            let grid = Grid::new(tempo, 0.0, 4, 4).unwrap();
            // Notes in each half of a bar.
            let kinds = [5, 5, 5, 5, 4, 4, 8, 8, 3, 3, 3, 3, 5, 5, 6, 6, 10, 10, 2, 2, 7, 7, 7, 7];
            let (mut notes, mut expected) = (Vec::new(), Vec::new());
            for (half, count) in kinds.into_iter().enumerate() {
                for at in 0..count {
                    let off = 0.020 * (random() + random() + random() - 1.5);
                    let start = 2.0 * (half as f64 + f64::from(at) / f64::from(count));
                    let step = |quarters: f64, off: f64| {
                        ((quarters * 60.0 / tempo + off) / f64::from(STEP)).max(0.0) as usize
                    };
                    let to = step(start + 2.0 / f64::from(count), -0.005);
                    notes.push(Note::new(step(start, LATE + off), to, 50.0 + at as f32));
                    expected.push(half as i32 * 2 * QUARTER + at * (2 * QUARTER / count));
                }
            }
            let found: Vec<i32> =
                write_down(&notes, &grid).0.iter().map(|note| note.from).collect();
            let right = found.iter().filter(|from| expected.contains(from)).count();
            assert!(right * 100 >= expected.len() * 97, "{tempo}: {right} of {}", expected.len());
            let (xml, _) = music_xml(&notes, &grid, &STANDARD);
            let first_bar = xml.split("</measure>").next().unwrap();
            assert_eq!(first_bar.matches("<actual-notes>5<").count(), 10);
            assert_eq!(first_bar.matches("<type>eighth<").count(), 10);
        }
    }

    #[test]
    fn playing_may_run_ahead_and_drag() {
        let mut seed = 3u32;
        let mut random = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            f64::from(seed >> 16) / 65_536.0
        };
        // Ten notes in each bar, then sixteenths, then triplets, around a click that is 60 ms
        // early at times and 60 ms late at others.
        let grid = Grid::new(120.0, 0.0, 4, 4).unwrap();
        let (mut notes, mut expected) = (Vec::new(), Vec::new());
        for bar in 0..12 {
            let count = [10, 16, 12][bar / 4];
            for at in 0..count {
                let start = 2.0 * (bar as f64 + f64::from(at) / f64::from(count));
                let off = 0.060 * (start / 14.0 * std::f64::consts::TAU).sin()
                    + 0.020 * (random() + random() + random() - 1.5);
                let step = |seconds: f64| (seconds / f64::from(STEP)).max(0.0) as usize;
                let to = step(start + off + 2.0 / f64::from(count) - 0.005);
                notes.push(Note::new(step(start + off + LATE), to, 50.0 + at as f32));
                expected.push(bar as i32 * grid.bar() + at * (grid.bar() / count));
            }
        }
        let found: Vec<i32> = write_down(&notes, &grid).0.iter().map(|note| note.from).collect();
        let right = found.iter().filter(|from| expected.contains(from)).count();
        assert!(right * 100 >= expected.len() * 97, "{right} of {}", expected.len());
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
                let length = 0.09 + 1.2 * random() * random();
                notes.push((40 + (30.0 * random()) as i32, at, at + length));
                at += length + if random() > 0.7 { random() } else { 0.0 };
            }
            let grid = Grid::new(97.0, 1.3, count, unit).unwrap();
            let (xml, _) = music_xml(&played(&notes, 0.0), &grid, &STANDARD);
            for (number, measure) in xml.split("<measure ").skip(1).enumerate() {
                let mut total = 0;
                let mut in_tuplet = 0;
                for note in measure.split("<note>").skip(1) {
                    let inside = |from: &str| {
                        let start = note.find(from).unwrap() + from.len();
                        note[start..].split('<').next().unwrap()
                    };
                    let length: i32 = inside("<duration>").parse().unwrap();
                    let kind = match inside("<type>") {
                        "whole" => 4 * QUARTER,
                        "half" => 2 * QUARTER,
                        "quarter" => QUARTER,
                        "eighth" => QUARTER / 2,
                        "16th" => QUARTER / 4,
                        _ => QUARTER / 8,
                    };
                    let dotted = if note.contains("<dot/>") { kind * 3 / 2 } else { kind };
                    let is_tuplet = note.contains("<time-modification>");
                    let written = if is_tuplet {
                        let number = |name: &str| inside(name).parse::<i32>().unwrap();
                        dotted * number("<normal-notes>") / number("<actual-notes>")
                    } else {
                        dotted
                    };
                    assert_eq!(length, written, "{count}/{unit}, bar {number}: {note}");
                    in_tuplet += if is_tuplet { length } else { 0 };
                    total += length;
                }
                assert_eq!(total, count * 4 * QUARTER / unit, "{count}/{unit}, bar {number}");
                assert_eq!(
                    in_tuplet % QUARTER,
                    0,
                    "{count}/{unit}, bar {number} has part of a tuplet"
                );
                assert_eq!(
                    measure.matches("<tuplet type=\"start\"").count(),
                    measure.matches("<tuplet type=\"stop\"").count()
                );
            }
        }
    }

    /// The places of chords played one after the other.
    fn frets(chords: &[&[i32]]) -> Vec<Vec<Place>> {
        frets_near(chords, None)
    }

    fn frets_near(chords: &[&[i32]], near: Option<i32>) -> Vec<Vec<Place>> {
        let written = |(at, pitches): (usize, &&[i32])| {
            let from = at as i32 * QUARTER;
            let (notes, opens) = (Vec::new(), vec![None; pitches.len()]);
            let technique = Technique::default();
            Written { from, to: from + QUARTER, pitches: pitches.to_vec(), notes, opens, technique }
        };
        let written: Vec<_> = chords.iter().enumerate().map(written).collect();
        find_frets(&written, &STANDARD, near, 120.0)
    }

    #[test]
    fn frets_are_right_and_stay_in_one_place() {
        // A minor pentatonic from the fifth fret, as nearly everyone plays it.
        let scale = [45, 48, 50, 52, 55, 57, 60, 62, 64, 67, 69, 72].map(|pitch| [pitch]);
        let notes: Vec<&[i32]> = scale.iter().map(|note| &note[..]).collect();
        for (pitch, places) in scale.iter().zip(frets(&notes)) {
            let (string, fret) = places[0].unwrap();
            assert_eq!(STANDARD[string] + fret, pitch[0]);
        }
        let high = frets(&notes[4..]);
        let fretted: Vec<i32> =
            high.iter().map(|places| places[0].unwrap().1).filter(|f| *f > 0).collect();
        let reach = fretted.iter().max().unwrap() - fretted.iter().min().unwrap();
        assert!(reach <= 5, "the hand moves over {reach} frets: {high:?}");
        assert_eq!(frets(&[&[20], &[40]]), [vec![None], vec![Some((0, 0))]]);
        assert!(frets(&[]).is_empty());
    }

    #[test]
    fn the_hand_stays_where_it_is_asked_to() {
        // Two octaves of A major, up and down.
        let up = [45, 47, 49, 50, 52, 54, 56, 57, 59, 61, 62, 64, 66, 68, 69];
        let scale: Vec<[i32; 1]> = up.iter().chain(up.iter().rev()).map(|x| [*x]).collect();
        let notes: Vec<&[i32]> = scale.iter().map(|note| &note[..]).collect();
        let usual = |near| {
            let mut found: Vec<i32> =
                frets_near(&notes, Some(near)).iter().map(|places| places[0].unwrap().1).collect();
            found.sort_unstable();
            (found[0], found[found.len() / 2], found[found.len() - 1])
        };
        let (lowest, _, highest) = usual(1);
        assert!(lowest == 0 && highest <= 5, "{lowest} to {highest} in the open position");
        assert!((3..=8).contains(&usual(5).1) && usual(8).1 > usual(1).1, "{:?}", usual(8));
        // What was put on a string by hand stays there, and what has no place still has none.
        assert_eq!(frets_near(&[&[20], &[40]], Some(5)), [vec![None], vec![Some((0, 0))]]);
    }

    #[test]
    fn chords_get_the_shapes_hands_know() {
        let shape = |pitches: &[i32]| -> Vec<(usize, i32)> {
            frets(&[pitches])[0].iter().map(|place| place.unwrap()).collect()
        };
        // Open E, open C, a power chord on F and a barred one on A sharp.
        assert_eq!(
            shape(&[40, 47, 52, 56, 59, 64]),
            [(0, 0), (1, 2), (2, 2), (3, 1), (4, 0), (5, 0)]
        );
        assert_eq!(shape(&[48, 52, 55, 60, 64]), [(1, 3), (2, 2), (3, 0), (4, 1), (5, 0)]);
        assert_eq!(shape(&[41, 48, 53]), [(0, 1), (1, 3), (2, 3)]);
        let barred = shape(&[46, 53, 58, 62, 65]);
        let low = [(1, 1), (2, 3), (3, 3), (4, 3), (5, 1)];
        assert!(barred == low || barred == [(0, 6), (1, 8), (2, 8), (3, 7), (4, 6)]);
        // Three low notes no two hands could hold keep what one can.
        assert_eq!(frets(&[&[40, 41, 42]])[0], [Some((0, 0)), None, None]);
    }

    #[test]
    fn a_strum_is_one_chord_and_each_of_its_notes_is_written() {
        let strum = |quarters: f64, pitches: &[i32]| -> Vec<Note> {
            let each = pitches.iter().enumerate();
            each.flat_map(|(index, pitch)| {
                let from = quarters + index as f64 * 0.02;
                played(&[(*pitch, from, from + 0.9)], 0.0)
            })
            .collect()
        };
        let mut notes = strum(0.0, &[41, 48, 53]);
        notes.extend(strum(1.0, &[46, 53, 58]));
        let (written, _) = write_down(&notes, &GRID);
        let pitches: Vec<&[i32]> = written.iter().map(|chord| &chord.pitches[..]).collect();
        assert_eq!(pitches, [[41, 48, 53], [46, 53, 58]]);
        assert_eq!((written[0].from, written[1].from), (0, QUARTER));
        let (xml, missing) = music_xml(&notes, &GRID, &STANDARD);
        assert_eq!((xml.matches("<chord/>").count(), missing), (4, 0));
        assert_eq!(Sheet::new(&notes, &GRID, &STANDARD, None).notes.len(), 6);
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
    fn techniques_are_written_once_and_slides_have_both_ends() {
        use crate::takes::technique::Bend;

        // The first one goes over the bar and is written in two parts.
        let mut notes =
            played(&[(64, 3.0, 5.0), (66, 5.0, 6.0), (69, 6.0, 7.0), (62, 7.0, 8.0)], 0.0);
        notes[0].technique.slide = Some(66);
        notes[1].technique.bend = Some(Bend { steps: 2, released: true });
        notes[2].technique.vibrato = true;
        // It was corrected since, so there is nothing to slide to.
        notes[2].technique.slide = Some(60);
        let (xml, _) = music_xml(&notes, &GRID, &STANDARD);
        let parts: Vec<&str> =
            xml.split("<note>").skip(1).filter(|part| part.contains("<pitch>")).collect();
        let has = |text: &str| -> Vec<usize> {
            (0..parts.len()).filter(|part| parts[*part].contains(text)).collect()
        };
        assert_eq!(parts.len(), 5);
        assert_eq!(has("<slide line-type=\"solid\" number=\"1\" type=\"start\"/>"), [1]);
        assert_eq!(has("<slide line-type=\"solid\" number=\"1\" type=\"stop\"/>"), [2]);
        assert_eq!(has("<bend-alter>2</bend-alter></bend><bend><bend-alter>-2<"), [2]);
        assert_eq!(has("<?GP <root><vibrato type=\"Slight\"/></root>?></note>"), [3]);
        // Both ends are on one string.
        let string = |part: &str| part.split("<string>").nth(1).unwrap().as_bytes()[0];
        assert_eq!(string(parts[1]), string(parts[2]));

        // An open string can't be bent.
        let mut open = played(&[(41, 0.0, 1.0), (45, 1.0, 2.0)], 0.0);
        assert!(music_xml(&open, &GRID, &STANDARD).0.contains("<fret>0</fret>"));
        open[1].technique.bend = Some(Bend { steps: 1, released: false });
        assert!(music_xml(&open, &GRID, &STANDARD).0.contains("<fret>5</fret>"));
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
