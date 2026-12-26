//! The page that records a phrase and shows it as tab.

use std::path::PathBuf;
use std::sync::Arc;

use egui::{Align2, DragValue, FontId, Id, Popup, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use super::controls::{Kind, Notes, menu_entry, text_button};
use super::tab_sheet::TabSheet;
use super::theme;
use crate::files;
use crate::library;
use crate::takes::jam::Meter;
use crate::takes::phrase::Phrase;
use crate::takes::tabber::{Stage, TabControl};

const SLOWEST: f32 = 40.0;
const FASTEST: f32 = 240.0;
/// Parts of the neck, by the fret to play around. `Make Tab.lua` has the same.
const NECK: [(&str, Option<i32>); 5] = [
    ("Automatic", None),
    ("Low, around fret 2", Some(2)),
    ("Around fret 5", Some(5)),
    ("Around fret 8", Some(8)),
    ("Around fret 12", Some(12)),
];

#[derive(Default)]
pub struct TabPage {
    pub is_open: bool,
    /// What the count-in goes by if it isn't the project's tempo.
    tempo: Option<f32>,
    /// Where the tab on the page was written to, so that it is written once only.
    written: Option<(Arc<Phrase>, usize, PathBuf)>,
    pub sheet: TabSheet,
    /// A click has asked for a new recording, which would drop corrections nobody saved.
    drops_corrections: bool,
    trouble: String,
    folder: Option<PathBuf>,
    /// Whether the part of the neck is kept for the next window.
    remembers: bool,
}

fn file() -> Option<PathBuf> {
    Some(library::default_folder()?.with_file_name("neck"))
}

/// What the page can't do itself.
pub enum Wish {
    Tuning(usize),
}

impl TabPage {
    pub fn load(&mut self, control: &TabControl) {
        let saved = file().and_then(|file| std::fs::read_to_string(file).ok());
        let saved = saved.and_then(|fret| fret.trim().parse().ok());
        if NECK.iter().any(|(_, near)| near.is_some() && *near == saved) {
            control.play_near(saved);
        }
        self.remembers = true;
        self.folder = files::music_folder().map(|folder| folder.join("Tabs"));
        self.sheet.folder = files::music_folder().map(|folder| folder.join("Test Clips"));
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui,
        notes: &Notes,
        control: &Arc<super::Meters>,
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
        let response = text_button(ui, at(24.0, 130.0), Id::unique("tab tuning"), tuning_name);
        let hint = "Which strings the tab is for. The tuner goes by the same. Also changes a tab that is there.";
        notes.point(&response, Kind::Button, "Tuning", hint);
        Popup::menu(&response).show(|ui| {
            for (index, (name, _)) in super::tuner::tunings().enumerate() {
                if menu_entry(ui, name) {
                    wish = Some(Wish::Tuning(index));
                }
            }
        });

        caption(162.0, "2  Where on the neck");
        let phrase = control.phrase().filter(|_| !is_busy);
        let near = phrase.map_or_else(|| control.near(), |phrase| phrase.near);
        let name = NECK.iter().find(|(_, fret)| *fret == near).map_or(NECK[0].0, |(name, _)| name);
        let response = text_button(ui, at(162.0, 134.0), Id::unique("tab neck"), name);
        let hint = "Where your hand should stay. Automatic goes by where such notes are usually played. Also changes a tab that is there, with the strings you chose in it.";
        notes.point(&response, Kind::Button, "Where on the neck", hint);
        Popup::menu(&response).show(|ui| {
            for (name, near) in NECK {
                if menu_entry(ui, name) {
                    control.play_near(near);
                    if !is_busy {
                        self.sheet.move_to(control, near, strings);
                    }
                    self.remember(near);
                }
            }
        });

        caption(304.0, "3  Tempo");
        let project = control.project_tempo().unwrap_or(120.0).clamp(SLOWEST, FASTEST);
        let mut tempo = self.tempo.unwrap_or(project).round();
        let value = DragValue::new(&mut tempo)
            .range(SLOWEST..=FASTEST)
            .speed(0.5)
            .max_decimals(0)
            .suffix(" BPM");
        let response = ui.add_enabled_ui(!is_busy, |ui| ui.put(at(304.0, 84.0), value)).inner;
        let hint = "How fast it counts in. Drag it, or click it to type. While your DAW plays, its song leads instead.";
        notes.point(&response, Kind::Button, "Tempo", hint);
        if response.changed() {
            self.tempo = Some(tempo);
        }
        if self.tempo.is_some_and(|own| (own - project).abs() > 0.5) {
            let place = at(394.0, 84.0);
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

        caption(492.0, "4  Play");
        let place = at(492.0, 180.0);
        let has_tab = control.phrase().is_some();
        let is_saved = |phrase: &Arc<Phrase>| {
            self.written.as_ref().is_some_and(|(written, ..)| Arc::ptr_eq(written, phrase))
        };
        let is_corrected =
            self.sheet.is_corrected() && control.phrase().is_some_and(|phrase| !is_saved(&phrase));
        self.drops_corrections &= is_corrected && stage == Stage::Idle;
        let (name, color) = match stage {
            Stage::Idle if self.drops_corrections => ("Drop your corrections?", theme::WARNING),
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
                Stage::Idle if is_corrected && !self.drops_corrections => {
                    self.drops_corrections = true;
                }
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
            caption(686.0, "5  Take it along");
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
                match self.write(phrase, tuning_index, strings) {
                    Ok(path) if open.clicked() => files::open_tab(&path),
                    Ok(path) => files::reveal(&path),
                    Err(why) => self.trouble = why,
                }
            }
            caption(980.0, "6  Keep it");
            let kept = self.sheet.kept().cloned();
            let name = if kept.is_some() { "Show test clips" } else { "Keep as test clip" };
            let keep = text_button(ui, at(980.0, 116.0), Id::unique("tab keep"), name);
            let hint =
                "Keeps the recording and its corrected tab, to test how well notes are found.";
            notes.point(&keep, Kind::Button, "Keep as test clip", hint);
            if keep.clicked() {
                match kept {
                    Some(path) => files::reveal(&path),
                    None => self.sheet.offer_clips(),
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
                self.sheet.draw(ui, notes, control, phrase, tuning, below);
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

    /// Without a place to keep it the page still works, so errors don't matter.
    fn remember(&self, near: Option<i32>) {
        if let Some(file) = file().filter(|_| self.remembers) {
            let _ = file.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(file, near.unwrap_or(0).to_string());
        }
    }

    fn write(
        &mut self,
        phrase: &Arc<Phrase>,
        tuning: usize,
        strings: &[i32],
    ) -> Result<PathBuf, String> {
        if let Some((written, its_tuning, path)) = &self.written
            && Arc::ptr_eq(written, phrase)
            && *its_tuning == tuning
            && path.is_file()
        {
            return Ok(path.clone());
        }
        let folder = self.folder.as_deref().ok_or("There is no folder for music")?;
        let xml = phrase.music_xml(strings);
        let path = files::save_new(folder, "Tab", "musicxml", xml.as_bytes())
            .map_err(|error| format!("Can't save in {}: {error}", folder.display()))?;
        self.written = Some((phrase.clone(), tuning, path.clone()));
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

/// The button at the top that opens the page.
pub fn draw_button(ui: &Ui, rect: Rect, is_open: bool) -> egui::Response {
    let response = ui.interact(rect, egui::Id::unique("tab page"), Sense::click());
    let edge = if is_open { theme::ACCENT } else { theme::TRACK };
    ui.painter().rect_stroke(rect, 5.0, Stroke::new(1.0, edge), StrokeKind::Inside);
    let text = if is_open || response.hovered() { theme::TEXT } else { theme::TEXT_WEAK };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Tab", theme::value(), text);
    response
}
