//! Files that belong to an effect, such as the recorded responses of its speakers. Projects and
//! presets keep their paths.

use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// More than any file there is a use for: the longest loop at 192 kHz takes 184 MB.
pub const LARGEST: u64 = 256 << 20;

/// Builds what is in the file for a sample rate and sends it to the effect, or takes away what it
/// has if there is no file or it can't be used.
type Deliver = dyn Fn(Option<&Path>, f32) -> Result<(), String> + Send + Sync;

#[derive(Clone, Default)]
struct Choice {
    /// Empty for none.
    path: String,
    /// None until the plugin is ready to play.
    sample_rate: Option<f32>,
    is_pending: bool,
    /// Why the file can't be used, or empty.
    error: String,
    /// Why the file must not be loaded, or empty.
    refusal: String,
    /// Counts the changes, so loading notices when it was overtaken.
    turn: u64,
}

#[derive(Debug, PartialEq)]
pub enum Status {
    Empty,
    Loading,
    Ready,
    Failed(String),
}

/// A place for one file in one effect.
pub struct FileSlot {
    /// Starts with the prefix of the effect, as its settings do.
    pub id: &'static str,
    /// Of the names of the files that fit, in lower case.
    pub extension: &'static str,
    choice: Mutex<Choice>,
    /// Held while loading, so what was chosen last also arrives last.
    loading: Mutex<()>,
    deliver: Box<Deliver>,
}

impl FileSlot {
    pub fn new(
        id: &'static str,
        extension: &'static str,
        deliver: impl Fn(Option<&Path>, f32) -> Result<(), String> + Send + Sync + 'static,
    ) -> Self {
        Self {
            id,
            extension,
            choice: Mutex::default(),
            loading: Mutex::default(),
            deliver: Box::new(deliver),
        }
    }

    fn choice(&self) -> MutexGuard<'_, Choice> {
        self.choice.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub fn path(&self) -> String {
        self.choice().path.clone()
    }

    pub fn status(&self) -> Status {
        let choice = self.choice();
        match (choice.path.is_empty(), choice.is_pending, choice.error.is_empty()) {
            (true, ..) => Status::Empty,
            (_, true, _) => Status::Loading,
            (_, _, true) => Status::Ready,
            _ => Status::Failed(choice.error.clone()),
        }
    }

    pub fn is_ready(&self) -> bool {
        self.status() == Status::Ready
    }

    /// An empty path for none. The file is only read by [`load`](Self::load).
    pub fn choose(&self, path: &str) {
        let mut choice = self.choice();
        // One that failed may be there by now.
        if choice.path != path || !choice.error.is_empty() {
            choice.path = path.to_owned();
            choice.is_pending = true;
            choice.turn += 1;
        }
    }

    /// For a file that was made from what the effect already has.
    pub fn adopt(&self, path: &str) {
        let mut choice = self.choice();
        choice.path = path.to_owned();
        (choice.is_pending, choice.error) = (false, String::new());
        choice.turn += 1;
    }

    /// Keeps the file from being loaded, with the reason, or allows it again without one. Either
    /// takes effect with the next [`load`](Self::load), and the path stays.
    pub fn refuse(&self, why: &str) {
        let mut choice = self.choice();
        if choice.refusal != why {
            choice.refusal = why.to_owned();
            choice.is_pending = true;
            choice.turn += 1;
        }
    }

    /// Has the file sent again, to an effect that is new.
    pub fn renew(&self, sample_rate: f32) {
        let mut choice = self.choice();
        choice.sample_rate = Some(sample_rate);
        choice.is_pending = true;
        choice.turn += 1;
    }

    /// Whether an effect may have got something from here already.
    pub fn is_in_use(&self) -> bool {
        self.choice().sample_rate.is_some()
    }

    pub fn is_waiting(&self) -> bool {
        let choice = self.choice();
        choice.is_pending && choice.sample_rate.is_some()
    }

    /// Reads and sends what was chosen, if that hasn't happened yet. Takes its time, so it is
    /// neither for the audio thread nor for the window's.
    pub fn load(&self) {
        let _alone = self.loading.lock().unwrap_or_else(|error| error.into_inner());
        let choice = self.choice().clone();
        let (true, Some(sample_rate)) = (choice.is_pending, choice.sample_rate) else { return };
        let is_used = !choice.path.is_empty() && choice.refusal.is_empty();
        let result = (self.deliver)(is_used.then_some(Path::new(&choice.path)), sample_rate);
        let result =
            result.and(if choice.refusal.is_empty() { Ok(()) } else { Err(choice.refusal) });
        let mut now = self.choice();
        if now.turn == choice.turn {
            now.is_pending = false;
            now.error = result.err().unwrap_or_default();
        }
    }
}

/// The whole file, unless it can't be one of ours.
pub fn read(path: &Path) -> Result<Vec<u8>, String> {
    let missing = |_| "file not found".to_owned();
    // Opening something else, such as a device, could wait forever.
    if !std::fs::metadata(path).map_err(missing)?.is_file() {
        return Err("not a file".to_owned());
    }
    let file = std::fs::File::open(path).map_err(|_| "file can't be opened".to_owned())?;
    let mut bytes = Vec::new();
    file.take(LARGEST + 1).read_to_end(&mut bytes).map_err(|_| "file can't be read".to_owned())?;
    if bytes.len() as u64 > LARGEST {
        return Err("file too large".to_owned());
    }
    Ok(bytes)
}

/// Where loops and takes are saved.
pub fn music_folder() -> Option<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    Some(Path::new(&home).join("Music").join("Mercy Suite"))
}

/// Writes the first file whose name is free.
pub fn save_new(
    folder: &Path,
    name: &str,
    extension: &str,
    bytes: &[u8],
) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    let mut number = 1;
    loop {
        let path = folder.join(format!("{name} {number}.{extension}"));
        match std::fs::File::create_new(&path) {
            Ok(mut file) => return file.write_all(bytes).map(|()| path),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => number += 1,
            Err(error) => return Err(error),
        }
    }
}

/// Opens a tab in Guitar Pro, or else in whatever opens such files.
pub fn open_tab(path: &Path) {
    let guitar_pro = ["8", "7"].into_iter().find_map(|version| {
        let folders = ["ProgramFiles", "ProgramFiles(x86)"].into_iter();
        let mut programs = folders.filter_map(std::env::var_os).map(|folder| {
            Path::new(&folder).join(format!("Arobas Music/Guitar Pro {version}/GuitarPro.exe"))
        });
        programs.find(|program| program.is_file())
    });
    let program = guitar_pro.unwrap_or_else(|| {
        PathBuf::from(match () {
            () if cfg!(windows) => "explorer.exe",
            () if cfg!(target_os = "macos") => "open",
            () => "xdg-open",
        })
    });
    let _ = std::process::Command::new(program).arg(path).spawn();
}

/// Shows a file in its folder, from where it can be dragged into other programs.
pub fn reveal(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // It wants the quotes around the path alone, which only works unescaped.
        let place = format!("/select,\"{}\"", path.display());
        let _ = std::process::Command::new("explorer.exe").raw_arg(place).spawn();
    }
    #[cfg(not(windows))]
    if let Some(folder) = path.parent() {
        let open = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        let _ = std::process::Command::new(open).arg(folder).spawn();
    }
}

/// One line per file, the slot's id and the path. Versions that know no files take these lines
/// for settings whose value they can't read, and skip them.
pub fn write<'a>(slots: impl IntoIterator<Item = &'a FileSlot>) -> String {
    let mut text = String::new();
    for slot in slots {
        let path = slot.path();
        if !path.is_empty() {
            text += &format!("{} {path}\n", slot.id);
        }
    }
    text
}

/// The paths by the ids of their slots, as [`write`] wrote them. Other lines may end up in there
/// under ids no slot has.
pub fn parse(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|line| line.split_once(' '))
        .filter(|(_, value)| value.parse::<f32>().is_err())
        .map(|(id, path)| (id.to_owned(), path.to_owned()))
        .collect()
}

/// Where a file that comes with the plugin may be: in the resources of its bundle, or next to it.
#[cfg_attr(test, expect(dead_code, reason = "tests aren't a plugin"))]
pub fn beside_plugin(name: &str) -> Vec<PathBuf> {
    let folder = plugin_path().and_then(|path| Some(path.parent()?.to_owned()));
    folder.map_or(Vec::new(), |folder| {
        vec![folder.join("../Resources").join(name), folder.join(name)]
    })
}

#[cfg(windows)]
fn plugin_path() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        GetModuleFileNameW, GetModuleHandleExW,
    };
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    let mut module = std::ptr::null_mut();
    let mut path = [0u16; 1_024];
    // SAFETY: the address is in this very module, which stays loaded while it runs, and the
    // buffer is as long as it says.
    let length = unsafe {
        if GetModuleHandleExW(flags, plugin_path as *const () as *const u16, &mut module) == 0 {
            return None;
        }
        GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) as usize
    };
    (0 < length && length < path.len())
        .then(|| std::ffi::OsString::from_wide(&path[..length]).into())
}

#[cfg(not(windows))]
fn plugin_path() -> Option<PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn a_saved_recording_never_replaces_another() {
        let folder = std::env::temp_dir().join(format!("mercy-suite loops {}", std::process::id()));
        let first = save_new(&folder, "Loop", "wav", b"one").unwrap();
        let second = save_new(&folder, "Loop", "wav", b"two").unwrap();
        assert_ne!(first, second);
        assert_eq!(std::fs::read(first).unwrap(), b"one");
        assert_eq!(std::fs::read(second).unwrap(), b"two");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_was_chosen_last_arrives_last() {
        let arrived = Arc::new(Mutex::new(Vec::new()));
        let log = arrived.clone();
        let (begin, has_begun) = std::sync::mpsc::channel();
        let slot = FileSlot::new("xx_f1", "xx", move |path, _| {
            let path = path.map(|path| path.to_str().unwrap().to_owned());
            // Slow for the first, so the second is chosen meanwhile.
            if path.as_deref() == Some("a") {
                begin.send(()).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            log.lock().unwrap().push(path.clone());
            if path.as_deref() == Some("bad") { Err("no good".to_owned()) } else { Ok(()) }
        });
        slot.choose("a");
        slot.load();
        assert!(arrived.lock().unwrap().is_empty(), "nobody plays yet");
        slot.renew(48_000.0);
        std::thread::scope(|threads| {
            threads.spawn(|| slot.load());
            has_begun.recv().unwrap();
            slot.choose("b");
            assert_eq!(slot.status(), Status::Loading);
            slot.load();
        });
        assert_eq!(slot.status(), Status::Ready);
        slot.load();
        assert_eq!(*arrived.lock().unwrap(), [Some("a".to_owned()), Some("b".to_owned())]);
        slot.choose("bad");
        slot.load();
        assert_eq!(slot.status(), Status::Failed("no good".to_owned()));
        slot.choose("bad");
        assert!(slot.is_waiting(), "choosing it again tries again");
        slot.choose("");
        slot.load();
        assert_eq!(slot.status(), Status::Empty);
        assert_eq!(arrived.lock().unwrap().last(), Some(&None));
    }

    #[test]
    fn unusable_paths_are_errors() {
        assert_eq!(read(Path::new("no such file")), Err("file not found".to_owned()));
        assert_eq!(read(&std::env::temp_dir()), Err("not a file".to_owned()));
    }
}
