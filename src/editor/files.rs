//! Choosing a file for an effect.
//!
//! The list is drawn in the window itself. A system dialog would need a thread of its own to keep
//! the host's window alive, and that thread could outlast the plugin while the dialog is open.
//! Here the list also stays open, so files can be tried one after the other while playing.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::text::{LayoutJob, TextWrapping};
use egui::{
    Button, Id, Pos2, Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
    pos2, vec2,
};

use super::browser::line;
use super::controls::Hand;
use super::{GAP, PAGE_HEIGHT, ROW_WIDTH, theme};
use crate::files::{FileSlot, Status};
use crate::params::LOOP_FILE;

const BAR_HEIGHT: f32 = 26.0;
const LINE_HEIGHT: f32 = 22.0;
const COLUMNS: usize = 3;
/// More would only make the window slow.
const MOST_ENTRIES: usize = 5_000;

struct Entry {
    name: String,
    path: PathBuf,
    is_folder: bool,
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
}

impl Picker {
    #[cfg(test)]
    pub fn starting_in(folder: PathBuf) -> Self {
        Self { open: None, folder: Some(folder) }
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
    }

    /// Starts beside the file chosen before, or else where the last one was looked for.
    pub fn open(&mut self, slot: Arc<FileSlot>, purpose: String) {
        let path = slot.path();
        let beside = Path::new(&path).parent().filter(|folder| folder.is_dir());
        if let Some(folder) = beside {
            self.folder = Some(folder.to_owned());
        } else if self.folder.is_none() {
            self.folder = std::env::home_dir();
        }
        self.open = Some(Open { slot, purpose, entries: Vec::new() });
        self.list();
    }

    fn list(&mut self) {
        if let Some(open) = &mut self.open {
            open.entries = match &self.folder {
                Some(folder) => entries(folder, open.slot.extension),
                None => drives(),
            };
        }
    }

    fn go(&mut self, folder: Option<PathBuf>) {
        self.folder = folder;
        self.list();
    }

    pub fn draw(&mut self, ui: &mut Ui, hand: Hand, top_left: Pos2) {
        let Some(open) = &self.open else { return };
        let slot = open.slot.clone();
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
        // A loop isn't only there because of its file, so it is cleared instead.
        let none = slot.id != LOOP_FILE
            && ui.put(place(ROW_WIDTH - 150.0, 80.0), Button::new("No file")).clicked();
        let done = ui.put(place(ROW_WIDTH - 60.0, 60.0), Button::new("Done")).clicked();
        let folder = match &self.folder {
            Some(folder) => folder.display().to_string(),
            None => "Drives".to_owned(),
        };
        let title = format!("{} from {folder}", open.purpose);
        text(ui, place(70.0, ROW_WIDTH - 230.0), &title, theme::TEXT);

        let list = Rect::from_min_max(
            area.min + vec2(0.0, BAR_HEIGHT + GAP),
            area.max - vec2(0.0, LINE_HEIGHT),
        );
        let mut clicked = None;
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let rows = open.entries.len().div_ceil(COLUMNS);
            let area = ScrollArea::vertical().id_salt(&self.folder).auto_shrink(false);
            area.show_rows(ui, LINE_HEIGHT, rows, |ui, shown| {
                for row in shown {
                    let size = vec2(list.width(), LINE_HEIGHT);
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    let width = rect.width() / COLUMNS as f32;
                    let first = row * COLUMNS;
                    let entries = open.entries.iter().enumerate().skip(first).take(COLUMNS);
                    for (index, entry) in entries {
                        let left = rect.left() + (index - first) as f32 * width;
                        let size = vec2(width - GAP, LINE_HEIGHT - 2.0);
                        let tile = Rect::from_min_size(pos2(left, rect.top()), size);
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
            _ if open.entries.is_empty() => {
                let hint = format!("No folders or .{} files here.", slot.extension);
                text(ui, footer, &hint, theme::TEXT_WEAK);
            }
            Status::Empty => text(ui, footer, "Click a file to hear it.", theme::TEXT_WEAK),
            Status::Loading => text(ui, footer, "Loading...", theme::TEXT_WEAK),
            Status::Ready => text(ui, footer, &format!("Playing {chosen}"), theme::TEXT_WEAK),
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
fn entries(folder: &Path, extension: &str) -> Vec<Entry> {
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
