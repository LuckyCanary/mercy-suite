//! The window of the note editor: the notes of a take as blocks over time and pitch.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use egui::{
    Align2, Color32, Id, Popup, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, pos2,
    vec2,
};
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug_egui::{
    EguiEditor, EguiEditorState, EguiNiceSettings, Frame, NiceEguiApp, RepaintNotifier, baseview,
    create_egui_editor,
};

use super::controls::{Notes, menu_entry, text_button};
use super::tuner::{note_name, tunings};
use super::{return_keyboard_focus, theme, zoom};
use crate::files;
use crate::takes::{EDITS, LONGEST_SECONDS, Note, STEP, Stage, Take, TakeParams, View, tab};

pub const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1000.0, 620.0);
const MARGIN: f32 = 12.0;
const KEYS_WIDTH: f32 = 44.0;
/// The shortest stretch of time that fills the window, in seconds, and the fewest semitones.
const CLOSEST_SECONDS: f32 = 0.5;
const FEWEST_ROWS: f32 = 13.0;
const UNDO_STEPS: usize = 100;

/// What the window shows of the take: from when, for how long, and the pitch at the bottom and how
/// many semitones from there.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sight {
    from: f32,
    seconds: f32,
    lowest: f32,
    rows: f32,
}

impl Sight {
    fn of(take: &Take, notes: &[Note]) -> Self {
        let pitches = || notes.iter().map(Note::target);
        let low = pitches().reduce(f32::min).unwrap_or(48.0).floor() - 2.5;
        let high = pitches().reduce(f32::max).unwrap_or(60.0).ceil() + 2.5;
        let rows = (high - low).max(FEWEST_ROWS);
        Self {
            from: 0.0,
            seconds: take.seconds().max(CLOSEST_SECONDS),
            lowest: 0.5 * (low + high - rows),
            rows,
        }
    }

    fn x(&self, rect: Rect, seconds: f32) -> f32 {
        rect.left() + (seconds - self.from) / self.seconds * rect.width()
    }

    fn y(&self, rect: Rect, pitch: f32) -> f32 {
        rect.bottom() - (pitch - self.lowest) / self.rows * rect.height()
    }

    /// Zooms in time around a place in the window, as a share of its width, and stays in the take.
    fn zoom(&mut self, factor: f32, around: f32, length: f32) {
        let longest = length.max(CLOSEST_SECONDS);
        let seconds = (self.seconds * factor).clamp(CLOSEST_SECONDS, longest);
        self.from += around * (self.seconds - seconds);
        self.seconds = seconds;
        self.stay(length);
    }

    fn stay(&mut self, length: f32) {
        self.from = self.from.clamp(0.0, (length - self.seconds).max(0.0));
        self.lowest = self.lowest.clamp(0.0, 127.0 - self.rows);
    }
}

/// A drag that began on a note, or beside all of them.
#[derive(Clone, Copy)]
enum Drag {
    /// Moves the chosen notes. This one lands on whole semitones.
    Notes {
        held: usize,
        moved: f32,
    },
    Sight,
}

#[derive(Clone, Copy, PartialEq)]
enum Knob {
    Drift,
    Vibrato,
}

/// A button that changes notes.
type Action = (&'static str, fn(&mut Note));

pub struct TakeEditor {
    params: Arc<TakeParams>,
    notes: Notes,
    /// Of the take that is shown.
    version: Option<u32>,
    sight: Option<Sight>,
    /// By their place in the take. None are all of them.
    chosen: BTreeSet<usize>,
    drag: Option<Drag>,
    /// The notes while the mouse still changes them.
    draft: Option<Vec<Note>>,
    undone: Vec<Vec<Note>>,
    done: Vec<Vec<Note>>,
    last_edit: i32,
    /// What the last export came to.
    notice: String,
    /// Where exports go.
    pub folder: Option<PathBuf>,
    host: Option<GuiContext>,
}

pub fn create(
    params: Arc<TakeParams>,
    state: Arc<EguiEditorState>,
    repaint: RepaintNotifier,
) -> Option<EguiEditor<TakeEditor>> {
    let settings = EguiNiceSettings::new().with_tile("Mercy Notes");
    create_egui_editor(state, repaint, settings, TakeEditor::new(params))
}

impl NiceEguiApp for TakeEditor {
    fn build(
        &mut self,
        context: egui::Context,
        host: GuiContext,
        _frame: &mut Frame,
    ) -> Result<(), baseview::HandlerError> {
        theme::apply(&context);
        context.options_mut(|options| options.zoom_with_keyboard = false);
        context.set_zoom_factor(zoom::read());
        self.host = Some(host);
        Ok(())
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame) {
        if let Some(host) = self.host.clone() {
            self.draw(ui, &host);
        }
        if frame.baseview_window().has_focus() && !ui.input(|input| input.pointer.any_down()) {
            return_keyboard_focus();
        }
    }

    fn editor_closed(&mut self) {
        self.host = None;
    }
}

impl TakeEditor {
    pub fn new(params: Arc<TakeParams>) -> Self {
        Self {
            params,
            notes: Notes::default(),
            version: None,
            sight: None,
            chosen: BTreeSet::new(),
            drag: None,
            draft: None,
            undone: Vec::new(),
            done: Vec::new(),
            last_edit: 0,
            notice: String::new(),
            folder: files::music_folder().map(|folder| folder.join("Tabs")),
            host: None,
        }
    }

    /// Lets the host know that the project changed.
    fn mark_edit(&mut self, host: &GuiContext) {
        let edits = &self.params.edits;
        // The host may take a while to pass on the last value, and an undo sets an older one.
        let mut next = (self.last_edit + 1) % (EDITS + 1);
        if next == edits.value() {
            next = (next + 1) % (EDITS + 1);
        }
        self.last_edit = next;
        let setter = host.param_setter();
        setter.begin_set_parameter(edits);
        setter.set_parameter(edits, next);
        setter.end_set_parameter(edits);
    }

    fn set(&mut self, notes: Vec<Note>, host: &GuiContext) {
        self.params.control.set_notes(notes);
        self.mark_edit(host);
    }

    /// Puts changed notes in place of those there were.
    fn commit(&mut self, before: Vec<Note>, after: Vec<Note>, host: &GuiContext) {
        if before == after {
            return;
        }
        if self.done.len() == UNDO_STEPS {
            self.done.remove(0);
        }
        self.done.push(before);
        self.undone.clear();
        self.set(after, host);
    }

    fn is_meant(&self, index: usize) -> bool {
        self.chosen.is_empty() || self.chosen.contains(&index)
    }

    /// The notes with a change to those that are chosen.
    fn changed(&self, notes: &[Note], change: impl Fn(&mut Note)) -> Vec<Note> {
        let mut notes = notes.to_vec();
        let meant = notes.iter_mut().enumerate().filter(|(index, _)| self.is_meant(*index));
        meant.for_each(|(_, note)| change(note));
        notes
    }

    pub fn draw(&mut self, ui: &Ui, host: &GuiContext) {
        let control = self.params.control.clone();
        let version = control.version();
        let view = control.view();
        if self.version != Some(version) {
            // Undoing across takes would put notes where there are none.
            self.done.clear();
            self.undone.clear();
            self.chosen.clear();
            (self.draft, self.drag, self.sight) = (None, None, None);
            self.notice.clear();
            // A new recording is a change the project has to keep.
            if self.version.is_some() && !view.notes.is_empty() {
                self.mark_edit(host);
            }
            self.version = Some(version);
        }
        let window = Rect::from_min_size(Pos2::ZERO, vec2(WINDOW_SIZE.width, WINDOW_SIZE.height));
        ui.painter().rect_filled(window, 0.0, theme::BACKGROUND);
        let inner = window.shrink(MARGIN);
        let row = |top: f32, height: f32| {
            Rect::from_min_size(pos2(inner.left(), top), vec2(inner.width(), height))
        };
        let roll = Rect::from_min_max(
            pos2(inner.left() + KEYS_WIDTH, inner.top() + 44.0),
            pos2(inner.right(), inner.bottom() - 104.0),
        );
        match &view.take {
            Some(take) => self.draw_roll(ui, roll, take, &view.notes, view.start, host),
            None => draw_welcome(ui, row(roll.top(), roll.height()), control.stage()),
        }
        self.draw_header(ui, row(inner.top(), 32.0), &view, host);
        self.draw_tools(ui, row(roll.bottom() + 12.0, 60.0), &view.notes, host);
        let footer = row(inner.bottom() - 18.0, 18.0);
        let hint = "Drag a note to another pitch, with Shift for fine steps. Double-click tunes it. \
                    Ctrl-click chooses several. Wheel zooms, dragging beside the notes moves the view.";
        let place = footer.left_center();
        ui.painter().text(place, Align2::LEFT_CENTER, hint, theme::small(), theme::TEXT_WEAK);
        let size = Rect::from_min_max(pos2(footer.right() - 70.0, footer.top()), footer.max);
        zoom::draw(ui, &self.notes, size);
    }

    fn draw_header(&mut self, ui: &Ui, rect: Rect, view: &View, host: &GuiContext) {
        let (notes, message) = (&view.notes, &view.message);
        let control = self.params.control.clone();
        let painter = ui.painter();
        let title = rect.left_center();
        painter.text(title, Align2::LEFT_CENTER, "Mercy Notes", theme::title(), theme::TEXT);
        let at = |left: f32, width: f32| {
            Rect::from_min_size(pos2(rect.left() + left, rect.top() + 2.0), vec2(width, 28.0))
        };
        let stage = control.stage();
        let name = match stage {
            Stage::Idle => "Record",
            Stage::Armed => "Cancel",
            Stage::Recording => "Stop",
            Stage::Finished => "Wait",
        };
        let record = at(130.0, 90.0);
        if stage != Stage::Idle {
            painter.rect_filled(record, 4.0, theme::WARNING.gamma_multiply(0.35));
        }
        if text_button(ui, record, Id::unique("take record"), name).clicked() {
            match stage {
                Stage::Idle => control.arm(),
                _ => control.stop(),
            }
        }
        let say = |text: &str, color| {
            let place = pos2(rect.left() + 234.0, rect.center().y);
            super::cut_text(ui, place - vec2(0.0, 8.0), 300.0, text, color);
        };
        match stage {
            Stage::Armed => say("Now press play. The take ends when you stop.", theme::WARNING),
            Stage::Recording => say("Recording. Stop the song to end the take.", theme::WARNING),
            Stage::Finished => say("Finding the notes...", theme::TEXT_WEAK),
            Stage::Idle if !message.is_empty() => say(message, theme::WARNING),
            Stage::Idle => say(&self.notice, theme::TEXT_WEAK),
        }
        if stage != Stage::Idle {
            ui.request_repaint();
        }

        let export = text_button(ui, at(552.0, 76.0), Id::unique("take export"), "Export");
        Popup::menu(&export).show(|ui| {
            for (name, strings) in tunings() {
                if menu_entry(ui, &format!("Tab, {name}")) {
                    self.export(view, Some(strings));
                }
            }
            if menu_entry(ui, "MIDI") {
                self.export(view, None);
            }
        });

        let original = self.params.bypass.value();
        let place = at(640.0, 110.0);
        if original {
            painter.rect_filled(place, 4.0, theme::ACCENT.gamma_multiply(0.35));
        }
        if text_button(ui, place, Id::unique("take original"), "Hear original").clicked() {
            let setter = host.param_setter();
            setter.begin_set_parameter(&self.params.bypass);
            setter.set_parameter(&self.params.bypass, !original);
            setter.end_set_parameter(&self.params.bypass);
        }
        if text_button(ui, at(764.0, 60.0), Id::unique("take undo"), "Undo").clicked()
            && let Some(before) = self.done.pop()
        {
            self.undone.push(notes.to_vec());
            self.set(before, host);
        }
        if text_button(ui, at(832.0, 60.0), Id::unique("take redo"), "Redo").clicked()
            && let Some(after) = self.undone.pop()
        {
            self.done.push(notes.to_vec());
            self.set(after, host);
        }
        if text_button(ui, at(900.0, 76.0), Id::unique("take fit"), "Show all").clicked() {
            self.sight = None;
        }
    }

    /// Writes the notes as tab for these strings, or as MIDI without any.
    fn export(&mut self, view: &View, strings: Option<&[i32]>) {
        self.notice = self.write_file(view, strings).unwrap_or_else(|why| why);
    }

    fn write_file(&self, view: &View, strings: Option<&[i32]>) -> Result<String, String> {
        if view.notes.is_empty() {
            return Err("There are no notes yet. Record a take first.".to_owned());
        }
        let grid = view.grid.ok_or("Record it again: the tempo of this take isn't known.")?;
        let (extension, bytes, missing) = match strings {
            Some(strings) => {
                let (xml, missing) = tab::music_xml(&view.notes, &grid, strings);
                ("musicxml", xml.into_bytes(), missing)
            }
            None => ("mid", tab::midi(&view.notes, &grid), 0),
        };
        let folder = self.folder.as_deref().ok_or("There is no folder for music")?;
        let path = files::save_new(folder, "Tab", extension, &bytes)
            .map_err(|error| format!("Can't save in {}: {error}", folder.display()))?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        Ok(match missing {
            0 => format!("Saved {name} in Music, Mercy Suite, Tabs"),
            _ => format!("Saved {name}. {missing} notes don't fit the tuning."),
        })
    }

    fn draw_tools(&mut self, ui: &Ui, rect: Rect, saved: &[Note], host: &GuiContext) {
        if saved.is_empty() {
            return;
        }
        let notes = self.draft.clone().unwrap_or_else(|| saved.to_vec());
        let meant: Vec<&Note> = notes
            .iter()
            .enumerate()
            .filter(|(index, _)| self.is_meant(*index))
            .map(|(_, n)| n)
            .collect();
        let Some(first) = meant.first() else { return };
        let (title, about) = match (self.chosen.len(), meant.len()) {
            (0, count) => ("All notes".to_owned(), format!("{count} in this take")),
            (1, _) => {
                let nearest = first.target().round();
                let cents = 100.0 * (first.target() - nearest);
                (note_name(nearest as i32), format!("{cents:+.0} cents, moved {:+.2}", first.shift))
            }
            (count, _) => (format!("{count} notes"), "chosen".to_owned()),
        };
        let painter = ui.painter();
        let left = rect.left_top();
        painter.text(left, Align2::LEFT_TOP, title, theme::title(), theme::TEXT);
        let place = left + vec2(0.0, 28.0);
        painter.text(place, Align2::LEFT_TOP, about, theme::small(), theme::TEXT_WEAK);

        let actions: [Action; 4] = [
            ("In tune", Note::tune),
            ("Down 1", |note| note.shift -= 1.0),
            ("Up 1", |note| note.shift += 1.0),
            ("As played", Note::reset),
        ];
        for (index, (name, change)) in actions.into_iter().enumerate() {
            let min = pos2(rect.left() + 190.0 + 92.0 * index as f32, rect.top() + 8.0);
            let place = Rect::from_min_size(min, vec2(84.0, 28.0));
            if text_button(ui, place, Id::unique(("take action", index)), name).clicked() {
                let after = self.changed(saved, change);
                self.commit(saved.to_vec(), after, host);
            }
        }
        let average = |value: fn(&Note) -> f32| {
            meant.iter().map(|note| value(note)).sum::<f32>() / meant.len() as f32
        };
        let knobs = [
            (Knob::Drift, "Drift", average(|note| note.drift), 1.0),
            (Knob::Vibrato, "Vibrato", average(|note| note.vibrato), 2.0),
        ];
        for (index, (knob, name, value, most)) in knobs.into_iter().enumerate() {
            let min = pos2(rect.left() + 580.0 + 204.0 * index as f32, rect.top() + 8.0);
            let place = Rect::from_min_size(min, vec2(192.0, 28.0));
            let (response, wanted) = slider(ui, place, name, value, most);
            if let Some(wanted) = wanted {
                self.draft = Some(self.changed(saved, |note| match knob {
                    Knob::Drift => note.drift = wanted,
                    Knob::Vibrato => note.vibrato = wanted,
                }));
            }
            if (response.drag_stopped() || response.clicked())
                && let Some(after) = self.draft.take()
            {
                self.commit(saved.to_vec(), after, host);
            }
        }
    }

    fn draw_roll(
        &mut self,
        ui: &Ui,
        rect: Rect,
        take: &Take,
        saved: &[Note],
        start: f64,
        host: &GuiContext,
    ) {
        let mut sight = self.sight.unwrap_or_else(|| Sight::of(take, saved));
        let response = ui.interact(rect, Id::unique("take roll"), Sense::click_and_drag());
        self.use_wheel(ui, &response, &mut sight, take.seconds());
        self.use_mouse(ui, &response, &mut sight, take.seconds(), saved, host);
        self.sight = Some(sight);

        draw_rows(ui, rect, &sight);
        let painter = ui.painter().with_clip_rect(rect);
        let every = [0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0, 60.0];
        let every = every.into_iter().find(|every| sight.seconds / every < 12.0).unwrap_or(60.0);
        let first = (sight.from / every).ceil() as i32;
        for index in first..=((sight.from + sight.seconds) / every) as i32 {
            let seconds = index as f32 * every;
            let x = sight.x(rect, seconds);
            painter.vline(x, rect.y_range(), Stroke::new(1.0, theme::RAISED));
            // One at the edge would be cut.
            if x < rect.right() - 40.0 {
                let place = pos2(x + 4.0, rect.top() + 2.0);
                let text = format!("{seconds:.0$} s", if every < 1.0 { 2 } else { 0 });
                painter.text(place, Align2::LEFT_TOP, text, theme::small(), theme::TEXT_WEAK);
            }
        }

        let notes = self.draft.as_deref().unwrap_or(saved);
        for (index, note) in notes.iter().enumerate().filter(|(_, note)| take.holds(note)) {
            let is_chosen = self.chosen.contains(&index);
            draw_note(&painter, rect, &sight, take, note, is_chosen);
        }
        let place = self.params.control.place().map(|place| (place - start) as f32);
        if let Some(place) = place.filter(|place| (0.0..=take.seconds()).contains(place)) {
            let line = Stroke::new(2.0, theme::TEXT);
            painter.vline(sight.x(rect, place), rect.y_range(), line);
        }
    }

    fn use_wheel(&self, ui: &Ui, response: &Response, sight: &mut Sight, length: f32) {
        let Some(mouse) = response.hover_pos() else { return };
        let turned = ui.input(|input| input.smooth_scroll_delta);
        let rect = response.rect;
        if turned.y != 0.0 {
            let around = (mouse.x - rect.left()) / rect.width();
            sight.zoom((-turned.y / 300.0).exp(), around, length);
        }
        if turned.x != 0.0 {
            sight.from -= turned.x / rect.width() * sight.seconds;
            sight.stay(length);
        }
    }

    fn use_mouse(
        &mut self,
        ui: &Ui,
        response: &Response,
        sight: &mut Sight,
        length: f32,
        saved: &[Note],
        host: &GuiContext,
    ) {
        let rect = response.rect;
        let seen = *sight;
        let under = |place: Pos2| {
            saved.iter().position(|note| block(rect, &seen, note).expand(3.0).contains(place))
        };
        let (fine, several) = ui.input(|input| (input.modifiers.shift, input.modifiers.command));
        if response.hovered() && response.hover_pos().and_then(under).is_some() {
            ui.set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        if response.drag_started()
            && let Some(from) = ui.input(|input| input.pointer.press_origin())
        {
            self.drag = Some(match under(from) {
                Some(held) => {
                    if !self.chosen.contains(&held) {
                        self.chosen = BTreeSet::from([held]);
                    }
                    Drag::Notes { held, moved: 0.0 }
                }
                None => Drag::Sight,
            });
        }
        let delta = response.drag_delta();
        match &mut self.drag {
            Some(Drag::Notes { held, moved }) if response.dragged() => {
                *moved -= delta.y / rect.height() * sight.rows;
                let from = saved[*held].target();
                let by = if fine { *moved } else { (from + *moved).round() - from };
                // Not before it is clear where to, or a shaking hand would tune it.
                let by = if !fine && moved.abs() < 0.3 { 0.0 } else { by };
                self.draft = Some(self.changed(saved, |note| note.shift += by));
            }
            Some(Drag::Sight) if response.dragged() => {
                sight.from -= delta.x / rect.width() * sight.seconds;
                sight.lowest += delta.y / rect.height() * sight.rows;
                sight.stay(length);
            }
            _ => {}
        }
        if response.drag_stopped() {
            if let (Some(Drag::Notes { .. }), Some(after)) = (self.drag.take(), self.draft.take()) {
                self.commit(saved.to_vec(), after, host);
            }
            self.drag = None;
        }
        if response.clicked() {
            let found = response.interact_pointer_pos().and_then(under);
            match found {
                Some(index) if several => {
                    if !self.chosen.remove(&index) {
                        self.chosen.insert(index);
                    }
                }
                Some(index) => self.chosen = BTreeSet::from([index]),
                None => self.chosen.clear(),
            }
            if response.double_clicked() && found.is_some() {
                let after = self.changed(saved, Note::tune);
                self.commit(saved.to_vec(), after, host);
            }
        }
    }
}

/// Where a note is drawn: over the time it lasts, around the pitch it ends up at.
fn block(rect: Rect, sight: &Sight, note: &Note) -> Rect {
    let [left, right] = [note.from, note.to].map(|step| sight.x(rect, step as f32 * STEP));
    let half = 0.42 * rect.height() / sight.rows;
    let y = sight.y(rect, note.target());
    Rect::from_min_max(pos2(left, y - half), pos2(right.max(left + 2.0), y + half))
}

fn draw_note(
    painter: &egui::Painter,
    rect: Rect,
    sight: &Sight,
    take: &Take,
    note: &Note,
    is_chosen: bool,
) {
    let body = block(rect, sight, note);
    if !body.intersects(rect) {
        return;
    }
    if note.shift.abs() > 0.2 {
        let was = body.translate(vec2(0.0, note.shift / sight.rows * rect.height()));
        let edge = Stroke::new(1.0, theme::TRACK);
        painter.rect_stroke(was, 4.0, edge, StrokeKind::Inside);
    }
    let color = if note.is_changed() { theme::MOTION } else { theme::ACCENT };
    painter.rect_filled(body, 4.0, color.gamma_multiply(if is_chosen { 0.55 } else { 0.3 }));
    let edge = if is_chosen { theme::TEXT } else { color };
    painter.rect_stroke(body, 4.0, Stroke::new(1.0, edge), StrokeKind::Inside);
    // One point for each pixel is all that shows.
    let stride = ((sight.seconds / STEP / rect.width()) as usize).max(1);
    let line: Vec<Pos2> = take
        .bend(note)
        .iter()
        .enumerate()
        .step_by(stride)
        .map(|(index, (_, pitch))| {
            let seconds = (note.from + index) as f32 * STEP;
            pos2(sight.x(rect, seconds), sight.y(rect, *pitch))
        })
        .collect();
    painter.add(Shape::line(line, Stroke::new(1.5, theme::TEXT)));
    if body.width() > 34.0 && body.height() > 15.0 {
        let place = body.left_top() + vec2(5.0, 1.0);
        let name = note_name(note.target().round() as i32);
        painter.text(place, Align2::LEFT_TOP, name, theme::small(), theme::TEXT);
    }
}

/// The semitones, darker where a piano has black keys, with their names.
fn draw_rows(ui: &Ui, rect: Rect, sight: &Sight) {
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, theme::CARD);
    let height = rect.height() / sight.rows;
    let keys = rect.with_min_x(rect.left() - KEYS_WIDTH);
    let clipped = painter.with_clip_rect(keys);
    for pitch in sight.lowest.floor() as i32..=(sight.lowest + sight.rows).ceil() as i32 {
        let y = sight.y(rect, pitch as f32);
        let is_black = matches!(pitch.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
        if is_black {
            let row = Rect::from_x_y_ranges(rect.x_range(), y - 0.5 * height..=y + 0.5 * height);
            clipped.rect_filled(row, 0.0, theme::BACKGROUND);
        }
        // Names closer than this would touch, so then only each C has one.
        let is_named = if height > 16.0 { !is_black } else { pitch.rem_euclid(12) == 0 };
        let is_whole = y > rect.top() + 8.0 && y < rect.bottom() - 8.0;
        if is_named && is_whole {
            let place = pos2(rect.left() - 8.0, y);
            let name = note_name(pitch);
            clipped.text(place, Align2::RIGHT_CENTER, name, theme::small(), theme::TEXT_WEAK);
        }
    }
}

fn draw_welcome(ui: &Ui, rect: Rect, stage: Stage) {
    let painter = ui.painter();
    painter.rect_filled(rect, theme::CORNER, theme::CARD);
    let lines = [
        "Put this first on a track with a recorded part, one note at a time.".to_owned(),
        "Click Record, then play the song from where the part starts.".to_owned(),
        format!(
            "Stop, and every note is a block. Takes last up to {:.0} minutes.",
            LONGEST_SECONDS / 60.0
        ),
    ];
    let title = match stage {
        Stage::Idle => "Fix single notes of a take",
        Stage::Armed => "Waiting for the song",
        Stage::Recording => "Recording",
        Stage::Finished => "Finding the notes",
    };
    let middle = rect.center() - vec2(0.0, 50.0);
    painter.text(middle, Align2::CENTER_CENTER, title, theme::title(), theme::TEXT);
    for (index, line) in lines.iter().enumerate() {
        let place = middle + vec2(0.0, 36.0 + 24.0 * index as f32);
        painter.text(place, Align2::CENTER_CENTER, line, theme::value(), theme::TEXT_WEAK);
    }
}

/// Fills up to the value, which it returns while the mouse sets it. A double click sets it to 1.
fn slider(ui: &Ui, rect: Rect, name: &str, value: f32, most: f32) -> (Response, Option<f32>) {
    let response = ui.interact(rect, Id::unique(("take slider", name)), Sense::click_and_drag());
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, theme::RAISED);
    let filled = rect.with_max_x(rect.left() + (value / most).clamp(0.0, 1.0) * rect.width());
    painter.rect_filled(filled, 4.0, theme::ACCENT.gamma_multiply(0.35));
    let color: Color32 = if response.hovered() { theme::TEXT } else { theme::TEXT_WEAK };
    let left = rect.left_center() + vec2(8.0, 0.0);
    painter.text(left, Align2::LEFT_CENTER, name, theme::value(), color);
    let right = rect.right_center() - vec2(8.0, 0.0);
    let text = format!("{:.0}%", 100.0 * value);
    painter.text(right, Align2::RIGHT_CENTER, text, theme::value(), color);
    let wanted = if response.double_clicked() {
        Some(1.0)
    } else if response.dragged() || response.clicked() {
        let share = |mouse: Pos2| ((mouse.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        response.interact_pointer_pos().map(|mouse| (100.0 * most * share(mouse)).round() / 100.0)
    } else {
        None
    };
    (response, wanted)
}
