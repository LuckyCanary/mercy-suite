//! Tells Reaper to record and to stop, through two small files that `Lesson Video.lua` reads and
//! writes while it runs there.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

const PATIENCE: Duration = Duration::from_secs(5);
/// The script writes twice a second. After this long it isn't running any more.
const ALIVE: Duration = Duration::from_secs(3);
/// While it saves a video, Reaper does nothing else.
const SAVING: Duration = Duration::from_secs(600);

/// What the lesson in Reaper's project is, as words for its title.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lesson {
    pub name: String,
    /// What is played in it.
    pub about: String,
    /// Which one of the tab it is.
    pub number: String,
    pub tempo: String,
}

/// What Reaper is doing, as of a moment ago.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    /// The number of the last wish it has seen.
    pub seen: u64,
    pub is_recording: bool,
    /// Where the recording starts in the project, in seconds.
    pub start: f64,
    pub project: String,
    /// Why it couldn't do it.
    pub trouble: String,
    /// How many takes of a lesson there are, with the one that is being recorded.
    pub takes: usize,
    /// The one that is seen and heard, from 1.
    pub shown: usize,
    pub is_saving: bool,
    /// The last video that was saved, until something is recorded again.
    pub saved: Option<PathBuf>,
    pub lesson: Lesson,
    /// Some pictures of that video in one, a line about it, and what is wrong with it.
    pub stills: Option<PathBuf>,
    pub about: String,
    pub wrong: Vec<String>,
}

impl Told {
    fn read(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let mut next = || lines.next().map(str::to_owned);
        let (seen, state) = (next()?.parse().ok()?, next()?);
        let mut told = Self {
            seen,
            is_recording: state == "recording",
            is_saving: state == "saving",
            start: next()?.parse().ok()?,
            project: next()?,
            trouble: next().unwrap_or_default(),
            ..Self::default()
        };
        let takes = next().unwrap_or_default();
        let mut takes = takes.split(' ').map(|number| number.parse().unwrap_or_default());
        told.takes = takes.next().unwrap_or_default();
        told.shown = takes.next().unwrap_or_default();
        let path = |line: Option<String>| line.filter(|x| !x.is_empty()).map(PathBuf::from);
        told.saved = path(next());
        let words = next().unwrap_or_default();
        let mut words = words.split('\t').map(str::to_owned);
        let mut word = || words.next().unwrap_or_default();
        told.lesson = Lesson { name: word(), about: word(), number: word(), tempo: word() };
        told.stills = path(next());
        told.about = next().unwrap_or_default();
        told.wrong = lines.filter(|line| !line.is_empty()).map(str::to_owned).collect();
        Some(told)
    }
}

/// `takes` goes on with the next take of a lesson until it is stopped.
fn records(wish: &str) -> bool {
    ["record", "takes"].contains(&wish)
}

#[derive(Clone)]
pub struct Reaper {
    folder: PathBuf,
}

impl Reaper {
    pub fn new(folder: &Path) -> Self {
        Self { folder: folder.to_owned() }
    }

    /// Lets the script end.
    pub fn say_goodbye(&self) {
        self.wish("close");
    }

    fn write(&self, number: u64, wish: &str) -> std::io::Result<()> {
        let draft = self.folder.join("wish.part");
        std::fs::write(&draft, format!("{number}\n{wish}\n"))?;
        std::fs::rename(draft, self.folder.join("wish.txt"))
    }

    /// Nothing if the script isn't running.
    pub fn told(&self) -> Option<Told> {
        let file = self.folder.join("reaper.txt");
        let written = std::fs::metadata(&file).ok()?.modified().ok()?;
        let age = SystemTime::now().duration_since(written).unwrap_or_default();
        let told = Told::read(&std::fs::read_to_string(file).ok()?)?;
        (age < if told.is_saving { SAVING } else { ALIVE }).then_some(told)
    }

    /// Puts a video into the project, of which `seconds` are from before Reaper's recording.
    pub fn add_video(&self, video: &Path, seconds: f64) -> Result<(), String> {
        self.ask(&format!("video\n{seconds:.4}\n{}", video.display())).map(|_| ())
    }

    /// Asks for what needs no answer: what comes of it is told anyway.
    /// The number of the wish, if Reaper is there.
    fn wish(&self, wish: &str) -> Option<u64> {
        let number = self.told()?.seen + 1;
        self.write(number, wish).ok().map(|()| number)
    }

    /// Shows and plays a take, or stops it.
    pub fn look_at(&self, take: usize) {
        self.wish(&format!("take\n{take}"));
    }

    /// Saves the take that is shown as a video, which ends some seconds after its last note. The
    /// number is that of the wish.
    pub fn save(&self, later: f64) -> Option<u64> {
        self.wish(&format!("save\n{later:.2}"))
    }

    /// Goes on to the next lesson of the tab.
    pub fn next_lesson(&self) {
        self.wish("next");
    }

    /// Asks for `record`, `takes` or `stop`, and waits until Reaper has done so.
    pub fn ask(&self, wish: &str) -> Result<Told, String> {
        let asked = Instant::now();
        let before = loop {
            match self.told() {
                Some(told) => break told,
                // The script's file is gone for a moment whenever it writes a new one.
                None if asked.elapsed() < Duration::from_millis(300) => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                None => return Err("Reaper isn't listening. Click Lesson Video there.".to_owned()),
            }
        };
        let number = before.seen + 1;
        self.write(number, wish).map_err(|error| format!("Can't reach Reaper: {error}"))?;
        let asked = Instant::now();
        while asked.elapsed() < PATIENCE {
            if let Some(told) = self.told().filter(|told| told.seen >= number) {
                if !told.trouble.is_empty() {
                    return Err(format!("Reaper: {}", told.trouble));
                }
                if told.is_recording == records(wish) {
                    return Ok(told);
                }
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        Err("Reaper doesn't answer. Is a window open in it that waits for you?".to_owned())
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A folder with a Reaper in it that does what it is asked, or tells why not. It goes on until
    /// the folder is gone.
    pub fn play_reaper(name: &str, trouble: &'static str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("mercy studio {name} {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let its_folder = folder.clone();
        let tell = move |seen: u64, state: &str, trouble: &str| {
            let text = format!("{seen}\n{state}\n12.5\nLesson.rpp\n{trouble}\n");
            let draft = its_folder.join("reaper.part");
            std::fs::write(&draft, text)
                .and_then(|()| std::fs::rename(draft, its_folder.join("reaper.txt")))
                .is_ok()
        };
        assert!(tell(4, "stopped", ""));
        let wish = folder.join("wish.txt");
        std::thread::spawn(move || {
            let (mut seen, mut state, mut why) = (4, "stopped", "");
            while tell(seen, state, why) {
                let text = std::fs::read_to_string(&wish).unwrap_or_default();
                let mut lines = text.lines();
                let (number, word) = (lines.next().unwrap_or("0"), lines.next().unwrap_or(""));
                let number: u64 = number.parse().unwrap();
                if number > seen {
                    seen = number;
                    why = if records(word) { trouble } else { "" };
                    let records = records(word) && trouble.is_empty();
                    state = if records { "recording" } else { "stopped" };
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        folder
    }

    #[test]
    fn takes_are_told_but_not_by_an_older_script() {
        let told = Told::read("7\nrecording\n0.0\nC.rpp\n\n3 2\n").unwrap();
        assert_eq!((told.takes, told.shown), (3, 2));
        assert!(told.saved.is_none() && !told.is_saving);
        let told = Told::read("8\nsaving\n0.0\nC.rpp\n\n3 2\nC:/x/C lesson.mp4\n").unwrap();
        assert!(told.is_saving && !told.is_recording);
        assert_eq!(told.saved, Some(PathBuf::from("C:/x/C lesson.mp4")));
        assert!(told.stills.is_none() && told.wrong.is_empty() && told.lesson.name.is_empty());
        let text = "9\nstopped\n0.0\nC.rpp\n\n3 2\nC.mp4\nC major\t\t3\t90\nstills.bmp\n0:20\nBad.\nWorse.\n\n";
        let told = Told::read(text).unwrap();
        let lesson = &told.lesson;
        assert_eq!(
            [&lesson.name, &lesson.about, &lesson.number, &lesson.tempo],
            ["C major", "", "3", "90"]
        );
        assert_eq!(told.stills, Some(PathBuf::from("stills.bmp")));
        assert_eq!((told.about.as_str(), told.wrong.len()), ("0:20", 2));
        assert_eq!(Told::read("7\nstopped\n0.0\nC.rpp\n").unwrap().takes, 0);
    }

    #[test]
    fn it_records_and_stops() {
        let folder = play_reaper("link", "");
        let reaper = Reaper::new(&folder);
        let told = reaper.ask("takes").unwrap();
        assert!(told.is_recording && told.start == 12.5 && told.project == "Lesson.rpp");
        assert!(!reaper.ask("stop").unwrap().is_recording);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn it_tells_why_reaper_does_not_record() {
        let folder = play_reaper("refusal", "No track is armed.");
        assert_eq!(Reaper::new(&folder).ask("takes").unwrap_err(), "Reaper: No track is armed.");
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(Reaper::new(&folder).ask("takes").unwrap_err().contains("isn't listening"));
    }
}
