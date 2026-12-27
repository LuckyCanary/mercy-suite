//! Looks for files in a folder and all folders in it, a little in each frame.
//!
//! A thread could outlast the plugin, and looking through a whole drive at once would hold up the
//! window.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::files::{Entry, MOST_ENTRIES, entries};

/// How long a frame may be held up. A single folder is always read to its end.
const PATIENCE: Duration = Duration::from_millis(4);
/// Somebody who searches a whole drive has to stop somewhere.
const MOST_FOLDERS: usize = 50_000;

pub struct Hunt {
    root: PathBuf,
    extension: &'static str,
    waiting: VecDeque<PathBuf>,
    looked_in: usize,
    /// The nearest folders first, each in order, so nothing that is listed moves later.
    pub found: Vec<Entry>,
}

impl Hunt {
    pub fn new(root: &Path, extension: &'static str) -> Self {
        let waiting = [root.to_owned()].into();
        Self { root: root.to_owned(), extension, waiting, looked_in: 0, found: Vec::new() }
    }

    pub fn is_over(&self) -> bool {
        self.waiting.is_empty() || self.is_cut_short()
    }

    /// Whether there may be more than was found.
    pub fn is_cut_short(&self) -> bool {
        self.found.len() >= MOST_ENTRIES || self.looked_in >= MOST_FOLDERS
    }

    pub fn go_on(&mut self) {
        let began = Instant::now();
        while !self.is_over() && began.elapsed() < PATIENCE {
            let Some(folder) = self.waiting.pop_front() else { return };
            self.looked_in += 1;
            for entry in entries(&folder, self.extension) {
                if !entry.is_folder {
                    let inner = entry.path.strip_prefix(&self.root).unwrap_or(&entry.path);
                    let name = named(&entry.name, inner.parent());
                    self.found.push(Entry { name, ..entry });
                } else if !entry.path.is_symlink() {
                    // A link may lead back to where it is.
                    self.waiting.push_back(entry.path);
                }
            }
        }
    }
}

/// A file's name with the folder it is in, which is cut off first where both don't fit.
pub fn named(name: &str, folder: Option<&Path>) -> String {
    let folder = folder.map(|folder| folder.display().to_string().replace('\\', "/"));
    match folder.filter(|folder| !folder.is_empty()) {
        Some(folder) => format!("{name}, {folder}"),
        None => name.to_owned(),
    }
}

/// Whether every word is somewhere in the name. The words are in lower case.
pub fn matches(name: &str, words: &str) -> bool {
    let name = name.to_lowercase();
    words.split_whitespace().all(|word| name.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_finds_what_is_deep_inside_with_the_nearest_first() {
        let temporary = crate::library::tests::Folder::new("hunt");
        let root = &temporary.0;
        std::fs::create_dir_all(root.join("Marshall/Plexi")).unwrap();
        for name in ["Marshall/Plexi/Loud.nam", "Marshall/JCM.NAM", "Marshall/a.wav", "Z.nam"] {
            std::fs::write(root.join(name), b"").unwrap();
        }
        let mut hunt = Hunt::new(root, "nam");
        while !hunt.is_over() {
            hunt.go_on();
        }
        let names: Vec<_> = hunt.found.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["Z.nam", "JCM.NAM, Marshall", "Loud.nam, Marshall/Plexi"]);
        assert!(!hunt.is_cut_short());
        assert!(matches(names[2], "loud marsh") && !matches(names[1], "loud marsh"));
    }
}
