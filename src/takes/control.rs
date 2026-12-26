//! What the window, the audio thread and the project share about a take.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use nice_plug::prelude::AtomicF32;

use super::{Grid, Note, Patch, Take};
use crate::dsp::resample::resample_loop;
use crate::dsp::{Frame, Handover, Shared};
use crate::{files, wav};

pub const LONGEST_SECONDS: f32 = 300.0;
const SHORTEST_SECONDS: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    Idle,
    /// Waits for the song to play.
    Armed,
    Recording,
    /// Recorded, but not looked through yet.
    Finished,
}

impl Stage {
    const ALL: [Self; 4] = [Self::Idle, Self::Armed, Self::Recording, Self::Finished];
}

/// What the project keeps of a take. The sound stays in its file.
#[derive(Clone, Debug, Default, PartialEq)]
struct Kept {
    path: String,
    /// Where in the song it starts, in seconds.
    start: f64,
    /// Its place in the beats of the song, if the host told.
    grid: Option<Grid>,
    notes: Vec<Note>,
}

impl Kept {
    fn write(&self) -> String {
        if self.path.is_empty() {
            return String::new();
        }
        let mut text = format!("file {}\nstart {}\n", self.path, self.start);
        if let Some(Grid { tempo, beat, count, unit }) = self.grid {
            text += &format!("grid {tempo} {beat} {count} {unit}\n");
        }
        for Note { from, to, pitch, shift, drift, vibrato, .. } in &self.notes {
            text += &format!("note {from} {to} {pitch} {shift} {drift} {vibrato}\n");
        }
        text
    }

    /// Lines it doesn't know may be from a newer version.
    fn read(text: &str) -> Self {
        let mut kept = Self::default();
        for line in text.lines() {
            match line.split_once(' ') {
                Some(("file", path)) => kept.path = path.to_owned(),
                Some(("start", start)) => kept.start = start.parse().unwrap_or(0.0),
                Some(("grid", grid)) => kept.grid = read_grid(grid),
                Some(("note", note)) => kept.notes.extend(read_note(note)),
                _ => {}
            }
        }
        kept
    }
}

fn read_grid(text: &str) -> Option<Grid> {
    let mut words = text.split(' ');
    let (tempo, beat) = (words.next()?.parse().ok()?, words.next()?.parse().ok()?);
    Grid::new(tempo, beat, words.next()?.parse().ok()?, words.next()?.parse().ok()?)
}

fn read_note(text: &str) -> Option<Note> {
    let mut words = text.split(' ');
    let (from, to) = (words.next()?.parse().ok()?, words.next()?.parse().ok()?);
    let mut number = || words.next()?.parse().ok().filter(|number: &f32| number.is_finite());
    let [pitch, shift, drift, vibrato] = [number()?, number()?, number()?, number()?];
    Some(Note { shift, drift, vibrato, ..Note::new(from, to, pitch) })
}

/// What is there to play: the take as recorded, but for the patches.
pub struct Rendered {
    /// In samples of the song.
    start: i64,
    take: Option<Arc<Take>>,
    patches: Vec<Patch>,
}

/// How long it takes from the track to the take and back, in seconds.
const EDGE_SECONDS: f32 = 0.005;

impl Rendered {
    /// Puts the take over what the track plays from this place in the song on.
    pub fn play(&self, place: i64, frames: &mut [Frame]) {
        let Some(take) = &self.take else { return };
        let length = take.sound.len() as i64;
        let edge = EDGE_SECONDS * take.rate;
        for (at, frame) in (place - self.start..).zip(frames) {
            if !(0..length).contains(&at) {
                continue;
            }
            let share = ((at + 1).min(length - at) as f32 / edge).min(1.0);
            let sound = self.frame(take, at as usize);
            for (sample, sound) in frame.iter_mut().zip(sound) {
                *sample += share * (sound - *sample);
            }
        }
    }

    fn frame(&self, take: &Take, at: usize) -> Frame {
        let next = self.patches.partition_point(|patch| patch.from <= at);
        let patch = next.checked_sub(1).map(|index| &self.patches[index]);
        let changed = patch.and_then(|patch| patch.frames.get(at - patch.from));
        *changed.unwrap_or(&take.sound[at])
    }
}

#[derive(Default)]
struct Held {
    kept: Kept,
    /// The file it is from, at the rate that plays now.
    take: Option<(String, Arc<Take>)>,
    /// What went wrong, or empty.
    message: String,
}

/// A take as the window shows it.
pub struct View {
    pub take: Option<Arc<Take>>,
    pub notes: Vec<Note>,
    pub start: f64,
    pub grid: Option<Grid>,
    pub message: String,
}

/// Room for a recording, and where in the song it starts, in samples.
struct Tape {
    frames: Vec<Frame>,
    start: i64,
    rate: f32,
    grid: Option<Grid>,
}

pub struct TakeControl {
    held: Mutex<Held>,
    /// Only one thread at a time loads or works out sound.
    work: Mutex<()>,
    is_waiting: AtomicBool,
    /// Goes up whenever the notes change other than by the window.
    version: AtomicU32,
    pub rendered: Handover<Rendered>,
    stage: AtomicU8,
    /// While recording, only the audio thread touches it.
    tape: Shared<Option<Tape>>,
    is_stopping: AtomicBool,
    rate: AtomicF32,
    /// Where the song is, in seconds, or no number while it stands.
    place: AtomicU64,
    /// Where recordings are saved.
    folder: Option<PathBuf>,
}

impl Default for TakeControl {
    fn default() -> Self {
        Self::saving_in(files::music_folder().map(|folder| folder.join("Takes")))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

impl TakeControl {
    pub fn saving_in(folder: Option<PathBuf>) -> Self {
        Self {
            held: Mutex::default(),
            work: Mutex::default(),
            is_waiting: AtomicBool::new(false),
            version: AtomicU32::new(0),
            rendered: Handover::default(),
            stage: AtomicU8::new(Stage::Idle as u8),
            tape: Shared::default(),
            is_stopping: AtomicBool::new(false),
            rate: AtomicF32::new(0.0),
            place: AtomicU64::new(f64::NAN.to_bits()),
            folder,
        }
    }

    pub fn stage(&self) -> Stage {
        Stage::ALL[self.stage.load(Ordering::Acquire) as usize]
    }

    /// Goes on to a stage, if it is still in the one before.
    fn advance(&self, from: Stage, to: Stage) -> bool {
        let (from, to) = (from as u8, to as u8);
        self.stage.compare_exchange(from, to, Ordering::AcqRel, Ordering::Acquire).is_ok()
    }

    pub fn version(&self) -> u32 {
        self.version.load(Ordering::Acquire)
    }

    pub fn view(&self) -> View {
        let held = lock(&self.held);
        View {
            take: held.take.as_ref().map(|(_, take)| take.clone()),
            notes: held.kept.notes.clone(),
            start: held.kept.start,
            grid: held.kept.grid,
            message: held.message.clone(),
        }
    }

    /// Where the song is, in seconds, while it plays.
    pub fn place(&self) -> Option<f64> {
        Some(f64::from_bits(self.place.load(Ordering::Relaxed))).filter(|place| !place.is_nan())
    }

    /// Records from when the song next plays. Sets the memory aside, so not for the audio thread.
    pub fn arm(&self) {
        let rate = self.rate.load(Ordering::Relaxed);
        if self.stage() != Stage::Idle || rate <= 0.0 {
            return;
        }
        // A longer file couldn't be opened again.
        let most = files::LARGEST as usize / size_of::<Frame>() - 1024;
        let length = ((LONGEST_SECONDS * rate) as usize).min(most);
        let mut frames = vec![[0.0; 2]; length];
        // The system only hands memory over once it is written to, which would otherwise be on the
        // audio thread.
        frames.iter_mut().step_by(256).for_each(|frame| *std::hint::black_box(frame) = [0.0; 2]);
        frames.clear();
        *self.tape.wait() = Some(Tape { frames, start: 0, rate, grid: None });
        self.is_stopping.store(false, Ordering::Relaxed);
        lock(&self.held).message.clear();
        self.advance(Stage::Idle, Stage::Armed);
    }

    /// Ends the recording, or the wait for it.
    pub fn stop(&self) {
        if self.advance(Stage::Armed, Stage::Idle) {
            *self.tape.wait() = None;
        } else {
            self.is_stopping.store(true, Ordering::Relaxed);
        }
    }

    /// For the audio thread: takes in what the track plays, from this place in the song on, or
    /// nothing while it stands. Returns whether a recording just ended, which
    /// [`finish`](Self::finish) has to follow.
    pub fn hear(
        &self,
        song: Option<i64>,
        grid: Option<Grid>,
        left: &[f32],
        right: &[f32],
        rate: f32,
    ) -> bool {
        let place = song.map_or(f64::NAN, |place| place as f64 / f64::from(rate));
        self.place.store(place.to_bits(), Ordering::Relaxed);
        if self.stage() == Stage::Armed
            && let Some(song) = song
            && let Some(mut tape) = self.tape.peek()
            && let Some(tape) = &mut *tape
            && self.advance(Stage::Armed, Stage::Recording)
        {
            (tape.start, tape.grid) = (song, grid);
        }
        if self.stage() != Stage::Recording {
            return false;
        }
        let Some(mut tape) = self.tape.peek() else { return false };
        let Some(tape) = &mut *tape else { return false };
        // Rounding may put a buffer a sample beside the last. Anything else is a jump.
        let next = tape.start + tape.frames.len() as i64;
        let goes_on = song.is_some_and(|song| (song - next).abs() <= 2);
        if goes_on && !self.is_stopping.load(Ordering::Relaxed) {
            let room = tape.frames.capacity() - tape.frames.len();
            let frames = left.iter().zip(right).map(|(left, right)| [*left, *right]);
            tape.frames.extend(frames.take(room));
            if left.len() < room {
                return false;
            }
        }
        self.advance(Stage::Recording, Stage::Finished)
    }

    /// Saves what was recorded and finds its notes.
    pub fn finish(&self) {
        let _work = lock(&self.work);
        if self.stage() != Stage::Finished {
            return;
        }
        let tape = self.tape.wait().take();
        if let Some(tape) = tape {
            if (tape.frames.len() as f32) < SHORTEST_SECONDS * tape.rate {
                lock(&self.held).message = "Too short. Nothing was kept.".to_owned();
            } else {
                self.keep(tape);
            }
        }
        self.advance(Stage::Finished, Stage::Idle);
    }

    fn keep(&self, Tape { frames, start, rate, grid }: Tape) {
        // Without the room that was left.
        let frames = frames.into_boxed_slice().into_vec();
        let folder = self.folder.as_deref().ok_or("There is no folder for music".to_owned());
        let saved = folder.and_then(|folder| {
            files::save_new(folder, "Take", "wav", &wav::write(rate as u32, &frames))
                .map_err(|error| format!("Can't save in {}: {error}", folder.display()))
        });
        let (path, message) = match saved {
            Ok(path) => (path.display().to_string(), String::new()),
            Err(why) => (String::new(), format!("{why}. The take is gone when you close this.")),
        };
        let take = Arc::new(Take::new(frames, rate));
        let notes = take.find_notes();
        let mut held = lock(&self.held);
        held.kept = Kept { path: path.clone(), start: start as f64 / f64::from(rate), grid, notes };
        held.take = Some((path, take));
        held.message = message;
        drop(held);
        self.version.fetch_add(1, Ordering::AcqRel);
        self.send();
    }

    /// Before the sound starts, or when its rate changed.
    pub fn activate(&self, rate: f32) {
        let old = self.rate.load(Ordering::Relaxed);
        // The host stopped in the middle of a recording, so nothing else ends it.
        if self.advance(Stage::Recording, Stage::Finished) {
            self.finish();
        }
        if old != rate {
            if self.stage() == Stage::Armed {
                self.stop();
            }
            self.rate.store(rate, Ordering::Relaxed);
        }
        self.prepare();
    }

    /// Loads the take if it isn't there yet, and sends it to the audio thread.
    fn prepare(&self) {
        let _work = lock(&self.work);
        let rate = self.rate.load(Ordering::Relaxed);
        if rate <= 0.0 {
            return;
        }
        let path = lock(&self.held).kept.path.clone();
        let is_there = {
            let held = lock(&self.held);
            held.take.as_ref().is_some_and(|(from, take)| *from == path && take.rate == rate)
        };
        if !is_there {
            let loaded = (!path.is_empty()).then(|| load(&path, rate));
            let mut held = lock(&self.held);
            (held.take, held.message) = match loaded {
                None => (None, String::new()),
                Some(Ok(take)) => (Some((path, Arc::new(take))), String::new()),
                Some(Err(why)) => (None, format!("Can't open {path}: {why}")),
            };
            drop(held);
            self.version.fetch_add(1, Ordering::AcqRel);
        }
        self.send();
    }

    /// Works out the changed notes. The caller holds `work`.
    fn send(&self) {
        let (take, notes, start) = {
            let held = lock(&self.held);
            let take = held.take.as_ref().map(|(_, take)| take.clone());
            (take, held.kept.notes.clone(), held.kept.start)
        };
        let patches = take.as_ref().map(|take| take.render(&notes)).unwrap_or_default();
        let rate = f64::from(self.rate.load(Ordering::Relaxed));
        let start = (start * rate).round() as i64;
        self.rendered.send(Some(Box::new(Rendered { start, take, patches })));
    }

    /// Changes the notes, which are heard once they are worked out on a thread of their own.
    pub fn set_notes(self: &Arc<Self>, notes: Vec<Note>) {
        lock(&self.held).kept.notes = notes;
        // One that hasn't started yet will see these notes too.
        if !self.is_waiting.swap(true, Ordering::AcqRel) {
            let control = self.clone();
            std::thread::spawn(move || {
                let _work = lock(&control.work);
                control.is_waiting.store(false, Ordering::Release);
                control.send();
            });
        }
    }

    /// For the project.
    pub fn save(&self) -> String {
        lock(&self.held).kept.write()
    }

    /// From the project, or the host's undo. Loads on this thread, so a render that starts right
    /// away has the take.
    pub fn restore(&self, text: &str) {
        let kept = Kept::read(text);
        let mut held = lock(&self.held);
        if held.kept == kept {
            return;
        }
        held.kept = kept;
        drop(held);
        self.version.fetch_add(1, Ordering::AcqRel);
        self.prepare();
    }
}

fn load(path: &str, rate: f32) -> Result<Take, String> {
    let audio = wav::read(&files::read(Path::new(path))?)?;
    let sound = match audio.sample_rate == rate {
        true => audio.frames,
        false => resample_loop(&audio.frames, audio.sample_rate.into(), rate.into()),
    };
    Ok(Take::new(sound, rate))
}
