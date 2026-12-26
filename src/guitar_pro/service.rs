//! Reads a tab for `reaper/Play Along.lua`, which runs `rundll32 "Mercy Suite.vst3",read_tab
//! <request>`. The request is a text file with a line for each of `tab` and `reply` (paths) and
//! `stamp`, which comes back in the first line. The reply is `ok` and lines of words between tabs, as
//! in `write`, or `error` and why. It appears at once, when all is done.

use std::ffi::{CStr, c_char, c_void};
use std::fmt::Write;
use std::path::Path;

use super::{MARK_NAMES, Note, Song};

/// Names can't have tabs or line ends of their own.
fn one_line(text: &str) -> String {
    text.split(char::is_control).collect::<Vec<_>>().join(" ").trim().to_owned()
}

fn marks(note: &Note) -> String {
    let marks = MARK_NAMES.iter().enumerate().filter(|(bit, _)| note.marks >> bit & 1 != 0);
    marks.map(|(_, name)| *name).collect::<Vec<_>>().join(" ")
}

/// Bars and strings count from 1, and places are in quarters.
fn write(song: &Song, stamp: &str) -> String {
    let mut out = format!("ok\t{stamp}\n");
    // Writing to a text can't fail.
    let mut line = |text: std::fmt::Arguments| {
        let _ = out.write_fmt(text);
        out.push('\n');
    };
    line(format_args!("song\t{}\t{}", one_line(&song.title), one_line(&song.artist)));
    for tempo in &song.tempos {
        line(format_args!("tempo\t{:.5}\t{:.4}", tempo.at, tempo.bpm));
    }
    for bar in &song.bars {
        line(format_args!("bar\t{:.5}\t{}\t{}", bar.at, bar.count, bar.unit));
    }
    for section in &song.sections {
        line(format_args!("section\t{:.5}\t{}", section.at, one_line(&section.text)));
    }
    for track in &song.tracks {
        let strings: Vec<String> = track.strings.iter().map(i32::to_string).collect();
        line(format_args!(
            "track\t{}\t{}\t{}\t{}\t{}\t{}",
            track.kind.name(),
            track.program,
            track.capo,
            track.notes.len(),
            strings.join(" "),
            one_line(&track.name)
        ));
        for note in &track.notes {
            line(format_args!(
                "{:.5}\t{:.5}\t{}\t{}\t{}\t{}\t{}",
                note.from,
                note.to,
                note.bar + 1,
                note.string + 1,
                note.fret,
                note.pitch,
                marks(note)
            ));
        }
        for text in &track.texts {
            line(format_args!("text\t{:.5}\t{}", text.at, one_line(&text.text)));
        }
    }
    out
}

fn read(request: &str) -> Result<String, String> {
    let find = |name: &str| {
        let mut lines = request.lines().filter_map(|line| line.split_once('='));
        lines.find(|(key, _)| *key == name).map(|(_, value)| value.trim())
    };
    let path = find("tab").ok_or("The request has no tab.")?;
    Ok(write(&super::open(Path::new(path))?, find("stamp").unwrap_or_default()))
}

/// # Safety
/// `command` has to be a C string, as rundll32 passes it.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn read_tab(
    _window: *mut c_void,
    _program: *mut c_void,
    command: *const c_char,
    _show: i32,
) {
    // SAFETY: the caller passes a C string.
    let command = unsafe { CStr::from_ptr(command) }.to_string_lossy();
    crate::takes::answer(&command, "Something went wrong while reading.", read);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guitar_pro::{Bar, Kind, Mark, Tempo, Track};

    #[test]
    fn a_song_is_written_in_lines() {
        let note = Note { from: 0.5, to: 1.0, bar: 0, string: 5, fret: 3, pitch: 45, marks: 0 };
        let marks = Mark::Bend.bit() | Mark::Trill.bit();
        let song = Song {
            title: "One\ttwo".to_owned(),
            tempos: vec![Tempo { at: 0.0, bpm: 90.0 }],
            bars: vec![Bar { at: 0.0, count: 3, unit: 4 }],
            tracks: vec![Track {
                name: "Lead".to_owned(),
                kind: Kind::Guitar,
                program: 27,
                capo: 2,
                strings: vec![40, 45, 50, 55, 59, 64],
                notes: vec![note.clone(), Note { marks, ..note }],
                ..Track::default()
            }],
            ..Song::default()
        };
        let expected = "ok\t7 8\nsong\tOne two\t\ntempo\t0.00000\t90.0000\nbar\t0.00000\t3\t4\n\
            track\tguitar\t27\t2\t2\t40 45 50 55 59 64\tLead\n\
            0.50000\t1.00000\t1\t6\t3\t45\t\n0.50000\t1.00000\t1\t6\t3\t45\tbend trill\n";
        assert_eq!(write(&song, "7 8"), expected);
    }

    #[test]
    fn a_file_that_cannot_be_read_says_why() {
        let folder = std::env::temp_dir().join(format!("mercy read tab {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = |name: &str| folder.join(name).display().to_string();
        std::fs::write(path("song.gp5"), "no tab at all").unwrap();
        let request = format!("tab={}\nstamp=1\nreply={}\n", path("song.gp5"), path("reply.txt"));
        std::fs::write(path("request.txt"), request).unwrap();
        let command = std::ffi::CString::new(path("request.txt")).unwrap();
        // SAFETY: the command is a C string.
        unsafe { read_tab(std::ptr::null_mut(), std::ptr::null_mut(), command.as_ptr(), 0) };
        let reply = std::fs::read_to_string(path("reply.txt")).unwrap();
        assert_eq!(reply, "error This isn't a Guitar Pro file.\n");
        assert!(read("tab=C:/no such file.gp").unwrap_err().contains("open"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
