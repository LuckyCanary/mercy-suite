//! Always remembers the last minutes that were played, so that an idea isn't lost because nothing
//! was recording.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use nice_plug::prelude::AtomicF32;

use super::handover::Shared;
use super::{Frame, db_to_gain};
use crate::takes::jam::{self, Meter};
use crate::{files, wav};

pub const LONGEST_SECONDS: f32 = 120.0;
/// Shorter ones aren't worth a file.
pub const LEAST_SECONDS: f32 = 2.0;
/// Quieter than this nobody plays. It goes on for a while after, for what still rings.
const QUIET_DB: f32 = -66.0;
const RINGS_SECONDS: f32 = 3.0;
/// The end of a pause that was left out fades over this, so it doesn't click.
const SEAM_SECONDS: f32 = 0.005;
/// How long the window says what became of it.
const NEWS_LASTS: Duration = Duration::from_secs(8);
/// With something to click it stays longer.
const FILE_LASTS: Duration = Duration::from_secs(60);

/// Room for all of it, written around and around.
struct Ring {
    frames: Vec<Frame>,
    rate: f32,
    next: usize,
    is_full: bool,
}

impl Ring {
    fn new(rate: f32) -> Self {
        let mut frames = vec![[0.0; 2]; (LONGEST_SECONDS * rate) as usize];
        // The system only hands memory over once it is written to, which would otherwise be on the
        // audio thread.
        frames.iter_mut().step_by(256).for_each(|frame| *std::hint::black_box(frame) = [0.0; 2]);
        Self { frames, rate, next: 0, is_full: false }
    }

    fn push(&mut self, frame: Frame) {
        self.frames[self.next] = frame;
        self.next += 1;
        if self.next == self.frames.len() {
            (self.next, self.is_full) = (0, true);
        }
    }

    fn seconds(&self) -> f32 {
        let length = if self.is_full { self.frames.len() } else { self.next };
        length as f32 / self.rate
    }

    /// From the oldest on.
    fn in_order(mut self) -> Vec<Frame> {
        match self.is_full {
            true => self.frames.rotate_left(self.next),
            false => self.frames.truncate(self.next),
        }
        self.frames
    }
}

/// What the audio thread needs done elsewhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Errand {
    /// Room to remember in.
    Room,
    /// Writing down what was caught.
    Save,
}

/// What the window says about a catch, and what it offers to do with it.
#[derive(Clone, Debug, Default)]
pub struct News {
    pub text: String,
    pub file: Option<PathBuf>,
    /// Of a jam that can still become a tab: what it was played to.
    pub jam: Option<Option<Meter>>,
}

/// What the window, the audio thread and the threads that work for it share.
pub struct CatchControl {
    /// Empty room on its way to the audio thread, and what it filled on its way back.
    room: Shared<Option<Box<Ring>>>,
    caught: Shared<Option<Box<Ring>>>,
    is_asked: AtomicBool,
    rate: AtomicF32,
    seconds: AtomicF32,
    tempo: AtomicF32,
    /// The time signature.
    count: AtomicI32,
    unit: AtomicI32,
    news: Mutex<Option<(Instant, News)>>,
    folder: Option<PathBuf>,
}

impl Default for CatchControl {
    fn default() -> Self {
        Self::saving_in(files::music_folder().map(|folder| folder.join("Jams")))
    }
}

impl CatchControl {
    pub fn saving_in(folder: Option<PathBuf>) -> Self {
        Self {
            room: Shared::default(),
            caught: Shared::default(),
            is_asked: AtomicBool::new(false),
            rate: AtomicF32::new(0.0),
            seconds: AtomicF32::new(0.0),
            tempo: AtomicF32::new(0.0),
            count: AtomicI32::new(4),
            unit: AtomicI32::new(4),
            news: Mutex::new(None),
            folder,
        }
    }

    /// How much is remembered.
    pub fn seconds(&self) -> f32 {
        self.seconds.load(Ordering::Relaxed)
    }

    /// What became of the last catch, for a while.
    pub fn news(&self) -> Option<News> {
        let news = self.news.lock().unwrap_or_else(PoisonError::into_inner);
        let lasts = |news: &News| if news.file.is_some() { FILE_LASTS } else { NEWS_LASTS };
        let news = news.as_ref().filter(|(since, news)| since.elapsed() < lasts(news));
        news.map(|(_, news)| news.clone())
    }

    fn tell(&self, text: String) {
        self.show(News { text, ..News::default() });
    }

    pub fn show(&self, news: News) {
        *self.news.lock().unwrap_or_else(PoisonError::into_inner) = Some((Instant::now(), news));
    }

    /// Keeps the time signature of the song.
    pub fn count_in(&self, count: Option<i32>, unit: Option<i32>) {
        self.count.store(count.unwrap_or(4), Ordering::Relaxed);
        self.unit.store(unit.unwrap_or(4), Ordering::Relaxed);
    }

    /// Writes a jam as tab for these strings. Takes a while, so not for the window's thread.
    pub fn write_tab(&self, jam: &Path, meter: Option<Meter>, strings: &[i32]) {
        self.tell("Finding the notes...".to_owned());
        match jam::write_tab(jam, meter, strings) {
            Ok((file, text)) => self.show(News { text, file: Some(file), jam: None }),
            // The jam is still there.
            Err(text) => self.show(News { text, file: Some(jam.to_owned()), jam: None }),
        }
    }

    /// Sets memory aside, so not for the audio thread.
    fn make_room(&self) {
        loop {
            let rate = self.rate.load(Ordering::Acquire);
            if rate <= 0.0 {
                return;
            }
            let room = Some(Box::new(Ring::new(rate)));
            // Freed here, once the lock is open again.
            let _replaced = std::mem::replace(&mut *self.room.wait(), room);
            // The host may have changed the rate meanwhile, and this room is of no use then.
            if self.rate.load(Ordering::Acquire) == rate {
                return;
            }
        }
    }

    /// Has the audio thread hand over what it remembers. It starts over, in room that is made here.
    /// Not for the audio thread.
    pub fn ask(&self) {
        if self.seconds() < LEAST_SECONDS {
            self.tell("There is nothing to catch yet. Play something first.".to_owned());
            return;
        }
        self.make_room();
        self.is_asked.store(true, Ordering::Release);
    }

    /// Does what [`Catcher::hear`] asked for. Not for the audio thread.
    pub fn run(&self, errand: Errand) {
        match errand {
            Errand::Room => self.make_room(),
            Errand::Save => {
                let caught = self.caught.wait().take();
                if let Some(ring) = caught {
                    self.tell("Saving what you played...".to_owned());
                    match self.save(*ring) {
                        Ok(news) => self.show(news),
                        Err(why) => self.tell(why),
                    }
                }
            }
        }
    }

    fn save(&self, ring: Ring) -> Result<News, String> {
        let folder = self.folder.as_deref().ok_or("There is no folder for music")?;
        let (rate, seconds) = (ring.rate, ring.seconds());
        let tempo = self.tempo.load(Ordering::Relaxed);
        let name = if tempo > 0.0 { format!("Jam {tempo:.0} BPM") } else { "Jam".to_owned() };
        let path = save_as(folder, &name, rate, &ring.in_order())?;
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let (count, unit) = (self.count.load(Ordering::Relaxed), self.unit.load(Ordering::Relaxed));
        let meter = Meter { tempo: f64::from(tempo), count, unit };
        let text = format!("Saved the last {seconds:.0} s: {file}");
        Ok(News { text, file: Some(path), jam: Some((tempo > 0.0).then_some(meter)) })
    }
}

fn save_as(folder: &Path, name: &str, rate: f32, frames: &[Frame]) -> Result<PathBuf, String> {
    files::save_new(folder, name, "wav", &wav::write(rate as u32, frames))
        .map_err(|error| format!("Can't save in {}: {error}", folder.display()))
}

/// The audio thread's side.
pub struct Catcher {
    rate: f32,
    ring: Option<Box<Ring>>,
    is_wanted: bool,
    /// Samples until the pause isn't worth remembering any more.
    rings: usize,
    /// How far the sound is back after a pause, from 0 to 1.
    back: f32,
    /// How many samples of a pause were left out.
    skipped: usize,
}

impl Catcher {
    /// Not for the audio thread.
    pub fn new(rate: f32, control: &CatchControl) -> Self {
        control.rate.store(rate, Ordering::Release);
        let _outdated = control.room.wait().take();
        control.seconds.store(0.0, Ordering::Relaxed);
        control.is_asked.store(false, Ordering::Relaxed);
        Self { rate, ring: None, is_wanted: false, rings: 0, back: 0.0, skipped: 0 }
    }

    /// Remembers the guitar as it comes in. Memory is only asked for once there is something to
    /// remember.
    pub fn hear(
        &mut self,
        control: &CatchControl,
        left: &[f32],
        right: &[f32],
        tempo: Option<f64>,
    ) -> Option<Errand> {
        let peak = left.iter().chain(right).fold(0.0f32, |peak, x| peak.max(x.abs()));
        if peak > db_to_gain(QUIET_DB) && peak.is_finite() {
            self.rings = (RINGS_SECONDS * self.rate) as usize;
        }
        let mut errand = None;
        if self.ring.is_none() || control.is_asked.load(Ordering::Acquire) {
            // What was caught before must be gone, or there is nowhere to put this.
            let is_clear = control.caught.peek().is_some_and(|caught| caught.is_none());
            // Room from before the rate changed doesn't fit. It stays where it is until another
            // replaces it, as this thread must not free it.
            let fresh = control.room.peek().filter(|_| is_clear).and_then(|mut room| {
                let fits = room.as_ref().is_some_and(|room| room.rate == self.rate);
                if fits { room.take() } else { None }
            });
            if let Some(fresh) = fresh {
                self.is_wanted = false;
                control.is_asked.store(false, Ordering::Relaxed);
                control.tempo.store(tempo.unwrap_or(0.0) as f32, Ordering::Relaxed);
                if let Some(old) = self.ring.replace(fresh) {
                    control.seconds.store(0.0, Ordering::Relaxed);
                    // Only this thread puts anything there, and the other only looks briefly.
                    *control.caught.wait() = Some(old);
                    errand = Some(Errand::Save);
                }
            }
        }
        if self.rings == 0 {
            self.back = 0.0;
            self.skipped += left.len();
            return errand;
        }
        let Some(ring) = &mut self.ring else {
            let is_new = !std::mem::replace(&mut self.is_wanted, true);
            return is_new.then_some(Errand::Room);
        };
        self.rings = self.rings.saturating_sub(left.len());
        // What is left of a pause ends between the same two beats, so that all of it keeps time.
        let skipped = std::mem::take(&mut self.skipped);
        if let Some(tempo) = tempo.filter(|tempo| *tempo > 10.0 && ring.seconds() > 0.0) {
            let beat = f64::from(self.rate) * 60.0 / tempo;
            let rest = (skipped as f64 % beat).round() as usize;
            (0..rest).for_each(|_| ring.push([0.0; 2]));
        }
        let step = 1.0 / (SEAM_SECONDS * self.rate);
        for (left, right) in left.iter().zip(right) {
            self.back = (self.back + step).min(1.0);
            ring.push([*left, *right].map(|x| if x.is_finite() { self.back * x } else { 0.0 }));
        }
        control.seconds.store(ring.seconds(), Ordering::Relaxed);
        errand
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 8_000.0;

    struct Session {
        control: CatchControl,
        catcher: Catcher,
        folder: PathBuf,
    }

    impl Session {
        fn new(name: &str) -> Self {
            let name = format!("mercy jams {name} {}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            let control = CatchControl::saving_in(Some(folder.clone()));
            Self { catcher: Catcher::new(RATE, &control), control, folder }
        }

        /// As a host would, with a thread for errands that is always in time.
        fn play(&mut self, sound: &[f32]) {
            for block in sound.chunks(100) {
                if let Some(errand) = self.catcher.hear(&self.control, block, block, Some(98.6)) {
                    self.control.run(errand);
                }
            }
        }

        fn saved(&self, name: &str) -> Vec<f32> {
            let audio = wav::read(&std::fs::read(self.folder.join(name)).unwrap()).unwrap();
            audio.frames.iter().map(|frame| frame[0]).collect()
        }
    }

    impl Drop for Session {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    /// Counts up, so every sample can be told from the others.
    fn count(from: usize, seconds: f32) -> Vec<f32> {
        (from..from + (seconds * RATE) as usize).map(|i| 0.1 + i as f32 * 1e-7).collect()
    }

    #[test]
    fn the_last_two_minutes_are_saved_and_it_starts_over() {
        let mut session = Session::new("long");
        let sound = count(0, 150.0);
        session.play(&sound);
        assert!((session.control.seconds() - LONGEST_SECONDS).abs() < 0.1);
        session.control.ask();
        let more = count(5_000_000, 3.0);
        session.play(&more);
        let saved = session.saved("Jam 99 BPM 1.wav");
        assert!(saved == sound[sound.len() - (LONGEST_SECONDS * RATE) as usize..]);
        let news = session.control.news().unwrap();
        assert!(news.text.contains("last 120 s") && news.file.is_some() && news.jam.is_some());
        session.control.ask();
        session.play(&count(0, 0.1));
        assert!(session.saved("Jam 99 BPM 2.wav") == more, "nothing is lost or caught twice");
    }

    #[test]
    fn pauses_are_left_out_and_silence_takes_no_memory() {
        let mut session = Session::new("pauses");
        session.play(&vec![0.0001; 80_000]);
        assert!(session.catcher.ring.is_none(), "hum needs no room");
        session.control.ask();
        assert!(session.control.news().unwrap().text.contains("nothing to catch"));
        session.play(&count(0, 4.0));
        session.play(&vec![0.0; (60.0 * RATE) as usize]);
        session.play(&count(0, 4.0));
        let seconds = session.control.seconds();
        // And up to a beat, at 98.6 bpm, so that it goes on in time.
        let left = seconds - 8.0 - RINGS_SECONDS;
        assert!((-0.1..0.7).contains(&left), "{seconds} s");
        // The first block only asks for room.
        let beats = (68.0 - 100.0 / f64::from(RATE) - f64::from(seconds)) * 98.6 / 60.0;
        assert!((beats - beats.round()).abs() < 0.01, "{beats} beats were left out");
    }

    #[test]
    fn room_for_another_rate_is_left_to_the_other_thread() {
        let control = CatchControl::saving_in(None);
        let mut catcher = Catcher::new(RATE, &control);
        // As if it was made just before the rate changed and arrived after.
        *control.room.wait() = Some(Box::new(Ring::new(2.0 * RATE)));
        assert_eq!(catcher.hear(&control, &[0.1; 64], &[0.1; 64], None), Some(Errand::Room));
        assert!(catcher.ring.is_none() && control.room.wait().is_some(), "taken and freed");
        control.run(Errand::Room);
        assert_eq!(catcher.hear(&control, &[0.1; 64], &[0.1; 64], None), None);
        assert!(catcher.ring.is_some_and(|ring| ring.rate == RATE));
    }

    #[test]
    fn a_folder_that_cannot_be_written_is_told() {
        let file = std::env::temp_dir().join(format!("mercy jam file {}", std::process::id()));
        std::fs::write(&file, b"in the way").unwrap();
        let control = CatchControl::saving_in(Some(file.clone()));
        let mut catcher = Catcher::new(RATE, &control);
        for block in count(0, 3.0).chunks(100) {
            if let Some(errand) = catcher.hear(&control, block, block, None) {
                control.run(errand);
            }
        }
        control.ask();
        let errand = catcher.hear(&control, &[0.1; 64], &[0.1; 64], None);
        assert_eq!(errand, Some(Errand::Save));
        control.run(Errand::Save);
        assert!(control.news().unwrap().text.starts_with("Can't save"), "{:?}", control.news());
        std::fs::remove_file(file).unwrap();
    }
}
