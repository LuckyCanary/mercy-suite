//! Always remembers the last minutes that were played, so that an idea isn't lost because nothing
//! was recording.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nice_plug::prelude::AtomicF32;

use super::handover::Shared;
use super::{Frame, db_to_gain};
use crate::takes::jam::{self, Meter};
use crate::{files, library, wav};

pub const LONGEST_SECONDS: f32 = 120.0;
/// Some tests ask for rates that would take a gigabyte. Above 192 kHz less is remembered.
const MOST_FRAMES: usize = LONGEST_SECONDS as usize * 192_000;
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

const GUITAR_ONLY: &str = "guitar only";

/// Room for all of it, written around and around.
struct Ring {
    frames: Vec<Frame>,
    /// The same with the effects, or empty if that isn't wanted.
    effects: Vec<Frame>,
    rate: f32,
    next: usize,
    is_full: bool,
}

impl Ring {
    fn new(rate: f32, has_effects: bool) -> Self {
        let room = || {
            let mut frames = vec![[0.0; 2]; ((LONGEST_SECONDS * rate) as usize).min(MOST_FRAMES)];
            // The system only hands memory over once it is written to, which would otherwise be on
            // the audio thread.
            let touch = |frame: &mut Frame| *std::hint::black_box(frame) = [0.0; 2];
            frames.iter_mut().step_by(256).for_each(touch);
            frames
        };
        let effects = if has_effects { room() } else { Vec::new() };
        Self { frames: room(), effects, rate, next: 0, is_full: false }
    }

    fn push(&mut self, frame: Frame) {
        self.frames[self.next] = frame;
        if let Some(place) = self.effects.get_mut(self.next) {
            *place = [0.0; 2];
        }
        self.next += 1;
        if self.next == self.frames.len() {
            (self.next, self.is_full) = (0, true);
        }
    }

    fn seconds(&self) -> f32 {
        let length = if self.is_full { self.frames.len() } else { self.next };
        length as f32 / self.rate
    }

    /// The guitar and what the effects made of it, from the oldest on. The effects are late by so
    /// many frames.
    fn in_order(mut self, latency: usize) -> (Vec<Frame>, Vec<Frame>) {
        for frames in [&mut self.frames, &mut self.effects] {
            match self.is_full {
                true if !frames.is_empty() => frames.rotate_left(self.next),
                true => {}
                false => frames.truncate(self.next),
            }
        }
        self.effects.drain(..latency.min(self.effects.len()));
        (self.frames, self.effects)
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
    /// The last jam, for as long as the plugin is there.
    jam: Mutex<Option<News>>,
    has_effects: AtomicBool,
    /// Whether the plugin plays. Held by whatever works for it on another thread.
    active: Mutex<bool>,
    /// How late the effects are, in samples.
    latency: AtomicUsize,
    /// Where the choice is remembered on this computer.
    file: Option<PathBuf>,
    folder: Option<PathBuf>,
}

impl Default for CatchControl {
    fn default() -> Self {
        let mut control = Self::saving_in(files::music_folder().map(|folder| folder.join("Jams")));
        // Tests must not depend on what is remembered on this computer, or change it.
        if !cfg!(test) {
            control.file = library::default_folder().map(|folder| folder.with_file_name("catch"));
            let text = control.file.as_ref().and_then(|file| std::fs::read_to_string(file).ok());
            let has_effects = text.is_none_or(|text| text.trim() != GUITAR_ONLY);
            control.has_effects.store(has_effects, Ordering::Relaxed);
        }
        control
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
            jam: Mutex::new(None),
            has_effects: AtomicBool::new(true),
            active: Mutex::new(false),
            latency: AtomicUsize::new(0),
            file: None,
            folder,
        }
    }

    /// Whether the sound with the effects is saved beside the guitar.
    pub fn has_effects(&self) -> bool {
        self.has_effects.load(Ordering::Relaxed)
    }

    /// From the next catch on, as what was played so far is only there in one way. Not for the audio
    /// thread.
    pub fn choose_effects(&self, has_effects: bool) {
        if self.has_effects.swap(has_effects, Ordering::Relaxed) == has_effects {
            return;
        }
        if let Some(file) = &self.file {
            // It works without remembering, too.
            let _ = file.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(file, if has_effects { "with effects" } else { GUITAR_ONLY });
        }
    }

    /// The last jam that was saved.
    pub fn jam(&self) -> Option<News> {
        self.jam.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn keep(&self, jam: News) {
        *self.jam.lock().unwrap_or_else(PoisonError::into_inner) = Some(jam);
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
        let _active = self.at_work();
        self.tell("Finding the notes...".to_owned());
        match jam::write_tab(jam, meter, strings) {
            Ok((file, text)) => self.show(News { text, file: Some(file), jam: None }),
            // The jam is still there.
            Err(text) => self.show(News { text, file: Some(jam.to_owned()), jam: None }),
        }
    }

    /// To be held while working on another thread than the host's.
    fn at_work(&self) -> MutexGuard<'_, bool> {
        self.active.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for what is still being done, and lets no more memory be set aside. A host may unload
    /// the plugin right after, and the code of a thread that still runs would be gone.
    pub fn rest(&self) {
        *self.at_work() = false;
    }

    /// Sets memory aside, so not for the audio thread. `rest` waits for it while the lock is held.
    fn make_room(&self, active: &MutexGuard<'_, bool>) {
        if !**active {
            return;
        }
        loop {
            let rate = self.rate.load(Ordering::Acquire);
            if rate <= 0.0 {
                return;
            }
            let room = Some(Box::new(Ring::new(rate, self.has_effects())));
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
        self.make_room(&self.at_work());
        self.is_asked.store(true, Ordering::Release);
    }

    /// Does what [`Catcher::hear`] asked for. Not for the audio thread.
    pub fn run(&self, errand: Errand) {
        let active = self.at_work();
        match errand {
            Errand::Room => self.make_room(&active),
            Errand::Save => {
                let caught = self.caught.wait().take();
                if let Some(ring) = caught {
                    self.tell("Saving what you played...".to_owned());
                    match self.save(*ring) {
                        Ok(news) => {
                            self.keep(news.clone());
                            self.show(news);
                        }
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
        let (guitar, effects) = ring.in_order(self.latency.load(Ordering::Relaxed));
        let path = files::save_new(folder, &name, "wav", &wav::write(rate as u32, &guitar))
            .map_err(|error| format!("Can't save in {}: {error}", folder.display()))?;
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let mut more = "";
        if !effects.is_empty() {
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            let beside = path.with_file_name(format!("{name} with effects.wav"));
            std::fs::write(&beside, wav::write(rate as u32, &effects))
                .map_err(|error| format!("Can't save {}: {error}", beside.display()))?;
            more = ", and with effects";
        }
        let (count, unit) = (self.count.load(Ordering::Relaxed), self.unit.load(Ordering::Relaxed));
        let meter = Meter { tempo: f64::from(tempo), count, unit };
        let text = format!("Saved the last {seconds:.0} s: {file}{more}");
        Ok(News { text, file: Some(path), jam: Some((tempo > 0.0).then_some(meter)) })
    }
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
    /// Where the buffer that was heard last begins in the ring, and how far the sound was back then.
    heard: Option<(usize, f32)>,
}

impl Catcher {
    /// Not for the audio thread.
    pub fn new(rate: f32, control: &CatchControl) -> Self {
        *control.at_work() = true;
        control.rate.store(rate, Ordering::Release);
        let _outdated = control.room.wait().take();
        control.seconds.store(0.0, Ordering::Relaxed);
        control.is_asked.store(false, Ordering::Relaxed);
        Self { rate, ring: None, is_wanted: false, rings: 0, back: 0.0, skipped: 0, heard: None }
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
        self.heard = None;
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
        self.heard = Some((ring.next, self.back));
        for (left, right) in left.iter().zip(right) {
            self.back = (self.back + step).min(1.0);
            ring.push([*left, *right].map(|x| if x.is_finite() { self.back * x } else { 0.0 }));
        }
        control.seconds.store(ring.seconds(), Ordering::Relaxed);
        errand
    }

    /// Takes in what the effects made of the buffer that [`hear`](Self::hear) got before.
    pub fn hear_effects(
        &mut self,
        control: &CatchControl,
        left: &[f32],
        right: &[f32],
        latency: usize,
    ) {
        control.latency.store(latency, Ordering::Relaxed);
        let (Some((from, mut back)), Some(ring)) = (self.heard.take(), &mut self.ring) else {
            return;
        };
        let room = ring.effects.len();
        if room == 0 {
            return;
        }
        let seam = SEAM_SECONDS * self.rate;
        // Echoes may still sound where a pause is left out.
        let ends = self.rings == 0;
        let count = left.len();
        for (index, (left, right)) in left.iter().zip(right).enumerate() {
            back = (back + 1.0 / seam).min(1.0);
            let ahead = ((count - 1 - index) as f32 / seam).min(1.0);
            let gain = if ends { back.min(ahead) } else { back };
            ring.effects[(from + index) % room] =
                [*left, *right].map(|x| if x.is_finite() { gain * x } else { 0.0 });
        }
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
                let made: Vec<f32> = block.iter().map(|x| 0.5 * x).collect();
                self.catcher.hear_effects(&self.control, &made, &made, 0);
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
    fn the_effects_are_saved_beside_the_guitar_and_in_time_with_it() {
        let mut session = Session::new("effects");
        // Longer than there is room for, and as late as a pitch shifter is.
        let late = 300;
        let sound = count(0, 130.0);
        let mut made = vec![0.0; late];
        made.extend(sound.iter().map(|x| 0.5 * x));
        for (block, made) in sound.chunks(100).zip(made.chunks(100)) {
            if let Some(errand) = session.catcher.hear(&session.control, block, block, None) {
                session.control.run(errand);
            }
            session.catcher.hear_effects(&session.control, made, made, late);
        }
        session.control.ask();
        session.play(&count(0, 0.1));
        let guitar = session.saved("Jam 99 BPM 1.wav");
        let effects = session.saved("Jam 99 BPM 1 with effects.wav");
        assert_eq!(effects.len(), guitar.len() - late);
        for (index, (guitar, effects)) in guitar.iter().zip(&effects).enumerate() {
            assert!((0.5 * guitar - effects).abs() < 1e-6, "{index}: {effects} for {guitar}");
        }
        assert!(session.control.jam().unwrap().text.contains("with effects"));

        // Without them once what was already heard with them is saved.
        session.control.choose_effects(false);
        session.play(&count(0, 3.0));
        session.control.ask();
        session.play(&count(0, 3.0));
        session.control.ask();
        session.play(&count(0, 0.1));
        assert!(session.folder.join("Jam 99 BPM 2 with effects.wav").exists());
        assert!(session.folder.join("Jam 99 BPM 3.wav").exists());
        assert!(!session.folder.join("Jam 99 BPM 3 with effects.wav").exists());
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
        *control.room.wait() = Some(Box::new(Ring::new(2.0 * RATE, true)));
        assert_eq!(catcher.hear(&control, &[0.1; 64], &[0.1; 64], None), Some(Errand::Room));
        assert!(catcher.ring.is_none() && control.room.wait().is_some(), "taken and freed");
        control.run(Errand::Room);
        assert_eq!(catcher.hear(&control, &[0.1; 64], &[0.1; 64], None), None);
        assert!(catcher.ring.is_some_and(|ring| ring.rate == RATE));
    }

    #[test]
    fn it_waits_for_what_is_being_done_before_the_plugin_goes() {
        let control = CatchControl::saving_in(None);
        let _catcher = Catcher::new(RATE, &control);
        let is_done = AtomicBool::new(false);
        std::thread::scope(|scope| {
            let work = control.at_work();
            let rest = scope.spawn(|| {
                control.rest();
                assert!(is_done.load(Ordering::Relaxed), "it went before the work was done");
            });
            std::thread::sleep(Duration::from_millis(30));
            is_done.store(true, Ordering::Relaxed);
            drop(work);
            rest.join().unwrap();
        });
        control.run(Errand::Room);
        assert!(control.room.wait().is_none(), "nothing new is started");
        let _catcher = Catcher::new(RATE, &control);
        control.run(Errand::Room);
        assert!(control.room.wait().is_some(), "until it plays again");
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
