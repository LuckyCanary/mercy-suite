//! The page that records a phrase and shows it as tab.

use std::path::PathBuf;

use egui::{
    Align2, DragValue, FontId, Id, Popup, Pos2, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, pos2, vec2,
};

use super::controls::{Kind, Notes, cut_text, menu_entry, text_button};
use super::theme;
use crate::files;
use crate::takes::jam::Meter;
use crate::takes::tab::Sheet;
use crate::takes::tabber::{Stage, TabControl};

const SLOWEST: f32 = 40.0;
const FASTEST: f32 = 240.0;
const BARS_ACROSS: i32 = 4;
/// Between two strings, and between two lines of bars.
const STRING_SPACE: f32 = 13.0;
const LINE_SPACE: f32 = 34.0;

#[derive(Default)]
pub struct TabPage {
    pub is_open: bool,
    /// What the count-in goes by if it isn't the project's tempo.
    tempo: Option<f32>,
    /// Where the tab on the page was written to, so that it is written once only.
    written: Option<(usize, usize, PathBuf)>,
    trouble: String,
    folder: Option<PathBuf>,
}

/// What the page can't do itself.
pub enum Wish {
    Tuning(usize),
}

impl TabPage {
    pub fn load(&mut self) {
        self.folder = files::music_folder().map(|folder| folder.join("Tabs"));
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui,
        notes: &Notes,
        control: &std::sync::Arc<super::Meters>,
        tuning: (usize, &'static str, &'static [i32]),
        page: Rect,
    ) -> Option<Wish> {
        let meters = control;
        let control = &meters.tab;
        let (tuning_index, tuning_name, strings) = tuning;
        let painter = ui.painter().clone();
        painter.rect_filled(page, theme::CORNER, theme::CARD);
        let stage = control.stage();
        let is_busy = stage != Stage::Idle;
        let top = page.top() + 18.0;
        let at = |left: f32, width: f32| {
            Rect::from_min_size(pos2(page.left() + left, top + 16.0), vec2(width, 34.0))
        };
        let caption = |left: f32, text: &str| {
            let place = pos2(page.left() + left, top + 4.0);
            painter.text(place, Align2::LEFT_CENTER, text, theme::small(), theme::TEXT_WEAK);
        };

        caption(24.0, "1  Your tuning");
        let mut wish = None;
        let response = text_button(ui, at(24.0, 170.0), Id::unique("tab tuning"), tuning_name);
        let hint = "Which strings the tab is for. The tuner goes by the same. Also changes a tab that is there.";
        notes.point(&response, Kind::Button, "Tuning", hint);
        Popup::menu(&response).show(|ui| {
            for (index, (name, _)) in super::tuner::tunings().enumerate() {
                if menu_entry(ui, name) {
                    wish = Some(Wish::Tuning(index));
                }
            }
        });

        caption(218.0, "2  Tempo");
        let project = control.project_tempo().unwrap_or(120.0).clamp(SLOWEST, FASTEST);
        let mut tempo = self.tempo.unwrap_or(project).round();
        let value = DragValue::new(&mut tempo)
            .range(SLOWEST..=FASTEST)
            .speed(0.5)
            .max_decimals(0)
            .suffix(" BPM");
        let response = ui.add_enabled_ui(!is_busy, |ui| ui.put(at(218.0, 100.0), value)).inner;
        let hint = "How fast it counts in. Drag it, or click it to type. While your DAW plays, its song leads instead.";
        notes.point(&response, Kind::Button, "Tempo", hint);
        if response.changed() {
            self.tempo = Some(tempo);
        }
        if self.tempo.is_some_and(|own| (own - project).abs() > 0.5) {
            let place = at(326.0, 92.0);
            let response = text_button(ui, place, Id::unique("tab project tempo"), "As project");
            notes.point(
                &response,
                Kind::Button,
                "As project",
                "Goes by the project's tempo again.",
            );
            if response.clicked() {
                self.tempo = None;
            }
        }

        caption(442.0, "3  Play");
        let place = at(442.0, 220.0);
        let has_tab = control.phrase().is_some();
        let (name, color) = match stage {
            Stage::Playing => ("Stop", theme::WARNING),
            Stage::Finding => ("Finding the notes...", theme::TEXT_WEAK),
            Stage::Idle if has_tab => ("Record again", theme::ACCENT),
            Stage::Idle => ("Record", theme::ACCENT),
        };
        let response = ui.interact(place, Id::unique("tab record"), Sense::click());
        let glow = if response.hovered() { 0.45 } else { 0.3 };
        painter.rect_filled(place, 6.0, color.gamma_multiply(glow));
        painter.rect_stroke(place, 6.0, Stroke::new(1.0, color), egui::StrokeKind::Inside);
        painter.text(place.center(), Align2::CENTER_CENTER, name, theme::heading(), theme::TEXT);
        let hint = "Counts one bar, then records your guitar until you click Stop. Single notes come out best, chords work too.";
        notes.point(&response, Kind::Button, "Record", hint);
        if response.clicked() {
            self.trouble.clear();
            match stage {
                Stage::Playing => control.stop(),
                Stage::Finding => {}
                Stage::Idle => {
                    let meters = meters.clone();
                    let meter = Meter { tempo: f64::from(tempo), count: 4, unit: 4 };
                    // It sets memory aside, which would hold up the window for a moment.
                    std::thread::spawn(move || meters.tab.start(meter));
                }
            }
        }

        let phrase = control.phrase().filter(|_| stage == Stage::Idle);
        if let Some(phrase) = &phrase {
            caption(686.0, "4  Take it along");
            let open =
                text_button(ui, at(686.0, 170.0), Id::unique("tab open"), "Open in Guitar Pro");
            let hint = "Writes the tab as a file and opens it there.";
            notes.point(&open, Kind::Button, "Open in Guitar Pro", hint);
            let show = text_button(ui, at(864.0, 100.0), Id::unique("tab show"), "Show file");
            notes.point(
                &show,
                Kind::Button,
                "Show file",
                "Writes the tab as a file and shows it in its folder.",
            );
            if open.clicked() || show.clicked() {
                let key = (std::sync::Arc::as_ptr(phrase).addr(), tuning_index);
                match self.write(key, || phrase.music_xml(strings)) {
                    Ok(path) if open.clicked() => files::open_tab(&path),
                    Ok(path) => files::reveal(&path),
                    Err(why) => self.trouble = why,
                }
            }
        }

        let below =
            Rect::from_min_max(pos2(page.left() + 24.0, top + 66.0), page.max - vec2(24.0, 14.0));
        let message =
            if self.trouble.is_empty() { control.message() } else { self.trouble.clone() };
        match (stage, &phrase) {
            (Stage::Playing, _) => {
                draw_count(ui, below, control);
                ui.request_repaint();
            }
            (Stage::Finding, _) => ui.request_repaint(),
            (Stage::Idle, _) if !message.is_empty() => {
                painter.text(
                    below.center(),
                    Align2::CENTER_CENTER,
                    message,
                    theme::heading(),
                    theme::WARNING,
                );
            }
            (Stage::Idle, Some(phrase)) => {
                let sheet = phrase.sheet(strings);
                let missing = sheet.notes.iter().filter(|note| note.place.is_none()).count();
                let text = match missing {
                    0 => format!("{} notes, {} bars", sheet.notes.len(), sheet.bars),
                    _ => format!(
                        "{missing} of {} notes don't fit {tuning_name}. Choose another tuning.",
                        sheet.notes.len()
                    ),
                };
                let color = if missing == 0 { theme::TEXT_WEAK } else { theme::WARNING };
                cut_text(ui, below.min, below.width(), &text, color);
                draw_sheet(ui, below.with_min_y(below.top() + 24.0), &sheet, strings);
            }
            (Stage::Idle, None) => {
                let lines = [
                    "Click Record. You hear four clicks, then play your riff to them.",
                    "Click Stop, and the tab shows up here.",
                ];
                for (index, line) in lines.into_iter().enumerate() {
                    let place = below.center() + vec2(0.0, 26.0 * index as f32 - 13.0);
                    painter.text(
                        place,
                        Align2::CENTER_CENTER,
                        line,
                        theme::heading(),
                        theme::TEXT_WEAK,
                    );
                }
            }
        }
        wish
    }

    fn write(
        &mut self,
        key: (usize, usize),
        xml: impl FnOnce() -> String,
    ) -> Result<PathBuf, String> {
        if let Some((phrase, tuning, path)) = &self.written
            && (*phrase, *tuning) == key
            && path.is_file()
        {
            return Ok(path.clone());
        }
        let folder = self.folder.as_deref().ok_or("There is no folder for music")?;
        let path = files::save_new(folder, "Tab", "musicxml", xml().as_bytes())
            .map_err(|error| format!("Can't save in {}: {error}", folder.display()))?;
        self.written = Some((key.0, key.1, path.clone()));
        Ok(path)
    }
}

/// The count, large, and then the bar.
fn draw_count(ui: &Ui, rect: Rect, control: &TabControl) {
    let beat = control.beat();
    let place = (beat + 1e-3).floor() as i32;
    let (text, about, color) = if place < 0 {
        ((place + 5).to_string(), "Get ready...".to_owned(), theme::TEXT_WEAK)
    } else {
        let about = format!("Playing, bar {}. Click Stop when you are done.", place / 4 + 1);
        ((place % 4 + 1).to_string(), about, theme::ACCENT)
    };
    let painter = ui.painter();
    let large = FontId::proportional(110.0);
    painter.text(rect.center() - vec2(0.0, 30.0), Align2::CENTER_CENTER, text, large, color);
    let place = rect.center() + vec2(0.0, 60.0);
    painter.text(place, Align2::CENTER_CENTER, about, theme::heading(), theme::TEXT);
}

fn draw_sheet(ui: &mut Ui, rect: Rect, sheet: &Sheet, strings: &[i32]) {
    let line = STRING_SPACE * (strings.len() - 1) as f32 + LINE_SPACE;
    let rows = (sheet.bars + BARS_ACROSS - 1) / BARS_ACROSS;
    let builder = UiBuilder::new().max_rect(rect);
    ui.scope_builder(builder, |ui| {
        ScrollArea::vertical().id_salt("tab sheet").auto_shrink(false).show(ui, |ui| {
            let size = vec2(rect.width() - 14.0, rows as f32 * line);
            let area = ui.allocate_exact_size(size, Sense::hover()).0;
            for row in 0..rows {
                let corner = area.min + vec2(24.0, row as f32 * line + 14.0);
                draw_row(ui, corner, area.width() - 24.0, sheet, strings, row);
            }
        });
    });
}

fn draw_row(ui: &Ui, corner: Pos2, width: f32, sheet: &Sheet, strings: &[i32], row: i32) {
    let painter = ui.painter();
    let first = row * BARS_ACROSS;
    let bars = BARS_ACROSS.min(sheet.bars - first);
    let bar_width = width / BARS_ACROSS as f32;
    let count = strings.len();
    // The highest string is at the top.
    let y = |string: usize| corner.y + STRING_SPACE * (count - 1 - string) as f32;
    let right = corner.x + bars as f32 * bar_width;
    let thin = Stroke::new(1.0, theme::TRACK);
    for (string, open) in strings.iter().enumerate() {
        painter.hline(corner.x..=right, y(string), thin);
        let name = super::tuner::note(*open as f32).0;
        let place = pos2(corner.x - 12.0, y(string));
        painter.text(place, Align2::CENTER_CENTER, name, theme::small(), theme::TEXT_WEAK);
    }
    // Notes keep off the lines of the bars, as they do in print.
    let x_of = |tick: i32| {
        let (bar, within) = (tick.div_euclid(sheet.bar), tick.rem_euclid(sheet.bar));
        let share = within as f32 / sheet.bar as f32;
        corner.x + bar as f32 * bar_width + 14.0 + share * (bar_width - 14.0)
    };
    for beat in 0..bars * sheet.bar / sheet.beat {
        let x = x_of(beat * sheet.beat);
        painter.vline(x, y(0) + 5.0..=y(0) + 9.0, thin);
    }
    for bar in 0..=bars {
        let x = corner.x + bar as f32 * bar_width;
        painter.vline(x, y(count - 1)..=y(0), Stroke::new(1.0, theme::TEXT_WEAK));
        if bar < bars {
            let number = (first + bar + 1).to_string();
            let place = pos2(x + 3.0, corner.y - 4.0);
            painter.text(place, Align2::LEFT_BOTTOM, number, theme::small(), theme::TEXT_WEAK);
        }
    }
    let range = first * sheet.bar..(first + bars) * sheet.bar;
    for note in sheet.notes.iter().filter(|note| range.contains(&note.from)) {
        let x = x_of(note.from - range.start);
        let (string, text, color) = match note.place {
            Some((string, fret)) => (string, fret.to_string(), theme::TEXT),
            None => (count - 1, "?".to_owned(), theme::WARNING),
        };
        let place = pos2(x, y(string));
        let galley = painter.layout_no_wrap(text, theme::value(), color);
        let behind = Rect::from_center_size(place, galley.size() + vec2(2.0, -2.0));
        painter.rect_filled(behind, 0.0, theme::CARD);
        painter.galley(place - 0.5 * galley.size(), galley, color);
    }
}

/// The button at the top that opens the page.
pub fn draw_button(ui: &Ui, rect: Rect, is_open: bool) -> egui::Response {
    let response = ui.interact(rect, egui::Id::unique("tab page"), Sense::click());
    let edge = if is_open { theme::ACCENT } else { theme::TRACK };
    ui.painter().rect_stroke(rect, 5.0, Stroke::new(1.0, edge), StrokeKind::Inside);
    let text = if is_open || response.hovered() { theme::TEXT } else { theme::TEXT_WEAK };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Tab", theme::value(), text);
    response
}
