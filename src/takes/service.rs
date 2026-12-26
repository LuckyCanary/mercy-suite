//! Makes a tab of a sound file for `reaper/Make Tab.lua`, which runs
//! `rundll32 "Mercy Suite.vst3",make_tab <request>`. The request is a text file with a line for each
//! of `sound`, `tab` and `reply` (paths), `strings`, `tempo`, `count` and `unit`, and `beat`, where
//! in its bar the sound starts in quarters, or no `beat` if it wasn't played in time. `near` may be a
//! fret to play it around. The reply is
//! `ok` and a line with start, end and pitch for each note, or `error` and why. It appears at once,
//! when all is done.

use std::ffi::{CStr, c_char, c_void};
use std::path::Path;

use super::jam::{self, Meter};
use super::{Grid, STEP, tab};

fn make(request: &str) -> Result<String, String> {
    let find = |name: &str| {
        let mut lines = request.lines().filter_map(|line| line.split_once('='));
        lines.find(|(key, _)| *key == name).map(|(_, value)| value.trim())
    };
    let get = |name: &str| find(name).ok_or_else(|| format!("The request has no {name}."));
    let number = |name: &str| -> Result<f64, String> {
        get(name)?.parse().map_err(|_| format!("The {name} isn't a number."))
    };
    let meter = Meter {
        tempo: number("tempo")?,
        count: number("count")? as i32,
        unit: number("unit")? as i32,
    };
    let strings: Vec<i32> =
        get("strings")?.split(' ').filter_map(|open| open.parse().ok()).collect();
    if strings.is_empty() {
        return Err("The request has no strings.".to_owned());
    }
    let sound = Path::new(get("sound")?);
    let (notes, grid) = match find("beat").and_then(|beat| beat.parse().ok()) {
        Some(beat) => {
            let grid = Grid::new(meter.tempo, beat, meter.count, meter.unit);
            (jam::hear(sound)?.1, grid.ok_or("This tempo or time can't be written down.")?)
        }
        None => {
            let phrase = jam::find_notes(sound, Some(meter))?;
            (phrase.notes, phrase.grid)
        }
    };
    let near = find("near").and_then(|fret| fret.parse().ok());
    let (xml, missing) = tab::music_xml_near(&notes, &grid, &strings, near);
    std::fs::write(get("tab")?, xml).map_err(|error| format!("Can't write the tab: {error}"))?;
    let mut reply = format!("ok {} {missing}\n", notes.len());
    for note in &notes {
        let start = (note.from as f64 * f64::from(STEP) - tab::LATE).max(0.0);
        let end = note.to as f64 * f64::from(STEP);
        reply += &format!("{start:.4} {end:.4} {:.0}\n", note.pitch);
    }
    Ok(reply)
}

/// # Safety
/// `command` has to be a C string, as rundll32 passes it.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn make_tab(
    _window: *mut c_void,
    _program: *mut c_void,
    command: *const c_char,
    _show: i32,
) {
    // SAFETY: the caller passes a C string.
    let command = unsafe { CStr::from_ptr(command) }.to_string_lossy();
    answer(&command, "Something went wrong while listening.", make);
}

/// Does what the request in the file at `path` asks for, and writes the reply to where it says.
/// `trouble` is the reply if the work panics.
pub fn answer(path: &str, trouble: &str, work: fn(&str) -> Result<String, String>) {
    let Ok(request) = std::fs::read_to_string(path.trim().trim_matches('"')) else { return };
    let reply = std::panic::catch_unwind(|| work(&request))
        .unwrap_or_else(|_| Err(trouble.to_owned()))
        .unwrap_or_else(|error| format!("error {error}\n"));
    let path = request.lines().find_map(|line| line.strip_prefix("reply="));
    let Some(path) = path.map(|path| Path::new(path.trim())) else { return };
    // Whole or not at all, as the script waits for it to appear.
    let draft = path.with_extension("part");
    if std::fs::write(&draft, reply).is_ok() {
        let _ = std::fs::rename(draft, path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_becomes_a_tab_and_a_reply() {
        let folder = std::env::temp_dir().join(format!("mercy make tab {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let rate = 44_100.0;
        let mut frames = Vec::new();
        for pitch in [45, 48, 50, 52] {
            let hz = 440.0 * ((pitch as f32 - 69.0) / 12.0).exp2();
            frames.extend((0..22_050).map(|i| {
                let t = i as f32 / rate;
                let wave = |h: f32| (std::f32::consts::TAU * (h * hz * t).fract()).sin() / h;
                [0.2 * (-4.0 * t).exp() * (wave(1.0) + wave(2.0) + wave(3.0)); 2]
            }));
        }
        let path = |name: &str| folder.join(name).display().to_string();
        std::fs::write(path("in.wav"), crate::wav::write(rate as u32, &frames)).unwrap();
        let request = |beat: &str| {
            format!(
                "sound={}\ntab={}\nreply={}\nstrings=40 45 50 55 59 64\ntempo=120\ncount=4\nunit=4\n{beat}",
                path("in.wav"),
                path("out.musicxml"),
                path("reply.txt")
            )
        };
        std::fs::write(path("request.txt"), request("beat=1\n")).unwrap();
        let command = std::ffi::CString::new(path("request.txt")).unwrap();
        // SAFETY: the command is a C string.
        unsafe { make_tab(std::ptr::null_mut(), std::ptr::null_mut(), command.as_ptr(), 0) };
        let reply = std::fs::read_to_string(path("reply.txt")).unwrap();
        assert!(reply.starts_with("ok 4 0\n"), "{reply}");
        let second: Vec<f64> =
            reply.lines().nth(2).unwrap().split(' ').map(|x| x.parse().unwrap()).collect();
        assert!((second[0] - 0.5).abs() < 0.03 && second[2] == 48.0, "{reply}");
        // It starts on the second beat, so the last note is in the next bar.
        let xml = std::fs::read_to_string(path("out.musicxml")).unwrap();
        assert_eq!(xml.matches("<measure ").count(), 2);
        assert!(make(&request("")).unwrap().starts_with("ok 4 0"));
        let fret = |near: &str| {
            make(&request(&format!("beat=1\n{near}\n"))).unwrap();
            let xml = std::fs::read_to_string(path("out.musicxml")).unwrap();
            xml.split("<fret>").nth(1).unwrap().split('<').next().unwrap().to_owned()
        };
        assert_eq!((fret("near=1"), fret("near=5")), ("0".to_owned(), "5".to_owned()));
        assert!(make("tempo=fast").unwrap_err().contains("tempo"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
