//! Tab of a jam that was caught, which knows its tempo but not where its beats are.

use std::f64::consts::TAU;
use std::path::Path;

use super::phrase::{Move, Phrase, Sound};
use super::{Grid, Note, STEP, ear, tab};
use crate::wav;

/// The tempo and time signature it was played to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meter {
    pub tempo: f64,
    pub count: i32,
    pub unit: i32,
}

/// A pause of this many bars starts a new phrase, which needn't be in time with the last one: a jam
/// leaves out long pauses, and nobody counts through them.
const PAUSE_BARS: f64 = 2.0;
/// How much it speaks for a beat that a note starts on each sixteenth of it.
const ON_BEAT: [f64; 4] = [3.0, 0.0, 1.5, 0.0];

/// Finds the beat of each phrase, has the first one start a bar, and moves the phrases together so
/// that no bar between them is empty. Also returns how far each was moved.
fn line_up(notes: &mut [Note], meter: Meter) -> Option<(Grid, Vec<Move>)> {
    let quarter = 60.0 / meter.tempo / f64::from(STEP);
    let late = tab::LATE / f64::from(STEP);
    let bar = 4.0 * f64::from(meter.count) / f64::from(meter.unit);
    let grid = Grid::new(meter.tempo, 0.0, meter.count, meter.unit)?;
    let (mut from, mut next_bar) = (0, 0.0);
    let mut moves = Vec::new();
    while from < notes.len() {
        let mut end = notes[from].to;
        let more = notes[from..].iter().take_while(|note| {
            let goes_on = (note.from as f64) < end as f64 + PAUSE_BARS * bar * quarter;
            end = end.max(note.to);
            goes_on
        });
        let count = more.count().max(1);
        let phrase = &mut notes[from..from + count];
        let start = |note: &Note| (note.from as f64 - late) / quarter;
        let first = start(&phrase[0]);
        // Around a circle, as the end of a sixteenth is next to the start of the next one.
        let (x, y) = phrase.iter().fold((0.0, 0.0), |(x, y), note| {
            let angle = TAU * 4.0 * (start(note) - first);
            (x + angle.cos(), y + angle.sin())
        });
        let first = first + y.atan2(x) / TAU / 4.0;
        // Which sixteenth of a beat the first note is on. The earliest wins a draw.
        let fits = |place: i64| {
            let on = |note: &Note| (4.0 * (start(note) - first)).round() as i64 + place;
            phrase.iter().map(|note| ON_BEAT[on(note).rem_euclid(4) as usize]).sum::<f64>()
        };
        let place = (0..4).rev().max_by(|a, b| fits(*a).total_cmp(&fits(*b))).unwrap_or(0);
        let beat = first - place as f64 / 4.0;
        let moved = |step: usize| {
            ((step as f64 / quarter - beat + next_bar) * quarter).round().max(0.0) as usize
        };
        // A note may be a little early for the bar.
        let bar_start = ((next_bar - 0.125) * quarter).max(0.0) as usize;
        let by = ((next_bar - beat) * quarter).round() as i64;
        moves.push(Move { from: bar_start.min(moved(phrase[0].from)), by });
        for note in &mut *phrase {
            (note.from, note.to) = (moved(note.from), moved(note.to));
        }
        let end = phrase.iter().map(|note| note.to).max().unwrap_or(0) as f64 / quarter;
        next_bar = ((end - 0.25) / bar).ceil().max(next_bar / bar + 1.0) * bar;
        from += count;
    }
    Some((grid, moves))
}

/// A sound file and the notes in it, at least one.
pub fn hear(path: &Path) -> Result<(Sound, Vec<Note>), String> {
    let bytes = std::fs::read(path).map_err(|error| format!("Can't read the sound: {error}"))?;
    let sound = wav::read(&bytes)?;
    let notes = ear::find_notes(&sound.frames, sound.sample_rate);
    if notes.is_empty() {
        return Err("No notes in it.".to_owned());
    }
    let samples = sound.frames.iter().map(|x| 0.5 * (x[0] + x[1])).collect();
    Ok((Sound { samples, rate: sound.sample_rate }, notes))
}

/// The notes of a jam and where they are in the bars.
pub fn find_notes(jam: &Path, meter: Option<Meter>) -> Result<Phrase, String> {
    let (sound, mut notes) = hear(jam)?;
    let meter = meter.unwrap_or(Meter { tempo: 120.0, count: 4, unit: 4 });
    let (grid, moves) =
        line_up(&mut notes, meter).ok_or("This tempo or time can't be written down.")?;
    Ok(Phrase { notes, grid, sound: sound.into(), moves, near: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    const METER: Meter = Meter { tempo: 120.0, count: 4, unit: 4 };

    /// Where the notes are in the bars, in beats.
    fn beats(notes: &[Note]) -> Vec<f64> {
        notes.iter().map(|note| (note.from as f64 * f64::from(STEP) - tab::LATE) * 2.0).collect()
    }

    #[test]
    fn the_phrase_decides_where_the_beat_is() {
        // Eighths at 120 bpm from 1.3 s on, after a first one that comes 30 ms early.
        let mut notes: Vec<Note> =
            (0..16).map(|i| Note::new(260 + 50 * i, 300 + 50 * i, 52.0)).collect();
        notes[0].from -= 6;
        line_up(&mut notes, METER).unwrap();
        for (index, beat) in beats(&notes).into_iter().enumerate().skip(1) {
            let expected = index as f64 * 0.5;
            assert!((beat - expected).abs() < 0.02, "note {index} is on {beat}");
        }
        // A sixteenth before the beat, then quarters: the quarters are the beats.
        let mut notes = vec![Note::new(275, 290, 52.0)];
        notes.extend((0..8).map(|i| Note::new(300 + 100 * i, 390 + 100 * i, 52.0)));
        line_up(&mut notes, METER).unwrap();
        for beat in &beats(&notes)[1..] {
            assert!((beat - beat.round()).abs() < 0.02, "a quarter is on {beat}");
        }
        assert!(line_up(&mut [], METER).is_some());
    }

    #[test]
    fn phrases_out_of_time_each_start_a_bar() {
        // Two bars of quarters, 9.37 s of nothing, and two more.
        let phrase =
            |from: usize| (0..8).map(move |i| Note::new(from + 100 * i, from + 90 + 100 * i, 45.0));
        let played: Vec<Note> = phrase(40).chain(phrase(40 + 800 + 1_874)).collect();
        let mut notes = played.clone();
        let (_, moves) = line_up(&mut notes, METER).unwrap();
        for (now, then) in notes.iter().zip(&played) {
            let last = moves.iter().rfind(|moved| moved.from <= now.from).unwrap();
            assert!((now.from as i64 - last.by).abs_diff(then.from as i64) <= 1, "{last:?}");
        }
        for (index, beat) in beats(&notes).into_iter().enumerate() {
            assert!((beat - index as f64).abs() < 0.02, "note {index} is on {beat}");
        }
    }

    #[test]
    fn a_jam_becomes_a_tab() {
        let folder = std::env::temp_dir().join(format!("mercy jam tab {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let rate = 44_100.0;
        let mut frames = vec![[0.0; 2]; 30_000];
        for pitch in [45, 48, 50, 52, 50, 48, 45, 43] {
            let hz = 440.0 * ((pitch as f32 - 69.0) / 12.0).exp2();
            frames.extend((0..22_050).map(|i| {
                let t = i as f32 / rate;
                let wave = |h: f32| (std::f32::consts::TAU * (h * hz * t).fract()).sin() / h;
                [0.2 * (-4.0 * t).exp() * (wave(1.0) + wave(2.0) + wave(3.0)); 2]
            }));
        }
        let jam = folder.join("Jam 120 BPM 1.wav");
        std::fs::write(&jam, wav::write(rate as u32, &frames)).unwrap();
        let Phrase { notes, grid, .. } = find_notes(&jam, Some(METER)).unwrap();
        assert_eq!(notes.len(), 8);
        let (xml, missing) = tab::music_xml(&notes, &grid, &[40, 45, 50, 55, 59, 64]);
        assert_eq!(missing, 0);
        // Two bars of quarters.
        assert_eq!(xml.matches("<measure ").count(), 2, "{xml}");
        assert_eq!(xml.matches("<duration>840</duration>").count(), 8, "{xml}");
        assert_eq!(xml.matches("<fret>").count(), 8, "{xml}");
        std::fs::write(&jam, wav::write(rate as u32, &vec![[0.0; 2]; 44_100])).unwrap();
        assert!(find_notes(&jam, None).unwrap_err().contains("No notes"));
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Writes tabs of the takes in `MERCY_AUDIO` into `target/jams`, and prints how it went.
    #[test]
    #[ignore = "writes files"]
    fn jam_report() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/jams");
        std::fs::create_dir_all(&folder).unwrap();
        for path in std::env::var("MERCY_AUDIO").expect("WAV files").split(';') {
            let jam = folder.join(Path::new(path).file_name().unwrap());
            std::fs::copy(path, &jam).unwrap();
            let started = std::time::Instant::now();
            let Phrase { notes, grid, .. } = find_notes(&jam, Some(METER)).unwrap();
            let (xml, _) = tab::music_xml(&notes, &grid, &[40, 45, 50, 55, 59, 64]);
            std::fs::write(jam.with_extension("musicxml"), xml).unwrap();
            println!("{:.1} s: {} notes", started.elapsed().as_secs_f32(), notes.len());
        }
    }
}
