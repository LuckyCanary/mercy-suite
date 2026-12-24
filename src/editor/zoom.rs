//! How large the window is, remembered for the next one on this computer.

use std::path::PathBuf;

use egui::{Align2, Id, Popup, Rect, Sense, Ui};

use super::controls::{Kind, Notes, menu_entry};
use super::theme;
use crate::library;

const SIZES: [f32; 7] = [0.75, 0.9, 1.0, 1.15, 1.3, 1.5, 2.0];

fn file() -> Option<PathBuf> {
    Some(library::default_folder()?.with_file_name("zoom"))
}

/// The size chosen last, or as designed.
pub fn read() -> f32 {
    let saved = file().and_then(|file| std::fs::read_to_string(file).ok());
    let zoom = saved.and_then(|text| text.trim().parse().ok());
    zoom.filter(|zoom| SIZES.contains(zoom)).unwrap_or(1.0)
}

/// A window that can't remember its size still works, so errors don't matter.
fn write(zoom: f32) {
    if let Some(file) = file() {
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(file, zoom.to_string());
    }
}

/// The current size, and the menu to choose another. The framework resizes the window to match.
pub fn draw(ui: &Ui, notes: &Notes, rect: Rect) {
    let response = ui.interact(rect, Id::unique("zoom"), Sense::click());
    let percent = |zoom: f32| format!("{:.0}%", 100.0 * zoom);
    let now = ui.ctx().zoom_factor();
    let color = if response.hovered() { theme::TEXT } else { theme::TEXT_WEAK };
    let text = format!("Size {}", percent(now));
    ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, text, theme::small(), color);
    Popup::menu(&response).show(|ui| {
        for zoom in SIZES {
            if menu_entry(ui, &percent(zoom)) {
                ui.ctx().set_zoom_factor(zoom);
                write(zoom);
            }
        }
    });
    notes.point(&response, Kind::Button, "Size", "How large the window is.");
}
