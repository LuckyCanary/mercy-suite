//! The tab on its page, where it can be heard and corrected, and kept as test clips.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;

use egui::{
    Align2, Color32, Event, EventFilter, Id, Key, Pos2, Rect, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};

use super::controls::{Kind, Notes, arrow, cut_text, text_button, wheel_notches};
use super::theme;
use crate::takes::phrase::{Changed, Clip, Phrase};
use crate::takes::tab::{HIGHEST_FRET, Sheet, SheetNote};
use crate::takes::tabber::TabControl;

const BARS_ACROSS: i32 = 4;
/// Between two strings, and between two lines of bars.
const STRING_SPACE: f32 = 13.0;
const LINE_SPACE: f32 = 34.0;
/// Between the line of a bar and its first note.
const BAR_EDGE: f32 = 14.0;
/// What can be clicked above the strings.
const ABOVE: f32 = 20.0;
/// For the numbers of the first bars.
const TOP: f32 = 18.0;
const BUTTON_HEIGHT: f32 = 22.0;
const UNDO_STEPS: usize = 100;
/// Digits and turns of the wheel this close together, in seconds, are one change.
const TOGETHER: f64 = 1.0;
/// Playing starts this long before a note, in seconds.
const RUN_UP: f64 = 0.05;
const HINT: &str = "Click a note to correct it, or an empty place on a string to add one. Click \
                    above the strings to hear it from there.";
const CHOSEN_HINT: &str = "Type its fret or turn the wheel. Arrows go to another note or string, \
                           Delete removes it, Enter says it is right, Space plays.";
const CLIPS_HINT: &str = "Click a clip to leave it out, or to take it in again.";

/// A phrase with its tab in the chosen tuning.
struct Shown {
    phrase: Arc<Phrase>,
    tuning: usize,
    sheet: Arc<Sheet>,
}

/// What the mouse or the keyboard asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Choose(Option<usize>),
    /// To the note before or after.
    Go(i32),
    NextDoubt,
    Right,
    Fret(i32),
    Digit(i32),
    Move {
        is_up: bool,
    },
    Delete,
    Add {
        tick: i32,
        string: usize,
    },
    Undo,
    Redo,
    /// From here, or from the chosen note.
    Play(Option<i32>),
    Hush,
    Toggle(usize),
    Save,
    Cancel,
}

#[derive(Default)]
pub struct TabSheet {
    shown: Option<Shown>,
    undo: Vec<Arc<Phrase>>,
    redo: Vec<Arc<Phrase>>,
    chosen: Option<usize>,
    /// The note whose fret was changed last, when, and the digit that was typed for it.
    last: Option<(usize, f64, Option<i32>)>,
    /// Whether the chosen note has to come into sight.
    seeks: bool,
    /// The row where it played last.
    row: Option<i32>,
    /// What can be kept, and whether it will be.
    clips: Option<Vec<(Clip, bool)>>,
    kept: Option<(Arc<Phrase>, usize, PathBuf)>,
    notice: Option<(String, Color32)>,
    pub folder: Option<PathBuf>,
}

impl TabSheet {
    /// Where the clips of what is shown were written to.
    pub fn kept(&self) -> Option<&PathBuf> {
        let shown = self.shown.as_ref()?;
        let (phrase, tuning, path) = self.kept.as_ref()?;
        (Arc::ptr_eq(phrase, &shown.phrase) && *tuning == shown.tuning).then_some(path)
    }

    /// Shows the clips that the recording can be cut into.
    pub fn offer_clips(&mut self) {
        let Some(Shown { phrase, sheet, .. }) = &self.shown else { return };
        if sheet.notes.iter().any(|note| note.place.is_none()) {
            let text = "Delete the notes marked ? or choose another tuning first.";
            self.notice = Some((text.to_owned(), theme::WARNING));
            return;
        }
        self.clips = Some(phrase.clips(sheet).into_iter().map(|clip| (clip, true)).collect());
        self.chosen = None;
        self.notice = None;
    }

    /// Goes by what was recorded or chosen since.
    fn renew(&mut self, phrase: &Arc<Phrase>, tuning: usize, strings: &[i32]) {
        let is_same = |shown: &Shown| Arc::ptr_eq(&shown.phrase, phrase);
        if self.shown.as_ref().is_some_and(|shown| is_same(shown) && shown.tuning == tuning) {
            return;
        }
        if !self.shown.as_ref().is_some_and(is_same) {
            let folder = self.folder.take();
            *self = Self { folder, ..Self::default() };
        }
        self.show(phrase.clone(), tuning, strings);
    }

    fn show(&mut self, phrase: Arc<Phrase>, tuning: usize, strings: &[i32]) {
        let sheet = Arc::new(phrase.sheet(strings));
        self.shown = Some(Shown { phrase, tuning, sheet });
        self.clips = None;
        self.notice = None;
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui,
        notes: &Notes,
        control: &TabControl,
        phrase: &Arc<Phrase>,
        (tuning, name, strings): (usize, &'static str, &'static [i32]),
        rect: Rect,
    ) {
        self.renew(phrase, tuning, strings);
        let Some(Shown { sheet, phrase, .. }) = &self.shown else { return };
        let (sheet, phrase) = (sheet.clone(), phrase.clone());
        let line = Rect::from_min_size(rect.min, vec2(rect.width(), BUTTON_HEIGHT));
        let mut acts = self.draw_tools(ui, notes, control, &phrase, (&sheet, name), line);
        let below = rect.with_min_y(line.bottom() + 6.0);
        acts.extend(self.draw_sheet(ui, notes, control, &phrase, (&sheet, strings), below));
        for act in acts {
            self.act(ui, control, act, strings);
            ui.request_repaint();
        }
    }

    /// The line above the tab.
    fn draw_tools(
        &self,
        ui: &Ui,
        notes: &Notes,
        control: &TabControl,
        phrase: &Phrase,
        (sheet, tuning): (&Sheet, &str),
        line: Rect,
    ) -> Vec<Act> {
        let acts = RefCell::new(Vec::new());
        let button = |left: f32, width: f32, name: &'static str, text: &str, hint, act| {
            let place = pos2(line.left() + left, line.top());
            let place = Rect::from_min_size(place, vec2(width, line.height()));
            let response = text_button(ui, place, Id::unique(("tab tool", name)), text);
            notes.point(&response, Kind::Button, name, hint);
            if response.clicked() {
                acts.borrow_mut().push(act);
            }
        };
        let doubts =
            sheet.notes.iter().filter(|note| phrase.notes[note.note].is_doubtful()).count();
        let info = |text: &str, width: f32, color: Color32| {
            cut_text(ui, line.min + vec2(0.0, 4.0), width, text, color);
        };
        if control.place().is_some() {
            button(1008.0, 64.0, "Hear it", "Stop", "Stops playing.", Act::Hush);
        } else {
            let hint = "Plays what you recorded through your sound, from the chosen note on.";
            button(1008.0, 64.0, "Hear it", "Hear it", hint, Act::Play(None));
        }
        if let Some(clips) = &self.clips {
            let count = clips.iter().filter(|clip| clip.1).count();
            let doubt = match doubts {
                0 => String::new(),
                1 => " 1 note is still doubtful.".to_owned(),
                _ => format!(" {doubts} notes are still doubtful."),
            };
            let text =
                format!("{} clips, cut at pauses. Click one to leave it out.{doubt}", clips.len());
            let color = if doubts > 0 { theme::WARNING } else { theme::TEXT };
            info(&text, 620.0, color);
            if count > 0 {
                let hint = "Writes each clip without effects, and its tab, for testing how well \
                            notes are found. The tab should be what you played, mistakes included.";
                let text = if count == 1 { "Save 1 clip" } else { &format!("Save {count} clips") };
                button(792.0, 110.0, "Save clips", text, hint, Act::Save);
            }
            button(908.0, 64.0, "Cancel", "Cancel", "Goes back to the tab.", Act::Cancel);
            return acts.into_inner();
        }
        if !self.undo.is_empty() {
            let hint = "Takes back the last correction. Ctrl+Z after a click on the tab.";
            button(892.0, 52.0, "Undo", "Undo", hint, Act::Undo);
        }
        if !self.redo.is_empty() {
            let hint = "Makes the correction again. Ctrl+Y after a click on the tab.";
            button(950.0, 52.0, "Redo", "Redo", hint, Act::Redo);
        }
        let missing = sheet.notes.iter().filter(|note| note.place.is_none()).count();
        let count = sheet.notes.len();
        let (text, color) = match &self.notice {
            Some((text, color)) => (text.clone(), *color),
            None if missing > 0 => {
                (format!("{missing} of {count} notes don't fit {tuning}."), theme::WARNING)
            }
            None => (format!("{count} notes, {} bars", sheet.bars), theme::TEXT_WEAK),
        };
        info(&text, 390.0, color);
        if doubts > 0 {
            let text = format!("Next of {doubts} doubtful");
            let hint = "Goes to the next red note, which it isn't sure you played.";
            button(400.0, 150.0, "Next doubtful", &text, hint, Act::NextDoubt);
        }
        let Some(chosen) = self.chosen_in(sheet) else { return acts.into_inner() };
        button(752.0, 54.0, "Delete", "Delete", "Removes the note.", Act::Delete);
        if phrase.notes[chosen.note].is_doubtful() {
            let hint = "Says that the note is as you played it, and goes to the next doubtful one.";
            button(812.0, 74.0, "It is right", "It is right", hint, Act::Right);
        }
        let Some((_, fret)) = chosen.place else { return acts.into_inner() };
        let hint = "The fret of the chosen note. You can also type it, or turn the wheel on it.";
        button(596.0, 22.0, "Lower fret", "-", hint, Act::Fret(fret - 1));
        button(642.0, 22.0, "Higher fret", "+", hint, Act::Fret(fret + 1));
        let text = |left: f32, align: Align2, text: &str, color: Color32| {
            let place = pos2(line.left() + left, line.center().y);
            ui.painter().text(place, align, text, theme::small(), color);
        };
        text(590.0, Align2::RIGHT_CENTER, "Fret", theme::TEXT_WEAK);
        text(630.0, Align2::CENTER_CENTER, &fret.to_string(), theme::TEXT);
        text(706.0, Align2::RIGHT_CENTER, "String", theme::TEXT_WEAK);
        for (left, name, is_up) in [(708.0, "Higher string", true), (728.0, "Lower string", false)]
        {
            let place = Rect::from_min_size(line.min + vec2(left, 0.0), vec2(20.0, line.height()));
            let direction = if is_up { Vec2::UP } else { Vec2::DOWN };
            let response = arrow(ui, place, Id::unique(name), direction);
            let hint = "Plays the same note on another string.";
            notes.point(&response, Kind::Button, name, hint);
            if response.clicked() {
                acts.borrow_mut().push(Act::Move { is_up });
            }
        }
        acts.into_inner()
    }

    fn chosen_in(&self, sheet: &Sheet) -> Option<SheetNote> {
        sheet.notes.iter().find(|note| Some(note.note) == self.chosen).copied()
    }

    fn draw_sheet(
        &mut self,
        ui: &mut Ui,
        notes: &Notes,
        control: &TabControl,
        phrase: &Phrase,
        (sheet, strings): (&Sheet, &[i32]),
        rect: Rect,
    ) -> Vec<Act> {
        let mut acts = Vec::new();
        let builder = UiBuilder::new().max_rect(rect);
        ui.scope_builder(builder, |ui| {
            ScrollArea::vertical().id_salt("tab sheet").auto_shrink(false).show(ui, |ui| {
                let rows = (sheet.bars + BARS_ACROSS - 1) / BARS_ACROSS;
                let page = Page { corner: Pos2::ZERO, width: rect.width() - 38.0, sheet, strings };
                let size = vec2(rect.width() - 14.0, TOP + rows as f32 * page.line());
                let area = ui.allocate_exact_size(size, Sense::hover()).0;
                let page = Page { corner: area.min + vec2(24.0, TOP), ..page };
                let response = ui.interact(area, Id::unique("tab sheet"), Sense::click());
                let hint = match (&self.clips, self.chosen) {
                    (Some(_), _) => CLIPS_HINT,
                    (None, Some(_)) => CHOSEN_HINT,
                    (None, None) => HINT,
                };
                notes.point(&response, Kind::Picture, "Tab", hint);
                if let Some(clips) = &self.clips {
                    page.draw_clips(ui, clips);
                }
                (0..rows).for_each(|row| page.draw_row(ui, row));
                self.draw_notes(ui, &page, phrase);
                self.follow(ui, control, &page, phrase);
                if response.clicked() && ui.input(|input| input.pointer.primary_clicked()) {
                    response.request_focus();
                    let place = response.interact_pointer_pos().and_then(|at| page.find(at));
                    acts.extend(place.and_then(|place| self.click(&page, place)));
                } else if let Some(at) = response.hover_pos() {
                    self.hover(ui, &page, at, &mut acts);
                }
                if response.has_focus() {
                    let filter = EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                        ..Default::default()
                    };
                    ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
                    self.use_keys(ui, control, sheet, response.id, &mut acts);
                }
            });
        });
        acts
    }

    fn draw_notes(&mut self, ui: &Ui, page: &Page, phrase: &Phrase) {
        let painter = ui.painter();
        let is_left_out = |note: &SheetNote| {
            let is_in = |clip: &(Clip, bool)| clip.1 && clip.0.notes.contains(note);
            self.clips.as_ref().is_some_and(|clips| !clips.iter().any(is_in))
        };
        for note in &page.sheet.notes {
            let (string, text) = match note.place {
                Some((string, fret)) => (string, format!("{fret}{}", note.technique.marks())),
                None => (page.strings.len() - 1, "?".to_owned()),
            };
            let color = match note.place {
                _ if is_left_out(note) => theme::TRACK,
                Some(_) if !phrase.notes[note.note].is_doubtful() => theme::TEXT,
                _ => theme::WARNING,
            };
            let place = page.place(note.from, string);
            let galley = painter.layout_no_wrap(text, theme::value(), color);
            let behind = Rect::from_center_size(place, galley.size() + vec2(2.0, -2.0));
            painter.rect_filled(behind, 0.0, theme::CARD);
            painter.galley(place - 0.5 * galley.size(), galley, color);
            if Some(note.note) == self.chosen {
                let around = behind.expand2(vec2(2.0, 0.0));
                let edge = Stroke::new(1.5, theme::ACCENT);
                painter.rect_stroke(around, 3.0, edge, StrokeKind::Outside);
                if std::mem::take(&mut self.seeks) {
                    ui.scroll_to_rect(around.expand(30.0), None);
                }
            }
        }
    }

    /// Shows where it plays, and keeps that in sight.
    fn follow(&mut self, ui: &Ui, control: &TabControl, page: &Page, phrase: &Phrase) {
        let Some(place) = control.place() else {
            self.row = None;
            return;
        };
        let end = page.sheet.bars * page.sheet.bar - 1;
        let tick = phrase.place(page.sheet, f64::from(place)).clamp(0, end);
        let (top, bottom) = (page.place(tick, page.strings.len() - 1), page.place(tick, 0));
        let line = Rect::from_min_max(top, bottom).expand2(vec2(0.0, 6.0));
        ui.painter().vline(line.left(), line.y_range(), Stroke::new(1.5, theme::ACCENT));
        let row = page.row(tick);
        if self.row.replace(row) != Some(row) {
            ui.scroll_to_rect(line.expand(20.0), None);
        }
        ui.request_repaint();
    }

    fn click(&self, page: &Page, place: Found) -> Option<Act> {
        match place {
            Found::Above(tick) => Some(Act::Play(Some(tick))),
            Found::String { tick, .. } if self.clips.is_some() => {
                let starts =
                    |(clip, _): &(Clip, bool)| clip.notes.iter().any(|note| note.from <= tick);
                self.clips.as_ref()?.iter().rposition(starts).map(Act::Toggle)
            }
            Found::String { note: Some(note), .. } => Some(Act::Choose(Some(note.note))),
            Found::String { tick, string, note: None } => {
                Some(Act::Add { tick: page.sheet.nearest(tick), string })
            }
        }
    }

    /// Shows what a click would add, and turns the chosen note with the wheel.
    fn hover(&self, ui: &Ui, page: &Page, at: Pos2, acts: &mut Vec<Act>) {
        let Some(Found::String { tick, string, note }) = page.find(at) else { return };
        if self.clips.is_some() {
            return;
        }
        let Some(note) = note else {
            let tick = page.sheet.nearest(tick);
            if page.sheet.at(tick, string).is_some() {
                return;
            }
            let fret = page.sheet.likely_fret(tick, string);
            let place = page.place(tick, string);
            let color = theme::ACCENT.gamma_multiply(0.8);
            let text = fret.to_string();
            ui.painter().text(place, Align2::CENTER_CENTER, text, theme::value(), color);
            return;
        };
        if Some(note.note) == self.chosen
            && let Some((_, fret)) = note.place
        {
            let notches = wheel_notches(ui, Id::unique("tab fret")) as i32;
            // The tab itself stays where it is.
            ui.input_mut(|input| input.smooth_scroll_delta = Vec2::ZERO);
            if notches != 0 {
                acts.push(Act::Fret((fret + notches).clamp(0, HIGHEST_FRET)));
            }
        }
    }

    fn use_keys(
        &mut self,
        ui: &Ui,
        control: &TabControl,
        sheet: &Sheet,
        id: Id,
        acts: &mut Vec<Act>,
    ) {
        let fret = self.chosen_in(sheet).and_then(|note| note.place).map(|place| place.1);
        let toggle = if control.place().is_some() { Act::Hush } else { Act::Play(None) };
        let events = ui.input(|input| input.events.clone());
        for event in events {
            let act = match event {
                Event::Text(text) => match text.as_str() {
                    "+" => fret.map(|fret| Act::Fret(fret + 1)),
                    "-" => fret.map(|fret| Act::Fret(fret - 1)),
                    _ => text.parse().ok().filter(|digit| (0..10).contains(digit)).map(Act::Digit),
                },
                Event::Key { key, pressed: true, modifiers, .. } => match key {
                    Key::Z if modifiers.command && modifiers.shift => Some(Act::Redo),
                    Key::Z if modifiers.command => Some(Act::Undo),
                    Key::Y if modifiers.command => Some(Act::Redo),
                    Key::Space => Some(toggle),
                    Key::ArrowLeft => Some(Act::Go(-1)),
                    Key::ArrowRight => Some(Act::Go(1)),
                    Key::ArrowUp => Some(Act::Move { is_up: true }),
                    Key::ArrowDown => Some(Act::Move { is_up: false }),
                    Key::Delete | Key::Backspace => Some(Act::Delete),
                    Key::Enter => Some(Act::Right),
                    Key::Escape => {
                        ui.memory_mut(|memory| memory.surrender_focus(id));
                        Some(if self.clips.is_some() { Act::Cancel } else { Act::Choose(None) })
                    }
                    _ => None,
                },
                _ => None,
            };
            acts.extend(act);
        }
    }

    fn act(&mut self, ui: &Ui, control: &TabControl, act: Act, strings: &'static [i32]) {
        let Some(Shown { phrase, sheet, .. }) = &self.shown else { return };
        let (phrase, sheet) = (phrase.clone(), sheet.clone());
        // Keys that change the tab wait until the clips are done with.
        let is_for_clips =
            matches!(act, Act::Play(_) | Act::Hush | Act::Toggle(_) | Act::Save | Act::Cancel);
        if self.clips.is_some() && !is_for_clips {
            return;
        }
        let chosen = self.chosen_in(&sheet);
        let now = ui.input(|input| input.time);
        let last = self.last.take().filter(|(note, time, _)| {
            Some(*note) == chosen.map(|note| note.note) && now - time < TOGETHER
        });
        match act {
            Act::Choose(note) => self.choose(note),
            Act::Go(by) => {
                let at = sheet.notes.iter().position(|note| Some(note.note) == self.chosen);
                let next = at.and_then(|at| at.checked_add_signed(by as isize));
                if let Some(note) = next.and_then(|next| sheet.notes.get(next)) {
                    self.choose(Some(note.note));
                }
            }
            Act::NextDoubt => self.go_to_doubt(chosen),
            Act::Right => {
                let Some(note) = chosen else { return };
                if phrase.notes[note.note].is_doubtful() {
                    let trusted = phrase.trust(&sheet, strings, note.note);
                    self.commit(control, trusted, strings, true);
                }
                self.go_to_doubt(Some(note));
            }
            Act::Fret(_) | Act::Digit(_) => {
                let Some((note, (string, _))) = chosen.and_then(|x| Some((x.note, x.place?)))
                else {
                    return;
                };
                let before = last.and_then(|last| last.2);
                let (fret, digit) = match act {
                    Act::Digit(digit) => {
                        let both = before.map(|before| 10 * before + digit);
                        let both = both.filter(|fret| *fret <= HIGHEST_FRET);
                        (both.unwrap_or(digit), both.is_none().then_some(digit))
                    }
                    Act::Fret(fret) => (fret, None),
                    _ => return,
                };
                if let Some(changed) = phrase.put(&sheet, strings, note, (string, fret)) {
                    let at = changed.1;
                    self.commit(control, changed, strings, last.is_none());
                    self.last = Some((at, now, digit));
                }
            }
            Act::Move { is_up } => {
                let to = chosen.and_then(|x| phrase.change_string(&sheet, strings, &x, is_up));
                if let Some(changed) = to {
                    self.commit(control, changed, strings, true);
                }
            }
            Act::Delete => {
                if let Some(note) = chosen {
                    let left = phrase.remove(&sheet, strings, note.note);
                    if left.notes.is_empty() {
                        let text = "The last note has to stay.".to_owned();
                        self.notice = Some((text, theme::WARNING));
                        return;
                    }
                    self.commit(control, (left, 0), strings, true);
                    self.chosen = None;
                }
            }
            Act::Add { tick, string } => {
                if let Some(note) = sheet.at(tick, string) {
                    return self.choose(Some(note.note));
                }
                let place = (string, sheet.likely_fret(tick, string));
                let added = phrase.add(&sheet, strings, tick, place);
                self.commit(control, added, strings, true);
            }
            Act::Undo | Act::Redo => self.go_back(control, strings, act == Act::Undo),
            Act::Play(tick) => {
                let first = sheet.notes.first().map(|note| note.note);
                let from = match (tick, chosen.map(|note| note.note).or(first)) {
                    (Some(tick), _) => phrase.moment(&sheet, tick),
                    (None, Some(note)) => phrase.played(note).0,
                    (None, None) => 0.0,
                };
                control.play(phrase.sound.clone(), from - RUN_UP);
            }
            Act::Hush => control.hush(),
            Act::Toggle(at) => {
                if let Some((_, is_in)) = self.clips.as_mut().and_then(|clips| clips.get_mut(at)) {
                    *is_in = !*is_in;
                }
            }
            Act::Save => self.save(&phrase, strings),
            Act::Cancel => self.clips = None,
        }
    }

    fn choose(&mut self, note: Option<usize>) {
        self.chosen = note;
        self.seeks = note.is_some();
        self.notice = None;
    }

    /// The first doubtful note after one, or the first of all.
    fn go_to_doubt(&mut self, after: Option<SheetNote>) {
        let Some(Shown { phrase, sheet, .. }) = &self.shown else { return };
        let at = after.and_then(|after| {
            let is_it = |note: &SheetNote| (note.from, note.place) == (after.from, after.place);
            sheet.notes.iter().position(is_it)
        });
        let (before, rest) = sheet.notes.split_at(at.map_or(0, |at| at + 1));
        let mut all = rest.iter().chain(before);
        let next = all.find(|note| phrase.notes[note.note].is_doubtful()).map(|note| note.note);
        if next.is_some() {
            self.choose(next);
        }
    }

    pub fn is_corrected(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Writes the tab for another part of the neck. That can be undone if there are corrections,
    /// since it takes back strings chosen by hand. Otherwise choosing again does the same.
    pub fn move_to(&mut self, control: &TabControl, near: Option<i32>, strings: &[i32]) {
        let Some(Shown { phrase, tuning, .. }) = &self.shown else { return };
        let (phrase, tuning) = (Arc::new(phrase.moved_to(near)), *tuning);
        if self.is_corrected() {
            self.remember();
        }
        self.redo.clear();
        control.change(phrase.clone());
        self.show(phrase, tuning, strings);
    }

    /// Keeps what is shown, to go back to.
    fn remember(&mut self) {
        let Some(Shown { phrase, .. }) = &self.shown else { return };
        self.undo.push(phrase.clone());
        if self.undo.len() > UNDO_STEPS {
            self.undo.remove(0);
        }
    }

    /// Takes over a change. One that goes on with the last is undone with it.
    fn commit(
        &mut self,
        control: &TabControl,
        (phrase, note): Changed,
        strings: &[i32],
        is_new: bool,
    ) {
        let Some(Shown { tuning, .. }) = &self.shown else { return };
        let tuning = *tuning;
        if is_new {
            self.remember();
        }
        self.redo.clear();
        let phrase = Arc::new(phrase);
        control.change(phrase.clone());
        self.show(phrase, tuning, strings);
        self.choose(Some(note));
    }

    fn go_back(&mut self, control: &TabControl, strings: &[i32], is_undo: bool) {
        let Some(Shown { phrase: before, tuning, .. }) = &self.shown else { return };
        let (before, tuning) = (before.clone(), *tuning);
        let (from, to) = if is_undo {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        let Some(phrase) = from.pop() else { return };
        // Another number of notes makes the chosen one another.
        self.chosen = self.chosen.filter(|_| phrase.notes.len() == before.notes.len());
        to.push(before);
        control.change(phrase.clone());
        self.show(phrase, tuning, strings);
    }

    fn save(&mut self, phrase: &Arc<Phrase>, strings: &[i32]) {
        let (Some(clips), Some(shown)) = (&self.clips, &self.shown) else { return };
        let save = || {
            let folder = self.folder.as_deref().ok_or("There is no folder for music")?;
            let mut paths = Vec::new();
            for (clip, _) in clips.iter().filter(|clip| clip.1) {
                let path = phrase.save_clip(folder, clip, strings);
                let failed = |error| format!("Can't save in {}: {error}", folder.display());
                paths.push(path.map_err(failed)?);
            }
            Ok::<_, String>(paths)
        };
        let notice = match save() {
            Ok(paths) => {
                let text = match paths.len() {
                    1 => "Saved 1 test clip.".to_owned(),
                    count => format!("Saved {count} test clips."),
                };
                let kept = |path: PathBuf| (phrase.clone(), shown.tuning, path);
                self.kept = paths.into_iter().next_back().map(kept);
                (text, theme::ACCENT)
            }
            Err(why) => (why, theme::WARNING),
        };
        self.notice = Some(notice);
        self.clips = None;
    }
}

/// What is at a point of the tab.
enum Found<'a> {
    Above(i32),
    String { tick: i32, string: usize, note: Option<&'a SheetNote> },
}

/// Where everything is on the page.
struct Page<'a> {
    /// The left end of the highest string in the first row.
    corner: Pos2,
    width: f32,
    sheet: &'a Sheet,
    strings: &'a [i32],
}

impl Page<'_> {
    fn line(&self) -> f32 {
        STRING_SPACE * (self.strings.len() - 1) as f32 + LINE_SPACE
    }

    fn bar_width(&self) -> f32 {
        self.width / BARS_ACROSS as f32
    }

    fn row(&self, tick: i32) -> i32 {
        tick.div_euclid(BARS_ACROSS * self.sheet.bar)
    }

    /// The highest string is at the top.
    fn y(&self, row: i32, string: usize) -> f32 {
        let below = STRING_SPACE * (self.strings.len() - 1 - string) as f32;
        self.corner.y + row as f32 * self.line() + below
    }

    fn place(&self, tick: i32, string: usize) -> Pos2 {
        let row = self.row(tick);
        let within = tick - row * BARS_ACROSS * self.sheet.bar;
        let (bar, within) = (within / self.sheet.bar, within % self.sheet.bar);
        // Notes keep off the lines of the bars, as they do in print.
        let share = within as f32 / self.sheet.bar as f32;
        let x = bar as f32 * self.bar_width() + BAR_EDGE + share * (self.bar_width() - BAR_EDGE);
        pos2(self.corner.x + x, self.y(row, string))
    }

    fn find(&self, at: Pos2) -> Option<Found<'_>> {
        let from_top = at.y - self.corner.y + ABOVE;
        let row = (from_top / self.line()).floor().max(0.0);
        let down = from_top - ABOVE - row * self.line();
        let across = (at.x - self.corner.x) / self.bar_width();
        let bar = across.floor();
        let edge = BAR_EDGE / self.bar_width();
        let share = ((across - bar - edge) / (1.0 - edge)).max(0.0);
        let bars = row as i32 * BARS_ACROSS + bar as i32;
        if !(0.0..BARS_ACROSS as f32).contains(&across) || bars >= self.sheet.bars {
            return None;
        }
        let tick = bars * self.sheet.bar + (share * self.sheet.bar as f32) as i32;
        if down < -0.5 * STRING_SPACE {
            return Some(Found::Above(tick));
        }
        let from_highest = (down / STRING_SPACE).round() as usize;
        let string = (self.strings.len() - 1).checked_sub(from_highest)?;
        // One without a place stands on the highest string.
        let string_of = |note: &SheetNote| note.place.map_or(self.strings.len() - 1, |x| x.0);
        let off = |note: &SheetNote| (self.place(note.from, string).x - at.x).abs();
        let near = self.sheet.notes.iter().filter(|note| {
            string_of(note) == string && self.row(note.from) == row as i32 && off(note) < 8.0
        });
        let note = near.min_by(|a, b| off(a).total_cmp(&off(b)));
        Some(Found::String { tick, string, note })
    }

    fn draw_row(&self, ui: &Ui, row: i32) {
        let painter = ui.painter();
        let first = row * BARS_ACROSS;
        let bars = BARS_ACROSS.min(self.sheet.bars - first);
        let (left, bar_width) = (self.corner.x, self.bar_width());
        let (top, bottom) = (self.y(row, self.strings.len() - 1), self.y(row, 0));
        let right = left + bars as f32 * bar_width;
        let thin = Stroke::new(1.0, theme::TRACK);
        for (string, open) in self.strings.iter().enumerate() {
            painter.hline(left..=right, self.y(row, string), thin);
            let name = super::tuner::note(*open as f32).0;
            let place = pos2(left - 12.0, self.y(row, string));
            painter.text(place, Align2::CENTER_CENTER, name, theme::small(), theme::TEXT_WEAK);
        }
        for beat in 0..bars * self.sheet.bar / self.sheet.beat {
            let x = self.place(first * self.sheet.bar + beat * self.sheet.beat, 0).x;
            painter.vline(x, bottom + 5.0..=bottom + 9.0, thin);
        }
        for bar in 0..=bars {
            let x = left + bar as f32 * bar_width;
            painter.vline(x, top..=bottom, Stroke::new(1.0, theme::TEXT_WEAK));
            if bar < bars {
                let number = (first + bar + 1).to_string();
                let place = pos2(x + 3.0, top - 4.0);
                painter.text(place, Align2::LEFT_BOTTOM, number, theme::small(), theme::TEXT_WEAK);
            }
        }
    }

    /// The clips behind the tab, each up to where the next one starts.
    fn draw_clips(&self, ui: &Ui, clips: &[(Clip, bool)]) {
        let start = |(clip, _): &(Clip, bool)| clip.notes.iter().map(|note| note.from).min();
        let end = self.sheet.bars * self.sheet.bar;
        let row_ticks = BARS_ACROSS * self.sheet.bar;
        for (index, clip) in clips.iter().enumerate() {
            let from = start(clip).unwrap_or(0);
            let to = clips.get(index + 1).and_then(start).unwrap_or(end);
            let color = if clip.1 { theme::ACCENT } else { theme::TRACK };
            for row in self.row(from)..=self.row(to - 1) {
                let left = self.place(from.max(row * row_ticks), 0).x - 8.0;
                let last = to.min((row + 1) * row_ticks);
                let right = self.place(last - 1, 0).x.min(self.corner.x + self.width) - 6.0;
                let (top, bottom) = (self.y(row, self.strings.len() - 1), self.y(row, 0));
                let rect = Rect::from_min_max(pos2(left, top - 5.0), pos2(right, bottom + 5.0));
                if rect.is_positive() {
                    ui.painter().rect_filled(rect, 4.0, color.gamma_multiply(0.18));
                    ui.painter().vline(left, rect.y_range(), Stroke::new(2.0, color));
                }
            }
        }
    }
}
