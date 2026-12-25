//! Help over the rest of the window: tooltips, explaining what is clicked, and the tutorials. It
//! only reads what the controls say about themselves, and never touches the sound.

use std::path::PathBuf;

use egui::{
    Align2, Area, Color32, Frame, Id, LayerId, Order, Popup, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2, pos2, vec2,
};

use super::controls::{Kind, Target};
use super::lessons::{LESSONS, Step};
use super::manual::{self, Topic, paragraph};
use super::{EightfoldEditor, help, theme};
use crate::library;

/// How long the pointer has to rest before a tooltip shows.
const REST_SECONDS: f64 = 0.8;
const CARD_WIDTH: f32 = 300.0;
const TIP_WIDTH: f32 = 260.0;
const SPACE: f32 = 12.0;

/// What the manual's page asks for.
#[derive(Clone, Copy)]
pub enum Wish {
    Lesson(usize),
    Explain,
}

/// Kept for all projects on this computer.
pub struct Settings {
    /// Whether the tour was offered before.
    seen: bool,
    pub tooltips: bool,
    pub highlights: bool,
    /// The tutorials gone through, by name.
    pub done: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { seen: false, tooltips: true, highlights: true, done: Vec::new() }
    }
}

impl Settings {
    fn read(text: &str) -> Self {
        let has = |line: &str| text.lines().any(|found| found == line);
        let done = text.lines().filter_map(|line| line.strip_prefix("done "));
        Self {
            seen: has("seen"),
            tooltips: !has("no tooltips"),
            highlights: !has("no highlights"),
            done: done.map(str::to_owned).collect(),
        }
    }

    fn write(&self) -> String {
        let switches = [
            (self.seen, "seen"),
            (!self.tooltips, "no tooltips"),
            (!self.highlights, "no highlights"),
        ];
        let switches = switches.iter().filter(|(on, _)| *on).map(|(_, line)| (*line).to_owned());
        let done = self.done.iter().map(|name| format!("done {name}"));
        switches.chain(done).map(|line| line + "\n").collect()
    }
}

/// Where a tutorial is.
#[derive(Clone, Copy)]
struct Progress {
    lesson: usize,
    step: usize,
    /// Whether what the step waits for was already so when last looked, or None before that.
    was_done: Option<bool>,
}

#[derive(Default)]
pub struct Guide {
    /// Whether the manual is shown in place of the page.
    pub is_open: bool,
    pub search: String,
    pub topic: Topic,
    /// The article to unfold.
    pub article: Option<String>,
    pub settings: Settings,
    file: Option<PathBuf>,
    /// Whether to offer the tour.
    offers: bool,
    /// Whether clicks explain instead of doing something.
    pub explains: bool,
    pinned: Option<Target>,
    lesson: Option<Progress>,
    /// What the pointer rests on, and since when.
    rests: Option<(Rect, f64)>,
    /// How large the card was drawn last.
    card: Vec2,
}

impl Guide {
    /// Reads the settings, and offers the tour if nobody has seen it.
    pub fn load(&mut self) {
        self.file = library::default_folder().map(|folder| folder.with_file_name("help"));
        let text = self.file.as_ref().and_then(|file| std::fs::read_to_string(file).ok());
        self.settings = Settings::read(&text.unwrap_or_default());
        self.offers = !self.settings.seen;
    }

    /// Help that can't remember its settings still helps, so errors don't matter.
    pub fn save(&self) {
        if let Some(file) = &self.file {
            let _ = file.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(file, self.settings.write());
        }
    }

    pub fn grant(&mut self, wish: Wish) {
        self.is_open = false;
        self.pinned = None;
        match wish {
            Wish::Lesson(lesson) => {
                self.explains = false;
                self.start(lesson);
            }
            Wish::Explain => {
                self.lesson = None;
                self.explains = true;
            }
        }
    }

    fn start(&mut self, lesson: usize) {
        self.lesson = Some(Progress { lesson, step: 0, was_done: None });
        self.offers = false;
        self.settings.seen = true;
        self.save();
    }

    /// What the footer says while clicks explain.
    pub fn hint(&self) -> Option<&'static str> {
        self.explains.then_some(
            "Click anything to learn what it does. Nothing changes until you click Done.",
        )
    }

    /// Draws everything that lies over the window.
    pub fn draw(&mut self, editor: &mut EightfoldEditor, ui: &Ui) {
        let window = ui.max_rect();
        let targets = editor.notes.targets.take();
        if self.explains {
            self.explain(ui, window, &targets);
        } else if self.lesson.is_some() {
            self.teach(editor, ui, window, &targets);
        } else if self.offers {
            self.offer(ui, window);
        }
        let hovered = editor.notes.hovered.take();
        self.show_tip(ui, window, hovered, &targets);
        editor.notes.targets.replace(targets);
    }

    fn offer(&mut self, ui: &Ui, window: Rect) {
        let mut answer = None;
        self.show_card(ui, window, None, |ui| {
            heading(ui, "New here?");
            paragraph(ui, "Take a two-minute tour of the window. You find it later under Help.");
            ui.horizontal(|ui| {
                if ui.button("Take the tour").clicked() {
                    answer = Some(true);
                }
                if ui.button("No thanks").clicked() {
                    answer = Some(false);
                }
            });
        });
        match answer {
            Some(true) => self.start(0),
            Some(false) => {
                self.offers = false;
                self.settings.seen = true;
                self.save();
            }
            None => {}
        }
    }

    /// Catches all clicks, so that nothing below them reacts.
    fn explain(&mut self, ui: &Ui, window: Rect, targets: &[Target]) {
        let layer = Area::new(Id::unique("explain")).order(Order::Middle).fixed_pos(window.min);
        let over = layer.show(ui.ctx(), |ui| {
            let (_, response) = ui.allocate_exact_size(window.size(), Sense::click());
            response
        });
        let over = over.inner;
        // The smallest there, as cards lie on pages and knobs on cards.
        let at = |pointer: Pos2| {
            let there = targets
                .iter()
                .filter(|target| target.rect.contains(pointer) && !target.hint.is_empty());
            there.min_by(|a, b| a.rect.area().total_cmp(&b.rect.area()))
        };
        if let Some(target) = over.hover_pos().and_then(at) {
            outline(ui, target.rect, theme::ACCENT, 1.5);
            if over.clicked() {
                self.pinned = Some(target.clone());
            }
        }

        let pinned = self.pinned.clone();
        if let Some(target) = &pinned {
            outline(ui, target.rect, theme::MOTION, 2.0);
        }
        let mut is_over = false;
        let mut article = None;
        self.show_card(ui, window, pinned.as_ref().map(|target| target.rect), |ui| {
            let Some(target) = &pinned else {
                heading(ui, "Explain a control");
                paragraph(ui, "Click anything in the window to learn what it does.");
                is_over = ui.button("Done").clicked();
                return;
            };
            heading(ui, if target.name.is_empty() { "This control" } else { target.name });
            paragraph(ui, target.hint);
            let title = target.help.and_then(manual::title_of);
            if let Some(title) = title {
                let more = help::more(title, target.name);
                if !more.is_empty() {
                    paragraph(ui, more);
                }
            }
            if let Some(value) = &target.value {
                ui.label(RichText::new(value).font(theme::small()).color(theme::ACCENT));
            }
            ui.horizontal(|ui| {
                is_over = ui.button("Done").clicked();
                if let Some(title) = title
                    && ui.button(format!("All about {title}")).clicked()
                {
                    article = Some(title.to_owned());
                }
            });
        });
        if is_over || article.is_some() {
            self.explains = false;
            self.pinned = None;
        }
        if let Some(title) = article {
            self.open_article(title);
        }
    }

    fn open_article(&mut self, title: String) {
        let found = manual::articles().iter().find(|article| article.title == title);
        self.topic = found.map_or(Topic::Start, |article| article.topic);
        self.search.clear();
        self.article = Some(title);
        self.is_open = true;
    }

    fn teach(&mut self, editor: &mut EightfoldEditor, ui: &Ui, window: Rect, targets: &[Target]) {
        let Some(progress) = self.lesson else { return };
        let lesson = &LESSONS[progress.lesson];
        let step: &Step = &lesson.steps[progress.step];
        let is_done = step.done.is_some_and(|done| done(editor));
        if progress.was_done.is_none()
            && let Some(page) = step.page
        {
            self.is_open = false;
            editor.go_to(page);
        }
        let (mut back, mut next, mut end) = (false, false, false);
        // Goes on by itself only for what happens now, not for what was there before.
        next |= is_done && progress.was_done == Some(false);

        let spot = step.spot.and_then(|(kind, name)| {
            targets.iter().find(|target| target.kind == kind && target.name == name)
        });
        if let Some(spot) = spot {
            self.point_out(ui, spot.rect);
        }
        let is_last = progress.step + 1 == lesson.steps.len();
        self.show_card(ui, window, spot.map(|spot| spot.rect), |ui| {
            let place = format!("{}: {} of {}", lesson.name, progress.step + 1, lesson.steps.len());
            ui.label(RichText::new(place).font(theme::small()).color(theme::MOTION));
            heading(ui, step.title);
            paragraph(ui, step.text);
            ui.horizontal(|ui| {
                if progress.step > 0 {
                    back = ui.button("Back").clicked();
                }
                next |= ui.button(if is_last { "Finish" } else { "Next" }).clicked();
                if !is_last {
                    end = ui.button("End").clicked();
                }
            });
        });
        let at = |step: usize| Some(Progress { step, was_done: None, ..progress });
        self.lesson = if end || next && is_last {
            if !end && !self.settings.done.iter().any(|name| name == lesson.name) {
                self.settings.done.push(lesson.name.to_owned());
                self.save();
            }
            None
        } else if next {
            at(progress.step + 1)
        } else if back {
            at(progress.step - 1)
        } else {
            Some(Progress { was_done: Some(is_done), ..progress })
        };
    }

    /// Draws the eye to a place, moving if that is wanted.
    fn point_out(&self, ui: &Ui, rect: Rect) {
        let wave = if self.settings.highlights {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
            0.5 + 0.5 * (ui.input(|input| input.time) * 4.0).sin() as f32
        } else {
            0.0
        };
        outline(ui, rect.expand(5.0 * wave), theme::MOTION.gamma_multiply(1.0 - 0.6 * wave), 2.0);
        outline(ui, rect, theme::MOTION, 2.0);
    }

    /// A card beside a place, or in the corner without one.
    fn show_card(
        &mut self,
        ui: &Ui,
        window: Rect,
        beside: Option<Rect>,
        add: impl FnOnce(&mut Ui),
    ) {
        let corner = window.max - self.card - Vec2::splat(SPACE) - vec2(0.0, 28.0);
        let at = beside.and_then(|rect| free_place(rect, self.card, window)).unwrap_or(corner);
        let area = Area::new(Id::unique("guide card")).order(Order::Foreground).fixed_pos(at);
        let shown = area.show(ui.ctx(), |ui| {
            let frame = Frame::popup(ui.style()).stroke(Stroke::new(1.0, theme::MOTION));
            frame.inner_margin(12.0).show(ui, |ui| {
                ui.set_width(CARD_WIDTH);
                ui.spacing_mut().item_spacing.y = 8.0;
                add(ui);
            });
        });
        let size = shown.response.rect.size();
        if (size - self.card).length() > 1.0 {
            self.card = size;
            ui.ctx().request_repaint();
        }
    }

    fn show_tip(&mut self, ui: &Ui, window: Rect, hovered: Option<Target>, targets: &[Target]) {
        let busy = ui.input(|input| input.pointer.any_down()) || Popup::is_any_open(ui.ctx());
        let hovered = hovered.filter(|target| {
            self.settings.tooltips && !self.explains && !busy && !target.hint.is_empty()
        });
        let Some(target) = hovered else {
            self.rests = None;
            return;
        };
        let now = ui.input(|input| input.time);
        let since = match self.rests {
            Some((rect, since)) if rect == target.rect => since,
            _ => now,
        };
        self.rests = Some((target.rect, since));
        let left = REST_SECONDS - (now - since);
        if left > 0.0 {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(left));
            return;
        }
        let painter = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, Id::unique("tip")));
        let text =
            |text: &str, font, color| painter.layout(text.to_owned(), font, color, TIP_WIDTH);
        let hint = text(target.hint, theme::small(), theme::TEXT_WEAK);
        let name =
            (!target.name.is_empty()).then(|| text(target.name, theme::value(), theme::TEXT));
        let head = name.as_ref().map_or(0.0, |name| name.size().y + 3.0);
        let width = name.as_ref().map_or(0.0, |name| name.size().x).max(hint.size().x);
        let size = vec2(width, head + hint.size().y) + Vec2::splat(16.0);
        let picture = targets
            .iter()
            .find(|other| other.kind == Kind::Picture && other.rect.contains(target.rect.center()));
        let beside = picture.map_or(target.rect, |picture| picture.rect);
        let Some(at) = free_place(beside, size, window) else { return };
        let rect = Rect::from_min_size(at, size);
        painter.rect_filled(rect, 6.0, theme::RAISED);
        painter.rect_stroke(rect, 6.0, Stroke::new(1.0, theme::TRACK), StrokeKind::Inside);
        if let Some(name) = name {
            painter.galley(at + Vec2::splat(8.0), name, theme::TEXT);
        }
        painter.galley(at + vec2(8.0, 8.0 + head), hint, theme::TEXT_WEAK);
    }
}

fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::heading()).color(theme::TEXT));
}

fn outline(ui: &Ui, rect: Rect, color: Color32, width: f32) {
    let painter = ui.ctx().layer_painter(LayerId::new(Order::Middle, Id::unique("outline")));
    painter.rect_stroke(rect.expand(2.0), 6.0, Stroke::new(width, color), StrokeKind::Outside);
}

/// Room for something of this size beside a place, without covering it: below, above, to the right
/// or to the left.
fn free_place(rect: Rect, size: Vec2, window: Rect) -> Option<Pos2> {
    let inside = window.shrink(4.0);
    let x = (rect.center().x - size.x / 2.0).clamp(inside.left(), inside.right() - size.x);
    let y = (rect.center().y - size.y / 2.0).clamp(inside.top(), inside.bottom() - size.y);
    let places = [
        pos2(x, rect.bottom() + SPACE),
        pos2(x, rect.top() - SPACE - size.y),
        pos2(rect.right() + SPACE, y),
        pos2(rect.left() - SPACE - size.x, y),
    ];
    places.into_iter().find(|at| inside.contains_rect(Rect::from_min_size(*at, size)))
}

/// The button at the top, which also ends whatever help is on.
pub fn draw_button(ui: &Ui, rect: Rect, is_on: bool) -> egui::Response {
    let response = ui.interact(rect, Id::unique("help"), Sense::click());
    let lit = is_on || response.hovered();
    let color = if is_on { theme::MOTION } else { theme::TRACK };
    ui.painter().rect_stroke(rect, 5.0, Stroke::new(1.0, color), StrokeKind::Inside);
    let color = if lit { theme::TEXT } else { theme::TEXT_WEAK };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Help", theme::value(), color);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_come_back_as_they_were() {
        let settings = Settings {
            seen: true,
            tooltips: false,
            highlights: true,
            done: vec!["Save your sound".to_owned()],
        };
        let read = Settings::read(&settings.write());
        assert!(read.seen && !read.tooltips && read.highlights && read.done == settings.done);
        let new = Settings::read("");
        assert!(!new.seen && new.tooltips && new.highlights && new.done.is_empty());
    }
}
