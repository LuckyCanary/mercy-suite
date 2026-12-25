//! Tab of a jam that was caught, which knows its tempo but not where its beats are.

use std::f64::consts::TAU;
use std::path::Path;

use super::{Grid, Note, STEP, Take, tab};
use crate::wav;

/// The tempo and time signature it was played to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meter {
    pub tempo: f64,
    pub count: i32,
    pub unit: i32,
}

/// Has the first note start a bar, and moves the grid to where most notes are on it.
fn find_grid(notes: &[Note], meter: Meter) -> Option<Grid> {
    let quarters =
        |note: &Note| (note.from as f64 * f64::from(STEP) - tab::LATE) * meter.tempo / 60.0;
    let first = quarters(notes.first()?);
    // Around a circle, as the end of a sixteenth is next to the start of the next one.
    let (x, y) = notes.iter().fold((0.0, 0.0), |(x, y), note| {
        let angle = TAU * 4.0 * (quarters(note) - first);
        (x + angle.cos(), y + angle.sin())
    });
    let late = y.atan2(x) / TAU / 4.0;
    let bar = 4.0 * f64::from(meter.count) / f64::from(meter.unit);
    Grid::new(meter.tempo, (-first - late).rem_euclid(bar), meter.count, meter.unit)
}

/// The notes of a jam and where they are in the bars.
pub fn find_notes(jam: &Path, meter: Option<Meter>) -> Result<(Vec<Note>, Grid), String> {
    let bytes = std::fs::read(jam).map_err(|error| format!("Can't read the jam: {error}"))?;
    let sound = wav::read(&bytes)?;
    let notes = Take::new(sound.frames, sound.sample_rate).find_notes();
    if notes.is_empty() {
        return Err("No single notes in it. Chords can't be written as tab yet.".to_owned());
    }
    let meter = meter.unwrap_or(Meter { tempo: 120.0, count: 4, unit: 4 });
    let grid = find_grid(&notes, meter).ok_or("This tempo or time can't be written down.")?;
    Ok((notes, grid))
}

#[cfg(test)]
mod tests {
    use super::*;

    const METER: Meter = Meter { tempo: 120.0, count: 4, unit: 4 };

    #[test]
    fn the_first_note_starts_a_bar_and_the_rest_decide_the_grid() {
        // Eighths at 120 bpm from 1.3 s on, after a first one that comes 30 ms early.
        let mut notes: Vec<Note> =
            (0..16).map(|i| Note::new(260 + 50 * i, 300 + 50 * i, 52.0)).collect();
        notes[0].from -= 6;
        let grid = find_grid(&notes, METER).unwrap();
        for (index, note) in notes.iter().enumerate().skip(1) {
            let beat = grid.beat + (note.from as f64 * f64::from(STEP) - tab::LATE) * 2.0;
            let expected = index as f64 * 0.5;
            let off = (beat - expected + 2.0).rem_euclid(4.0) - 2.0;
            assert!(off.abs() < 0.02, "note {index} is off by {off} beats");
        }
        assert_eq!(find_grid(&[], METER), None);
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
        let (notes, grid) = find_notes(&jam, Some(METER)).unwrap();
        assert_eq!(notes.len(), 8);
        let (xml, missing) = tab::music_xml(&notes, &grid, &[40, 45, 50, 55, 59, 64]);
        assert_eq!(missing, 0);
        // Two bars of quarters, of which the last ends with the sound.
        assert_eq!(xml.matches("<measure ").count(), 2, "{xml}");
        assert_eq!(xml.matches("<duration>12</duration>").count(), 7, "{xml}");
        assert_eq!(xml.matches("<fret>").count(), 8, "{xml}");
        std::fs::write(&jam, wav::write(rate as u32, &vec![[0.0; 2]; 44_100])).unwrap();
        assert!(find_notes(&jam, None).unwrap_err().contains("No single notes"));
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Writes tabs of the takes in `EIGHTFOLD_AUDIO` into `target/jams`, and prints how it went.
    #[test]
    #[ignore = "writes files"]
    fn jam_report() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/jams");
        std::fs::create_dir_all(&folder).unwrap();
        for path in std::env::var("EIGHTFOLD_AUDIO").expect("WAV files").split(';') {
            let jam = folder.join(Path::new(path).file_name().unwrap());
            std::fs::copy(path, &jam).unwrap();
            let started = std::time::Instant::now();
            let (notes, grid) = find_notes(&jam, Some(METER)).unwrap();
            let (xml, _) = tab::music_xml(&notes, &grid, &[40, 45, 50, 55, 59, 64]);
            std::fs::write(jam.with_extension("musicxml"), xml).unwrap();
            println!("{:.1} s: {} notes", started.elapsed().as_secs_f32(), notes.len());
        }
    }
}
