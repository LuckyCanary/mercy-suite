//! Tab of a jam that was caught, which knows its tempo but not where its beats are.

use std::f64::consts::TAU;
use std::path::{Path, PathBuf};

use super::{Grid, Note, STEP, Take, tab};
use crate::{files, wav};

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

/// Writes the tab beside the jam, and says what came of it.
pub fn write_tab(
    jam: &Path,
    meter: Option<Meter>,
    strings: &[i32],
) -> Result<(PathBuf, String), String> {
    let bytes = std::fs::read(jam).map_err(|error| format!("Can't read the jam: {error}"))?;
    let sound = wav::read(&bytes)?;
    let notes = Take::new(sound.frames, sound.sample_rate).find_notes();
    if notes.is_empty() {
        return Err("No single notes in it. Chords can't be written as tab yet.".to_owned());
    }
    let meter = meter.unwrap_or(Meter { tempo: 120.0, count: 4, unit: 4 });
    let grid = find_grid(&notes, meter).ok_or("This tempo or time can't be written down.")?;
    let (xml, missing) = tab::music_xml(&notes, &grid, strings);
    let folder = jam.parent().ok_or("There is no folder for it")?;
    let name = format!("{} tab", jam.file_stem().unwrap_or_default().to_string_lossy());
    let path = files::save_new(folder, &name, "musicxml", xml.as_bytes())
        .map_err(|error| format!("Can't save in {}: {error}", folder.display()))?;
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    let text = match missing {
        0 => format!("Tab of {} notes: {file}", notes.len()),
        _ => format!("Tab: {file}. {missing} notes don't fit the tuning."),
    };
    Ok((path, text))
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
    fn a_jam_becomes_a_tab_beside_it() {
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
        let strings = [40, 45, 50, 55, 59, 64];
        let (path, text) = write_tab(&jam, Some(METER), &strings).unwrap();
        assert!(path.ends_with("Jam 120 BPM 1 tab 1.musicxml"), "{}", path.display());
        assert!(text.contains("8 notes"), "{text}");
        let xml = std::fs::read_to_string(path).unwrap();
        // Two bars of quarters, of which the last ends with the sound.
        assert_eq!(xml.matches("<measure ").count(), 2, "{xml}");
        assert_eq!(xml.matches("<duration>12</duration>").count(), 7, "{xml}");
        assert_eq!(xml.matches("<fret>").count(), 8, "{xml}");
        std::fs::write(&jam, wav::write(rate as u32, &vec![[0.0; 2]; 44_100])).unwrap();
        assert!(write_tab(&jam, None, &strings).unwrap_err().contains("No single notes"));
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
            let written = write_tab(&jam, Some(METER), &[40, 45, 50, 55, 59, 64]);
            println!(
                "{:.1} s: {:?}",
                started.elapsed().as_secs_f32(),
                written.map(|(_, text)| text)
            );
        }
    }
}
