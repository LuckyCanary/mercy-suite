//! Choosing a file for an effect.
//!
//! The list is drawn in the window itself. A system dialog would need a thread of its own to keep
//! the host's window alive, and that thread could outlast the plugin while the dialog is open.
//! Here the list also stays open, so files can be tried one after the other while playing.
//!
//! Amps and speakers have a folder of their own in the user's music, which is only a place to
//! start from: files are played from wherever they are.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::text::{LayoutJob, TextWrapping};
use egui::{
    Align2, Button, Id, Pos2, Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui,
    UiBuilder, Vec2, pos2, vec2,
};

use super::browser::{Favourites, STAR_WIDTH, draw_star, line};
use super::controls::Hand;
use super::hunt::{Hunt, matches, named};
use super::{GAP, PAGE_HEIGHT, ROW_WIDTH, theme};
use crate::files::{self, FileSlot, Status};
use crate::params::LOOP_FILE;

const BAR_HEIGHT: f32 = 26.0;
const LINE_HEIGHT: f32 = 22.0;
const COLUMNS: usize = 3;
/// More would only make the window slow.
pub const MOST_ENTRIES: usize = 5_000;

pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_folder: bool,
}

struct Open {
    slot: Arc<FileSlot>,
    /// What the file is for.
    purpose: String,
    entries: Vec<Entry>,
}

/// The page for choosing a file.
#[derive(Default)]
pub struct Picker {
    open: Option<Open>,
    /// The folder shown last. None for the list of drives.
    folder: Option<PathBuf>,
    /// What the files there are for, by their extension. None if that doesn't matter.
    folder_is_for: Option<&'static str>,
    /// Where the folders for amps and speakers are. Only a temporary one in tests.
    music: Option<PathBuf>,
    /// Paths with a star.
    favourites: Favourites,
    lists_favourites: bool,
    search: String,
    /// Goes through the folder while there is something to search for.
    hunt: Option<Hunt>,
}

impl Picker {
    #[cfg(test)]
    pub fn starting_in(folder: PathBuf) -> Self {
        Self { music: Some(folder.clone()), folder: Some(folder), ..Self::default() }
    }

    /// Finds the user's folders and favourites.
    pub fn load(&mut self) {
        self.music = files::music_folder();
        self.favourites.load("favourite files");
    }

    /// The user's own folder for such files.
    fn own_folder(&self, slot: &FileSlot) -> Option<PathBuf> {
        let music = self.music.as_ref()?;
        Some(match (slot.id, slot.extension) {
            (LOOP_FILE, _) => music.clone(),
            (_, "nam") => music.join("Amps"),
            _ => music.join("Speakers"),
        })
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn close(&mut self) {
        self.open = None;
    }

    /// Where to look if no file was chosen before.
    pub fn start_in(&mut self, folder: PathBuf) {
        self.folder = Some(folder);
        self.folder_is_for = None;
    }

    /// Starts beside the file chosen before, or else where the last one like it was looked for, or
    /// in the user's folder for them.
    pub fn open(&mut self, slot: Arc<FileSlot>, purpose: String) {
        let path = slot.path();
        let beside = Path::new(&path).parent().filter(|folder| folder.is_dir());
        if let Some(folder) = beside {
            self.folder = Some(folder.to_owned());
        } else if self.folder.is_none()
            || self.folder_is_for.is_some_and(|extension| extension != slot.extension)
        {
            let own = self.own_folder(&slot).filter(|folder| folder.is_dir());
            self.folder = own.or(self.folder.take()).or_else(std::env::home_dir);
        }
        self.folder_is_for = Some(slot.extension);
        self.search.clear();
        self.lists_favourites = false;
        self.open = Some(Open { slot, purpose, entries: Vec::new() });
        self.list();
    }

    /// Reads what is to be shown, which is a folder, the favourites, or the start of a search.
    fn list(&mut self) {
        self.hunt = None;
        if let Some(open) = &mut self.open {
            open.entries = match &self.folder {
                Some(folder) => entries(folder, open.slot.extension),
                None => drives(),
            };
        }
    }

    fn go(&mut self, folder: Option<PathBuf>) {
        self.folder = folder;
        self.search.clear();
        self.lists_favourites = false;
        self.list();
    }

    /// The files with a star that fit, with the folder each is in.
    fn starred(&self, extension: &str) -> Vec<Entry> {
        let paths = self.favourites.names().iter().map(PathBuf::from);
        let fitting = paths
            .filter(|path| path.extension().is_some_and(|x| x.eq_ignore_ascii_case(extension)));
        let entry = |path: PathBuf| {
            let name = path.file_name()?.to_str()?;
            let folder = path.parent().and_then(Path::file_name).map(Path::new);
            let name = named(name, folder);
            Some(Entry { name, path, is_folder: false })
        };
        fitting.filter_map(entry).collect()
    }

    /// Goes on with the search, and says whether it isn't over.
    fn hunt(&mut self, extension: &'static str) -> bool {
        let is_wanted = !self.search.trim().is_empty() && !self.lists_favourites;
        let Some(folder) = self.folder.as_ref().filter(|_| is_wanted) else { return false };
        let hunt = self.hunt.get_or_insert_with(|| Hunt::new(folder, extension));
        hunt.go_on();
        !hunt.is_over()
    }

    pub fn draw(&mut self, ui: &mut Ui, hand: Hand, top_left: Pos2) {
        let Some(slot) = self.open.as_ref().map(|open| open.slot.clone()) else { return };
        let is_hunting = self.hunt(slot.extension);
        if is_hunting {
            ui.request_repaint();
        }
        let chosen = slot.path();
        let status = slot.status();
        if status == Status::Loading {
            ui.request_repaint();
        }
        let area = Rect::from_min_size(top_left, vec2(ROW_WIDTH, PAGE_HEIGHT));
        let place = |left: f32, width: f32| {
            Rect::from_min_size(area.min + vec2(left, 0.0), vec2(width, BAR_HEIGHT))
        };
        let up = ui.put(place(0.0, 60.0), Button::new("Up")).clicked();
        let own_folder = self.own_folder(&slot);
        let home =
            own_folder.is_some() && ui.put(place(70.0, 80.0), Button::new("My files")).clicked();
        let search =
            TextEdit::singleline(&mut self.search).hint_text("Search").align(Align2::LEFT_CENTER);
        ui.put(place(ROW_WIDTH - 420.0, 160.0), search);
        let stars = Button::selectable(self.lists_favourites, "Favourites");
        let stars = ui.put(place(ROW_WIDTH - 250.0, 90.0), stars).clicked();
        // A loop isn't only there because of its file, so it is cleared instead.
        let none = slot.id != LOOP_FILE
            && ui.put(place(ROW_WIDTH - 150.0, 80.0), Button::new("No file")).clicked();
        let done = ui.put(place(ROW_WIDTH - 60.0, 60.0), Button::new("Done")).clicked();
        let Some(open) = &self.open else { return };
        let folder = match &self.folder {
            _ if self.lists_favourites => "your favourites".to_owned(),
            Some(folder) => folder.display().to_string(),
            None => "Drives".to_owned(),
        };
        let title = format!("{} from {folder}", open.purpose);
        text(ui, place(160.0, ROW_WIDTH - 590.0), &title, theme::TEXT);
        let words = self.search.to_lowercase();
        let starred = self.lists_favourites.then(|| self.starred(slot.extension));
        let all = match (&starred, &self.hunt) {
            (Some(starred), _) => starred,
            (None, Some(hunt)) if !words.trim().is_empty() => &hunt.found,
            // In the list of drives, only these.
            _ => &open.entries,
        };
        let shown: Vec<&Entry> = all.iter().filter(|entry| matches(&entry.name, &words)).collect();

        let list = Rect::from_min_max(
            area.min + vec2(0.0, BAR_HEIGHT + GAP),
            area.max - vec2(0.0, LINE_HEIGHT),
        );
        let (mut clicked, mut toggled) = (None, None);
        let salt = (&self.folder, self.lists_favourites, &words);
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let rows = shown.len().div_ceil(COLUMNS);
            let area = ScrollArea::vertical().id_salt(salt).auto_shrink(false);
            area.show_rows(ui, LINE_HEIGHT, rows, |ui, lines| {
                for row in lines {
                    let size = vec2(list.width(), LINE_HEIGHT);
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    let width = rect.width() / COLUMNS as f32;
                    let first = row * COLUMNS;
                    let entries = shown.iter().enumerate().skip(first).take(COLUMNS);
                    for (index, entry) in entries {
                        let left = rect.left() + (index - first) as f32 * width;
                        let size = vec2(width - GAP, LINE_HEIGHT - 2.0);
                        let tile = Rect::from_min_size(pos2(left, rect.top()), size);
                        let (star, name) = tile.split_left_right_at_x(tile.left() + STAR_WIDTH);
                        let tile = if entry.is_folder { tile } else { name };
                        if let Some(path) = entry.path.to_str().filter(|_| !entry.is_folder) {
                            let id = Id::unique(("star of file", index));
                            let response = ui.interact(star, id, Sense::click());
                            let has_star = self.favourites.has(path);
                            let color = match (has_star, response.hovered()) {
                                (true, _) => theme::ACCENT,
                                (false, true) => theme::TEXT,
                                (false, false) => theme::TRACK,
                            };
                            draw_star(ui, star.center(), has_star, color);
                            if response.clicked() {
                                toggled = Some(path.to_owned());
                            }
                        }
                        let response =
                            ui.interact(tile, Id::unique(("file", index)), Sense::click());
                        let selected = entry.path.to_str() == Some(&chosen);
                        line(ui, tile, &entry.name, selected, response.hovered());
                        if response.clicked() {
                            clicked = Some((entry.path.clone(), entry.is_folder));
                        }
                    }
                }
            });
        });

        let footer = Rect::from_min_max(pos2(area.left(), list.bottom()), area.max);
        match &status {
            Status::Failed(error) => {
                text(ui, footer, &format!("{chosen}: {error}"), theme::WARNING);
            }
            _ if is_hunting => {
                text(ui, footer, "Looking through the folders...", theme::TEXT_WEAK);
            }
            _ if shown.is_empty() && self.lists_favourites => {
                let hint = "Nothing here. Click the star before a file to keep it here.";
                text(ui, footer, hint, theme::TEXT_WEAK);
            }
            _ if shown.is_empty() && !words.trim().is_empty() => {
                text(ui, footer, "Nothing in this folder has these words.", theme::TEXT_WEAK);
            }
            _ if self.hunt.as_ref().is_some_and(Hunt::is_cut_short) => {
                let hint = "Too many files to list them all. Open a folder further in.";
                text(ui, footer, hint, theme::TEXT_WEAK);
            }
            _ if shown.is_empty() => {
                let hint = format!("No folders or .{} files here.", slot.extension);
                text(ui, footer, &hint, theme::TEXT_WEAK);
            }
            Status::Empty => text(ui, footer, "Click a file to hear it.", theme::TEXT_WEAK),
            Status::Loading => text(ui, footer, "Loading...", theme::TEXT_WEAK),
            Status::Ready => text(ui, footer, &format!("Playing {chosen}"), theme::TEXT_WEAK),
        }

        if let Some(path) = toggled {
            self.favourites.toggle(&path);
        }
        if stars {
            self.lists_favourites = !self.lists_favourites;
        }
        if self.search.trim().is_empty() {
            self.hunt = None;
        }
        if home {
            // Made on the first click, so that there is a place to put files in.
            let _ = own_folder.as_ref().map(std::fs::create_dir_all);
            self.go(own_folder);
        }
        if up {
            let parent = self.folder.as_deref().and_then(Path::parent).map(Path::to_owned);
            self.go(parent);
        }
        if done {
            self.close();
        }
        match clicked {
            _ if none => slot.choose(""),
            Some((folder, true)) => self.go(Some(folder)),
            Some((file, false)) => slot.choose(file.to_str().unwrap_or_default()),
            None => {}
        }
        if slot.path() != chosen {
            hand.mark_edit();
        }
        hand.params.load_files();
    }
}

/// Folders first. Leaves out what is hidden by its name or can't be saved with a project.
pub fn entries(folder: &Path, extension: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .take(MOST_ENTRIES)
        .filter_map(|entry| {
            let path = entry.path();
            // Goes through links, as opening the file would.
            let is_folder = match entry.file_type().ok()? {
                kind if kind.is_symlink() => path.is_dir(),
                kind => kind.is_dir(),
            };
            let name = entry.file_name().into_string().ok()?;
            let fits = path.extension().is_some_and(|own| own.eq_ignore_ascii_case(extension));
            let shown = !name.starts_with(['.', '$']) && path.to_str()?.lines().count() == 1;
            let name = if is_folder { format!("{name}/") } else { name };
            (shown && (is_folder || fits)).then_some(Entry { name, path, is_folder })
        })
        .collect();
    entries.sort_by_cached_key(|entry| (!entry.is_folder, entry.name.to_lowercase()));
    entries
}

#[cfg(windows)]
fn drives() -> Vec<Entry> {
    // SAFETY: takes nothing and only returns one bit per letter.
    let drives = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
    ('A'..='Z')
        .enumerate()
        .filter(|(index, _)| drives >> index & 1 == 1)
        .map(|(_, letter)| {
            let name = format!("{letter}:\\");
            Entry { path: PathBuf::from(&name), name, is_folder: true }
        })
        .collect()
}

#[cfg(not(windows))]
fn drives() -> Vec<Entry> {
    vec![Entry { name: "/".to_owned(), path: PathBuf::from("/"), is_folder: true }]
}

/// One line that ends in dots where it doesn't fit.
fn text(ui: &Ui, rect: Rect, text: &str, color: egui::Color32) {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), theme::small(), color);
    job.wrap = TextWrapping::truncate_at_width(rect.width());
    let galley = ui.painter().layout_job(job);
    let top = rect.center().y - galley.size().y / 2.0;
    ui.painter().galley(pos2(rect.left(), top), galley, color);
}

/// Shows the file in a slot, or why it can't be used.
pub fn file_button(ui: &Ui, rect: Rect, purpose: &str, slot: &FileSlot, on: bool) -> Response {
    let path = slot.path();
    let response = ui.interact(rect, Id::unique(("file of", purpose)), Sense::click());
    let name = Path::new(&path).file_stem().and_then(|name| name.to_str()).unwrap_or(&path);
    let (label, color) = match slot.status() {
        Status::Empty => (format!("{purpose}: no file"), theme::dim_unless(on, theme::TEXT_WEAK)),
        Status::Loading => (format!("{purpose}: loading"), theme::TEXT_WEAK),
        Status::Ready => (format!("{purpose}: {name}"), theme::dim_unless(on, theme::ACCENT)),
        // First, since the name may not fit.
        Status::Failed(error) => (format!("{error}: {name}"), theme::WARNING),
    };
    if slot.status() == Status::Loading {
        ui.request_repaint();
    }
    let color = if response.hovered() { theme::TEXT } else { color };
    ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, color), StrokeKind::Inside);
    text(ui, rect.shrink2(vec2(6.0, 0.0)), &label, color);
    response
}
