use std::sync::Arc;

use nice_plug::prelude::Params;

use super::plugin::Player;
use super::*;

const RATE: f32 = 48_000.0;
const GRID: Option<Grid> = Some(Grid { tempo: 97.5, beat: 1.25, count: 3, unit: 4 });

/// Sings a pitch over time, or nothing.
fn sing(seconds: f32, pitch: impl Fn(f32) -> Option<f32>) -> Vec<Frame> {
    let (mut phase, mut level) = (0.0f64, 0.0f32);
    let mut last = 60.0;
    (0..(seconds * RATE) as usize)
        .map(|i| {
            let now = pitch(i as f32 / RATE);
            last = now.unwrap_or(last);
            let wanted = if now.is_some() { 0.2 } else { 0.0 };
            level += (wanted - level) * 0.002;
            phase += f64::from(440.0 * ((last - 69.0) / 12.0).exp2() / RATE);
            let wave = |h: f64| (std::f64::consts::TAU * (h * phase).fract()).sin() / h;
            [level * (1..=8).map(|h| wave(f64::from(h))).sum::<f64>() as f32; 2]
        })
        .collect()
}

/// Two joined notes, a pause, and one with a wide vibrato.
fn phrase() -> Vec<Frame> {
    sing(3.2, |t| match t {
        t if t < 0.1 => None,
        t if t < 0.8 => Some(55.0),
        t if t < 1.5 => Some(58.0),
        t if t < 1.8 => None,
        t if t < 3.0 => Some(62.0 + 0.5 * (std::f32::consts::TAU * 5.5 * t).sin()),
        _ => None,
    })
}

/// The whole take with the notes as they are now.
fn render(take: &Take, notes: &[Note]) -> Vec<Frame> {
    let mut sound = take.sound.clone();
    for Patch { from, frames } in take.render(notes) {
        sound[from..from + frames.len()].copy_from_slice(&frames);
    }
    sound
}

/// The pitches of a stretch of a take, in seconds.
fn pitches(take: &Take, from: f32, to: f32) -> Vec<f32> {
    let range = (from / STEP) as usize..(to / STEP) as usize;
    take.curve[range].iter().flatten().copied().collect()
}

fn spread(values: &[f32]) -> f32 {
    let mean = values.iter().sum::<f32>() / values.len() as f32;
    (values.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / values.len() as f32).sqrt()
}

#[test]
fn it_finds_the_notes_and_moves_one_alone() {
    let take = Take::new(phrase(), RATE);
    let mut notes = take.find_notes();
    let found: Vec<f32> = notes.iter().map(|note| note.pitch.round()).collect();
    assert_eq!(found, [55.0, 58.0, 62.0], "{notes:?}");
    for (note, (from, to)) in notes.iter().zip([(0.1, 0.8), (0.8, 1.5), (1.8, 3.0)]) {
        assert!((note.from as f32 * STEP - from).abs() < 0.05, "{note:?}");
        assert!((note.to as f32 * STEP - to).abs() < 0.05, "{note:?}");
    }
    assert!(take.render(&notes).is_empty(), "nothing was changed");
    notes[1].shift = 2.0;
    let output = render(&take, &notes);
    let moved = Take::new(output.clone(), RATE);
    for ((from, to), expected) in
        [(0.2, 0.7), (0.95, 1.4), (2.0, 2.8)].into_iter().zip([55.0, 60.0, 62.0])
    {
        let pitch = median(pitches(&moved, from, to));
        assert!((pitch - expected).abs() < 0.1, "{pitch} instead of {expected}");
    }
    for range in [0.0..0.7, 1.8..3.2] {
        let range = (range.start * RATE) as usize..(range.end * RATE) as usize;
        assert_eq!(output[range.clone()], take.sound[range], "the others stay as they were");
    }
}

#[test]
fn quiet_takes_have_the_same_notes() {
    let loud = phrase();
    let quiet = loud.iter().map(|x| x.map(|x| 0.02 * x)).collect();
    let steps = |sound| -> Vec<(usize, usize)> {
        Take::new(sound, RATE).find_notes().iter().map(|note| (note.from, note.to)).collect()
    };
    assert_eq!(steps(quiet), steps(loud));
    assert!(Take::new(vec![[0.0; 2]; 96_000], RATE).find_notes().is_empty());
}

#[test]
fn it_calms_vibrato_and_drift_each_by_itself() {
    let vibrato = |t: f32| 0.4 * (std::f32::consts::TAU * 5.5 * t).sin();
    let drift = |t: f32| 0.35 * (2.0 * (t - 1.5) / 3.0);
    let take = Take::new(sing(3.0, |t| Some(57.0 + vibrato(t) + drift(t))), RATE);
    let notes = take.find_notes();
    assert_eq!(notes.len(), 1);
    let after = |drift: f32, vibrato: f32| {
        let output = render(&take, &[Note { drift, vibrato, ..notes[0].clone() }]);
        let heard = pitches(&Take::new(output, RATE), 0.4, 2.6);
        // Half a second apart nothing but drift is left on average.
        let share = heard.len() / 4;
        let mean = |part: &[f32]| part.iter().sum::<f32>() / part.len() as f32;
        let (start, end) = (mean(&heard[..share]), mean(&heard[3 * share..]));
        let steady: Vec<f32> = heard
            .iter()
            .enumerate()
            .map(|(i, x)| x - (start + (end - start) * (i as f32 / heard.len() as f32)))
            .collect();
        (end - start, spread(&steady))
    };
    let (wander, shake) = after(1.0, 1.0);
    assert!(wander > 0.3 && shake > 0.22, "as sung: {wander}, {shake}");
    let (wander, shake) = after(1.0, 0.0);
    assert!(wander > 0.3 && shake < 0.08, "without vibrato: {wander}, {shake}");
    let (wander, shake) = after(0.0, 1.0);
    assert!(wander.abs() < 0.08 && shake > 0.22, "without drift: {wander}, {shake}");
}

/// A shifted steady tone is as loud as before, comes no later and has nothing beside it that
/// splices would leave.
#[test]
fn moved_notes_stay_clean_and_in_time() {
    for (pitch, shift) in [(40.0, 2.0), (52.0, -3.0), (64.0, 5.0), (76.0, -7.0), (28.0, 1.0)] {
        let take = Take::new(sing(2.0, |_| Some(pitch)), RATE);
        let mut notes = take.find_notes();
        assert_eq!(notes.len(), 1, "{pitch}");
        notes[0].shift = shift;
        let output = render(&take, &notes);
        let steady = |sound: &[Frame]| -> Vec<f32> {
            sound[(0.5 * RATE) as usize..(1.5 * RATE) as usize].iter().map(|x| x[0]).collect()
        };
        let (before, after) = (steady(&take.sound), steady(&output));
        let power = |x: &[f32]| x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32;
        let louder = 10.0 * (power(&after) / power(&before)).log10();
        assert!(louder.abs() < 0.5, "{pitch} by {shift}: {louder} dB louder");
        // What differs from itself a few waves later isn't part of the tone.
        let hz = 440.0 * ((pitch + shift - 69.0) / 12.0).exp2();
        let lag = 4.0 * RATE / hz;
        let rest: Vec<f32> = (0..after.len() - lag as usize - 2)
            .map(|at| {
                let (whole, t) = (at + lag as usize, lag.fract());
                after[at] - (after[whole] + t * (after[whole + 1] - after[whole]))
            })
            .collect();
        let rest = 10.0 * (power(&rest) / power(&after)).log10();
        println!("{pitch} by {shift}: {louder:.2} dB louder, {rest:.0} dB beside the tone");
        assert!(rest < -22.0, "{pitch} by {shift}: {rest} dB beside the tone");
    }
    // A click in the middle of a moved note stays where it was.
    let mut sound = sing(2.0, |_| Some(57.0));
    let click = 48_000;
    sound[click] = [3.0; 2];
    let take = Take::new(sound, RATE);
    let mut notes = take.find_notes();
    notes.iter_mut().for_each(|note| note.shift = 2.0);
    let output = render(&take, &notes);
    let loudest = (40_000..56_000).max_by(|a, b| output[*a][0].total_cmp(&output[*b][0])).unwrap();
    assert!(loudest.abs_diff(click) < 240, "it moved by {} samples", loudest.abs_diff(click));
}

struct Folder(std::path::PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("mercy notes {name} {}", std::process::id());
        Self(std::env::temp_dir().join(name))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn control(folder: &Folder) -> Arc<TakeControl> {
    let control = Arc::new(TakeControl::saving_in(Some(folder.0.clone())));
    control.activate(RATE);
    control
}

/// Plays the track through from a place in the song, as a host would, and returns what is heard.
fn play(control: &TakeControl, player: &mut Player, from: i64, track: &[Frame]) -> Vec<Frame> {
    let mut output = Vec::new();
    let mut song = from;
    for block in track.chunks(441) {
        let mut left: Vec<f32> = block.iter().map(|x| x[0]).collect();
        let mut right: Vec<f32> = block.iter().map(|x| x[1]).collect();
        control.hear(Some(song), GRID, &left, &right, RATE);
        let plays = control.stage() == Stage::Idle;
        player.process(control, Some(song), plays, &mut left, &mut right);
        output.extend(left.into_iter().zip(right).map(|(left, right)| [left, right]));
        song += block.len() as i64;
    }
    output
}

fn record(control: &TakeControl, player: &mut Player, from: i64, track: &[Frame]) {
    control.arm();
    assert_eq!(control.stage(), Stage::Armed);
    assert_eq!(play(control, player, from, track), track, "it only listens");
    assert_eq!(control.stage(), Stage::Recording);
    assert!(control.hear(None, None, &[0.0; 64], &[0.0; 64], RATE), "the song stopped");
    control.finish();
    assert_eq!(control.stage(), Stage::Idle);
}

#[test]
fn a_recorded_take_plays_in_its_place_and_comes_back_with_the_project() {
    let folder = Folder::new("project");
    let (control, mut player) = (control(&folder), Player::new(RATE));
    let track = phrase();
    let start = 96_000;
    record(&control, &mut player, start, &track);
    let view = control.view();
    assert_eq!((view.notes.len(), view.message.as_str(), view.start), (3, "", 2.0));
    assert_eq!(*view.take.unwrap().sound, track);
    // The track is silent now, so whatever sounds is the take, at its place in the song.
    let silence = vec![[0.0; 2]; track.len() + 9_600];
    let heard = play(&control, &mut player, start - 4_800, &silence);
    assert_eq!(heard[..4_800], silence[..4_800]);
    assert_eq!(heard[5_800..4_800 + 150_000], track[1_000..150_000]);
    assert_eq!(heard[4_800 + track.len()..], silence[4_800 + track.len()..]);

    let params = TakeParams::with(TakeControl::saving_in(None));
    params.control.activate(RATE);
    let mut notes = view.notes;
    notes[1].shift = 2.0;
    control.set_notes(notes.clone());
    params.deserialize_fields(&[("take".to_owned(), control.save())].into());
    let loaded = params.control.view();
    assert_eq!((loaded.notes, loaded.start, loaded.grid), (notes.clone(), 2.0, GRID));
    let mut player = Player::new(RATE);
    let heard = play(&params.control, &mut player, start, &silence[..track.len()]);
    let expected = render(&Take::new(track.clone(), RATE), &notes);
    assert_eq!(heard[1_000..150_000], expected[1_000..150_000]);

    // At another rate it plays as fast and as high.
    params.control.activate(44_100.0);
    let take = params.control.view().take.unwrap();
    assert!((take.seconds() - track.len() as f32 / RATE).abs() < 0.001);
    let pitch = median(pitches(&take, 0.2, 0.7));
    assert!((pitch - 55.0).abs() < 0.05, "{pitch}");
}

#[test]
fn a_recording_ends_when_the_song_jumps_and_short_ones_are_dropped() {
    let folder = Folder::new("jumps");
    let (control, mut player) = (control(&folder), Player::new(RATE));
    let track = phrase();
    control.arm();
    play(&control, &mut player, 0, &track[..48_000]);
    assert!(control.hear(Some(0), None, &[0.5; 64], &[0.5; 64], RATE), "the song looped");
    control.finish();
    assert_eq!(control.view().take.unwrap().sound.len(), 48_000);

    control.arm();
    play(&control, &mut player, 0, &track[..4_800]);
    control.stop();
    assert!(control.hear(Some(4_800), None, &[0.0; 64], &[0.0; 64], RATE));
    control.finish();
    let view = control.view();
    assert!(view.message.starts_with("Too short"), "{}", view.message);
    assert_eq!(view.take.unwrap().sound.len(), 48_000, "the one before stays");

    control.arm();
    control.stop();
    assert_eq!(control.stage(), Stage::Idle);
    // A host that stops for good while it records.
    control.arm();
    play(&control, &mut player, 0, &track[..96_000]);
    control.activate(RATE);
    assert_eq!(control.view().take.unwrap().sound.len(), 96_000);
}

#[test]
fn a_missing_file_leaves_the_track_as_it_is_and_says_so() {
    let control = TakeControl::saving_in(None);
    control.activate(RATE);
    let text = "file Z:/no such take.wav\nstart 0\nnote 10 60 57 2 1 1\nnew thing\nnote 1 x 3\n";
    control.restore(text);
    let view = control.view();
    assert!(view.message.contains("no such take.wav"), "{}", view.message);
    let track = phrase();
    assert_eq!(play(&control, &mut Player::new(RATE), 0, &track), track);
    // The project must not lose the changes because a drive wasn't there.
    assert!(control.save().contains("note 10 60 57 2 1 1"));
}

/// Prints the notes of the takes in `EIGHTFOLD_AUDIO`, and renders each into `EIGHTFOLD_RENDER` in
/// tune and with every other note up two semitones.
#[test]
#[ignore = "prints numbers"]
fn takes_report() {
    let paths = std::env::var("EIGHTFOLD_AUDIO").expect("EIGHTFOLD_AUDIO lists WAV files");
    let folder = std::env::var("EIGHTFOLD_RENDER").expect("EIGHTFOLD_RENDER names a folder");
    for path in paths.split(';') {
        let file = crate::wav::read(&std::fs::read(path).unwrap()).unwrap();
        let started = std::time::Instant::now();
        let take = Take::new(file.frames, file.sample_rate);
        let notes = take.find_notes();
        let found = started.elapsed().as_millis();
        let names: Vec<_> = notes
            .iter()
            .map(|n| format!("{:.1}({:.1}s)", n.pitch, (n.to - n.from) as f32 * STEP))
            .collect();
        println!("{path}: {} notes in {found} ms: {}", names.len(), names.join(" "));
        let mut tuned = notes;
        for note in &mut tuned {
            note.tune();
            note.drift = 0.2;
        }
        let mut moved = tuned.clone();
        moved.iter_mut().skip(1).step_by(2).for_each(|note| note.shift += 2.0);
        let stem = std::path::Path::new(path).file_stem().unwrap().to_str().unwrap();
        for (name, notes) in [("in tune", tuned), ("every other up 2", moved)] {
            let started = std::time::Instant::now();
            let output = render(&take, &notes);
            let taken = started.elapsed().as_millis();
            let off = |notes: Vec<Note>| {
                median(notes.iter().map(|n| 100.0 * (n.pitch - n.pitch.round()).abs()).collect())
            };
            let wav = crate::wav::write(take.rate as u32, &output);
            std::fs::write(format!("{folder}/{stem} {name}.wav"), wav).unwrap();
            let after = off(Take::new(output, take.rate).find_notes());
            println!(
                "  {name}: {after:.0} cents off, was {:.0}, {taken} ms",
                off(take.find_notes())
            );
        }
    }
}
