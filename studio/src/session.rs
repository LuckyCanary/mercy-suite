//! One recording from the click to the finished file: OBS and Reaper start and stop together, on a
//! thread of its own, so that the window never waits.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use serde_json::json;

use crate::obs::{Address, Obs, Trouble};
use crate::reaper::Reaper;
use crate::scene::{self, Before, Wish};

/// OBS takes a while to open, longer after an update.
const OPENING: Duration = Duration::from_secs(45);
const STARTING: Duration = Duration::from_secs(10);
const SWITCH_ON: &str = "OBS doesn't let other programs in yet. In OBS, open Tools > WebSocket \
                         Server Settings, tick \"Enable WebSocket server\" and click OK. That is \
                         needed once.";

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Idle,
    /// With what is being done.
    Busy(&'static str),
    Recording(Instant),
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub phase: Phase,
    /// What is missing in the picture or the sound, though it records.
    pub notices: Vec<String>,
    pub trouble: String,
    pub video: Option<PathBuf>,
}

enum Order {
    Record { wish: Wish, with_reaper: bool },
    Stop,
}

/// Where the window gives its orders, and sees what came of them.
pub struct Session {
    orders: Sender<Order>,
    state: Arc<Mutex<State>>,
}

impl Session {
    /// The folder is where it notes how OBS was, in case that it can't put it back.
    pub fn new(folder: &Path, changed: impl Fn() + Send + 'static) -> Self {
        let (orders, received) = channel();
        let state = Arc::new(Mutex::new(State::default()));
        let desk = Desk {
            state: state.clone(),
            changed: Box::new(changed),
            reaper: Reaper::new(folder),
            notes: notes(folder),
        };
        std::thread::spawn(move || desk.work(&received));
        Self { orders, state }
    }

    /// For another thread that wants to know the state.
    pub fn watch(&self) -> impl Fn() -> State + Send + use<> {
        let state = self.state.clone();
        move || lock(&state).clone()
    }

    pub fn state(&self) -> State {
        lock(&self.state).clone()
    }

    pub fn record(&self, wish: Wish, with_reaper: bool) {
        let _ = self.orders.send(Order::Record { wish, with_reaper });
    }

    pub fn stop(&self) {
        let _ = self.orders.send(Order::Stop);
    }
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Desk {
    state: Arc<Mutex<State>>,
    changed: Box<dyn Fn() + Send>,
    reaper: Reaper,
    /// How OBS was before.
    notes: PathBuf,
}

fn notes(folder: &Path) -> PathBuf {
    folder.join("obs-before.json")
}

impl Desk {
    fn set(&self, change: impl FnOnce(&mut State)) {
        change(&mut lock(&self.state));
        (self.changed)();
    }

    fn work(&self, orders: &Receiver<Order>) {
        while let Ok(order) = orders.recv() {
            let Order::Record { wish, with_reaper } = order else { continue };
            self.set(|state| {
                *state = State { phase: Phase::Busy("Reaching OBS..."), ..State::default() }
            });
            let result = reach_obs(&|text| self.set(|state| state.phase = Phase::Busy(text)))
                .and_then(|mut obs| {
                    let reaper = with_reaper.then_some(&self.reaper);
                    self.film(&mut obs, &wish, reaper, orders)
                });
            self.set(|state| {
                state.phase = Phase::Idle;
                match result {
                    Ok(video) => state.video = Some(video),
                    Err(trouble) => state.trouble = trouble,
                }
            });
        }
    }

    /// Records until the order to stop, or until OBS is stopped by hand.
    fn film(
        &self,
        obs: &mut Obs,
        wish: &Wish,
        reaper: Option<&Reaper>,
        orders: &Receiver<Order>,
    ) -> Result<PathBuf, String> {
        self.set(|state| state.phase = Phase::Busy("Setting up the picture..."));
        let prepared = scene::prepare(obs, wish).map_err(|trouble| trouble.to_string())?;
        self.set(|state| state.notices = prepared.notices);
        let before = match prepared.before {
            Some(before) => {
                let _ = std::fs::write(&self.notes, before.to_json().to_string());
                Some(before)
            }
            // Left over from a recording that ended with a crash.
            None => std::fs::read(&self.notes)
                .ok()
                .and_then(|text| Before::from_json(&serde_json::from_slice(&text).ok()?)),
        };
        let filmed = self.film_prepared(obs, reaper, wish.goes_on, orders);
        // Whatever happened, the player's own scenes come back.
        let is_back = before.map_or(Ok(()), |before| put_back(obs, &before));
        if is_back.is_ok() {
            let _ = std::fs::remove_file(&self.notes);
        }
        let (video, sync) = filmed?;
        // For the tab, which is made from Reaper's recording and has to be in time with the video.
        let notes = json!({
            "layout": wish.layout.name(),
            "parts": wish.on.iter().map(|part| part.name()).collect::<Vec<_>>(),
            "reaper": sync.as_ref().map(|sync| json!({
                "project": sync.project, "start": sync.start, "video_seconds": sync.video_seconds,
            })),
        });
        let written = std::fs::write(video.with_extension("json"), notes.to_string());
        if let (Some(reaper), Some(sync)) = (reaper, &sync)
            && let Err(trouble) = reaper.add_video(&video, sync.video_seconds)
        {
            self.set(|state| state.notices.push(trouble));
        }
        is_back.map_err(|trouble| format!("The video is saved, but {trouble}"))?;
        written.map_err(|error| format!("The video is saved, but not its notes: {error}"))?;
        Ok(video)
    }

    fn film_prepared(
        &self,
        obs: &mut Obs,
        reaper: Option<&Reaper>,
        goes_on: bool,
        orders: &Receiver<Order>,
    ) -> Result<(PathBuf, Option<Sync>), String> {
        let told = |trouble: Trouble| trouble.to_string();
        obs.ask("StartRecord", json!({})).map_err(told)?;
        let (asked, since) = (Instant::now(), SystemTime::now());
        while recorded(obs).map_err(told)?.is_none() {
            if asked.elapsed() > STARTING {
                return Err("OBS didn't start to record. It may say why itself.".to_owned());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let mut sync = None;
        if let Some(reaper) = reaper {
            match reaper.ask(if goes_on { "takes" } else { "record" }) {
                Ok(told) => {
                    let video_seconds = recorded(obs).ok().flatten().unwrap_or(0.0);
                    sync = Some(Sync { project: told.project, start: told.start, video_seconds });
                }
                // The video is worth having without it.
                Err(trouble) => self.set(|state| state.notices.push(trouble)),
            }
        }
        self.set(|state| state.phase = Phase::Recording(Instant::now()));
        loop {
            match orders.recv_timeout(Duration::from_millis(500)) {
                Ok(Order::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(Order::Record { .. }) => {}
                Err(RecvTimeoutError::Timeout) => {
                    // Reaper stops by itself when a lesson is over.
                    let is_over = sync.is_some()
                        && reaper.and_then(Reaper::told).is_some_and(|told| !told.is_recording);
                    if is_over || recorded(obs).map_err(told)?.is_none() {
                        break;
                    }
                }
            }
        }
        self.set(|state| state.phase = Phase::Busy("Saving..."));
        if let Some(reaper) = reaper.filter(|_| sync.is_some())
            && let Err(trouble) = reaper.ask("stop")
        {
            self.set(|state| state.notices.push(trouble));
        }
        if recorded(obs).map_err(told)?.is_none() {
            // Stopped in OBS, which only says where it puts its videos.
            let folder = obs.ask("GetRecordDirectory", json!({})).map_err(told)?;
            let folder = folder["recordDirectory"].as_str().unwrap_or_default();
            let video = newest_video(Path::new(folder), since);
            let video = video.ok_or("The recording was stopped in OBS, which has saved it.")?;
            return Ok((video, sync));
        }
        let reply = obs.ask("StopRecord", json!({})).map_err(told)?;
        while recorded(obs).map_err(told)?.is_some() {
            std::thread::sleep(Duration::from_millis(50));
        }
        let path = reply["outputPath"].as_str().ok_or("OBS didn't say where the video is.")?;
        Ok((PathBuf::from(path), sync))
    }
}

/// Where Reaper's recording starts, in its project and in the video.
struct Sync {
    project: String,
    start: f64,
    video_seconds: f64,
}

/// The last one that was written since then.
fn newest_video(folder: &Path, since: SystemTime) -> Option<PathBuf> {
    let files = std::fs::read_dir(folder).ok()?.filter_map(|file| {
        let path = file.ok()?.path();
        let kind = path.extension()?.to_str()?.to_lowercase();
        let time = path.metadata().ok()?.modified().ok()?;
        let is_video = ["mkv", "mp4", "mov", "flv", "ts"].contains(&kind.as_str());
        (is_video && time >= since).then_some((time, path))
    });
    files.max().map(|(_, path)| path)
}

/// How many seconds are recorded, if it is recording.
fn recorded(obs: &mut Obs) -> Result<Option<f64>, Trouble> {
    let status = obs.ask("GetRecordStatus", json!({}))?;
    let seconds = status["outputDuration"].as_f64().unwrap_or(0.0) / 1_000.0;
    Ok((status["outputActive"] == true).then_some(seconds))
}

/// OBS can't change scenes for a moment after a recording.
fn put_back(obs: &mut Obs, before: &Before) -> Result<(), Trouble> {
    let mut tries = 0;
    loop {
        match scene::put_back(obs, before) {
            Err(Trouble::Refused { .. }) if tries < 10 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(200));
            }
            result => return result,
        }
    }
}

/// Connects to OBS, and opens it if it isn't.
fn reach_obs(say: &dyn Fn(&'static str)) -> Result<Obs, String> {
    let address =
        || Address::of_this_computer().ok_or("OBS isn't set up yet. Open it once.".to_owned());
    if !address()?.is_enabled {
        return Err(SWITCH_ON.to_owned());
    }
    match Obs::connect(&address()?) {
        Err(Trouble::Unreachable) => {}
        result => return result.map_err(|trouble| trouble.to_string()),
    }
    say("Opening OBS...");
    let program = PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_default())
        .join("obs-studio/bin/64bit/obs64.exe");
    open(&program)?;
    let opened = Instant::now();
    while opened.elapsed() < OPENING {
        std::thread::sleep(Duration::from_millis(500));
        match Obs::connect(&address()?) {
            Err(Trouble::Unreachable) => {}
            result => return result.map_err(|trouble| trouble.to_string()),
        }
    }
    Err("OBS doesn't answer. Look whether it asks something.".to_owned())
}

/// It finds its own files only from its folder.
fn open(program: &Path) -> Result<(), String> {
    let folder = program.parent().unwrap_or(program);
    let opened = Command::new(program).current_dir(folder).arg("--minimize-to-tray").spawn();
    opened.map(|_| ()).map_err(|error| format!("Can't open OBS: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Layout;
    use crate::reaper::tests::play_reaper;
    use crate::scene::tests::{Asked, own_scenes, with};

    fn film(folder: &Path, orders: Vec<Order>) -> (Result<PathBuf, String>, State, Asked, String) {
        let state = Arc::new(Mutex::new(State::default()));
        let desk = Desk {
            state: state.clone(),
            changed: Box::new(|| {}),
            reaper: Reaper::new(folder),
            notes: notes(folder),
        };
        let (sender, received) = channel();
        orders.into_iter().for_each(|order| sender.send(order).unwrap());
        let layout = Layout::Playthrough;
        let wish = Wish { layout, on: layout.parts().to_vec(), live_mic: false, goes_on: true };
        let video = folder.join("video.mkv").to_string_lossy().into_owned();
        let mut model = own_scenes();
        model.video = video;
        let (video, asked, model) =
            with(model, |obs| desk.film(obs, &wish, Some(&desk.reaper), &received));
        assert!(!desk.notes.exists());
        let collection = model.lock().unwrap().collection.clone();
        (video, lock(&state).clone(), asked, collection)
    }

    #[test]
    fn obs_and_reaper_record_together_and_the_scenes_come_back() {
        let folder = play_reaper("session", "");
        let (video, state, asked, collection) = film(&folder, vec![Order::Stop]);
        let notes = std::fs::read_to_string(video.unwrap().with_extension("json")).unwrap();
        assert!(notes.contains("Lesson.rpp") && notes.contains("12.5"), "{notes}");
        assert!(state.notices.is_empty(), "{:?}", state.notices);
        assert!(!Reaper::new(&folder).told().unwrap().is_recording);
        assert_eq!(collection, "Untitled");
        let at = |request: &str| asked.iter().position(|x| x.0 == request).unwrap();
        assert!(at("CreateScene") < at("StartRecord") && at("StartRecord") < at("StopRecord"));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_video_that_was_stopped_in_obs_is_found() {
        let folder =
            std::env::temp_dir().join(format!("mercy studio newest {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let since = SystemTime::now() - Duration::from_secs(5);
        for name in ["take.mkv", "take.json"] {
            std::fs::write(folder.join(name), "x").unwrap();
        }
        assert_eq!(newest_video(&folder, since), Some(folder.join("take.mkv")));
        assert_eq!(newest_video(&folder, SystemTime::now() + Duration::from_secs(5)), None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn without_reaper_there_is_still_a_video() {
        let folder = play_reaper("alone", "No track is armed.");
        let (video, state, ..) = film(&folder, vec![Order::Stop]);
        assert!(video.is_ok());
        assert_eq!(state.notices, ["Reaper: No track is armed."]);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
