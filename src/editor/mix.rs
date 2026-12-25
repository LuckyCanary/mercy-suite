//! The window of Mercy Mix: a row for each track.

use std::sync::Arc;

use egui::{
    Align, Align2, Color32, Id, Layout, Popup, Pos2, Rect, ScrollArea, Sense, TextEdit, Ui,
    UiBuilder, pos2, vec2,
};
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::TrackInfo;
use nice_plug_egui::{
    EguiEditor, EguiEditorState, EguiNiceSettings, Frame, NiceEguiApp, RepaintNotifier, baseview,
    create_egui_editor,
};

use super::controls::{Notes, cut_text, menu_entry, text_button};
use super::{return_keyboard_focus, theme, zoom};
use crate::mix::{
    EDITS, LEAST_SECONDS, LEVELS_DB, MixParams, Role, Track, Tracks, advice, balance,
};

pub const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(760.0, 460.0);
const MARGIN: f32 = 12.0;
pub const TABLE_WIDTH: f32 = WINDOW_SIZE.width - 2.0 * MARGIN;
const ROW_HEIGHT: f32 = 40.0;
/// Where the columns of a row start: name, role, loudness, peak and level.
const COLUMNS: [f32; 5] = [12.0, 206.0, 300.0, 440.0, 526.0];
const LEVEL_WIDTH: f32 = 196.0;
/// What the bars of the loudness show, in LUFS.
const QUIETEST_DB: f32 = -48.0;
const LOUDEST_DB: f32 = -6.0;

pub struct MixEditor {
    params: Arc<MixParams>,
    table: MixTable,
    notes: Notes,
    last_edit: i32,
    host: Option<GuiContext>,
}

/// All tracks with their levels, wherever it is shown.
pub struct MixTable {
    /// The one that shows it.
    own: Arc<Track>,
    tracks: &'static Tracks,
    /// The levels before the last change of all, by the numbers of the tracks.
    before: Vec<(u64, f32)>,
    /// The track being renamed and what was typed.
    renaming: Option<(u64, String)>,
}

pub fn create(
    params: Arc<MixParams>,
    state: Arc<EguiEditorState>,
    repaint: RepaintNotifier,
) -> Option<EguiEditor<MixEditor>> {
    let settings = EguiNiceSettings::new().with_tile("Mercy Mix");
    create_egui_editor(state, repaint, settings, MixEditor::new(params, Tracks::shared()))
}

impl NiceEguiApp for MixEditor {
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
        if frame.baseview_window().has_focus()
            && !ui.input(|input| input.pointer.any_down())
            && !ui.ctx().egui_wants_keyboard_input()
        {
            return_keyboard_focus();
        }
    }

    fn editor_closed(&mut self) {
        self.host = None;
    }

    fn track_info_changed(&mut self, info: TrackInfo) {
        self.params.track.tell_name(info.name());
    }
}

impl MixEditor {
    pub fn new(params: Arc<MixParams>, tracks: &'static Tracks) -> Self {
        let table = MixTable::new(params.track.clone(), tracks);
        Self { params, table, notes: Notes::default(), last_edit: 0, host: None }
    }

    /// Lets the host know that the project changed.
    fn mark_edit(&mut self, host: &GuiContext) {
        let edits = &self.params.edits;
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

    pub fn draw(&mut self, ui: &mut Ui, host: &GuiContext) {
        let window = Rect::from_min_size(Pos2::ZERO, vec2(WINDOW_SIZE.width, WINDOW_SIZE.height));
        ui.painter().rect_filled(window, 0.0, theme::BACKGROUND);
        let inner = window.shrink(MARGIN);
        if self.table.draw(ui, inner, "Mercy Mix") {
            self.mark_edit(host);
        }
        let size = Rect::from_min_max(inner.max - vec2(70.0, 18.0), inner.max);
        zoom::draw(ui, &self.notes, size);
    }
}

impl MixTable {
    pub fn new(own: Arc<Track>, tracks: &'static Tracks) -> Self {
        Self { own, tracks, before: Vec::new(), renaming: None }
    }

    /// Returns whether something was changed that the project keeps.
    pub fn draw(&mut self, ui: &mut Ui, inner: Rect, title: &str) -> bool {
        let tracks = self.tracks.all();
        let mut is_edited = false;
        let place = inner.left_top() + vec2(0.0, 16.0);
        ui.painter().text(place, Align2::LEFT_CENTER, title, theme::title(), theme::TEXT);

        let button = |right: f32, width: f32| {
            Rect::from_min_size(pos2(inner.right() - right, inner.top() + 2.0), vec2(width, 28.0))
        };
        let is_ready = tracks.iter().any(|track| {
            let measured = track.measured();
            measured.is_enough() && measured.role != Role::Master
        });
        let place = button(348.0, 100.0);
        if is_ready {
            ui.painter().rect_filled(place, 4.0, theme::ACCENT.gamma_multiply(0.35));
        }
        if text_button(ui, place, Id::unique("mix balance"), "Balance").clicked() && is_ready {
            self.before = tracks.iter().map(|track| (track.number(), track.level_db())).collect();
            let measured: Vec<_> = tracks.iter().map(|track| track.measured()).collect();
            for (track, level) in tracks.iter().zip(balance(&measured)) {
                if let Some(level) = level {
                    track.set_level(level);
                }
            }
            is_edited = true;
        }
        if text_button(ui, button(240.0, 100.0), Id::unique("mix undo"), "Undo balance").clicked()
            && !self.before.is_empty()
        {
            // Again brings the balance back.
            let now = tracks.iter().map(|track| (track.number(), track.level_db())).collect();
            for (number, level) in std::mem::replace(&mut self.before, now) {
                if let Some(track) = tracks.iter().find(|track| track.number() == number) {
                    track.set_level(level);
                }
            }
            is_edited = true;
        }
        if text_button(ui, button(132.0, 132.0), Id::unique("mix again"), "Measure again").clicked()
        {
            tracks.iter().for_each(|track| track.measure_again());
        }

        let heads = inner.top() + 50.0;
        for (left, name) in COLUMNS.into_iter().zip(["Track", "Role", "Loudness", "Peak", "Level"])
        {
            let place = pos2(inner.left() + left, heads);
            let font = theme::small();
            ui.painter().text(place, Align2::LEFT_CENTER, name, font, theme::TEXT_WEAK);
        }
        let list = Rect::from_min_max(
            pos2(inner.left(), heads + 14.0),
            pos2(inner.right(), inner.bottom() - 30.0),
        );
        is_edited |= ui
            .scope_builder(
                UiBuilder::new().max_rect(list).layout(Layout::top_down(Align::Min)),
                |ui| {
                    ScrollArea::vertical()
                        .auto_shrink(false)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            let mut is_edited = false;
                            for track in &tracks {
                                let size = vec2(list.width(), ROW_HEIGHT);
                                let row = ui.allocate_exact_size(size, Sense::hover()).0;
                                is_edited |= self.draw_track(ui, row, track);
                            }
                            is_edited
                        })
                        .inner
                },
            )
            .inner;

        let named: Vec<_> =
            tracks.iter().map(|track| (track.name(), track.level_db(), track.measured())).collect();
        let place = inner.left_bottom() - vec2(0.0, 16.0);
        cut_text(ui, place, inner.width() - 90.0, &advice(&named), theme::TEXT);
        is_edited
    }

    /// Returns whether something was changed that the project keeps.
    fn draw_track(&mut self, ui: &mut Ui, row: Rect, track: &Arc<Track>) -> bool {
        let mut is_edited = false;
        let number = track.number();
        let is_own = Arc::ptr_eq(track, &self.own);
        let measured = track.measured();
        ui.painter().rect_filled(row, 6.0, theme::CARD);
        if is_own {
            let edge = Rect::from_min_size(row.min, vec2(3.0, row.height()));
            ui.painter().rect_filled(edge, 1.0, theme::ACCENT);
        }
        let middle = row.center().y;
        let at = |left: f32, width: f32, height: f32| {
            Rect::from_center_size(
                pos2(row.left() + left + width / 2.0, middle),
                vec2(width, height),
            )
        };

        let place = at(COLUMNS[0], 186.0, 24.0);
        let mut is_done = false;
        if let Some((_, typed)) = self.renaming.as_mut().filter(|(renamed, _)| *renamed == number) {
            let field = ui.put(place, TextEdit::singleline(typed));
            field.request_focus();
            let ends = ui.input(|input| input.key_pressed(egui::Key::Enter));
            if ends || field.clicked_elsewhere() {
                track.rename(typed);
                (is_done, is_edited) = (true, true);
            }
        } else {
            let response = ui.interact(place, Id::unique(("mix name", number)), Sense::click());
            let color = if response.hovered() { theme::ACCENT } else { theme::TEXT };
            cut_text(ui, place.min + vec2(0.0, 4.0), place.width(), &track.name(), color);
            if response.clicked() {
                self.renaming = Some((number, track.name()));
            }
        }
        if is_done {
            self.renaming = None;
        }

        let place = at(COLUMNS[1], 80.0, 24.0);
        let role = text_button(ui, place, Id::unique(("mix role", number)), track.role().name());
        Popup::menu(&role).show(|ui| {
            for role in Role::ALL {
                if menu_entry(ui, role.name()) {
                    track.choose_role(role);
                    is_edited = true;
                }
            }
        });

        let level_db = if measured.role == Role::Master { 0.0 } else { track.level_db() };
        let bar = at(COLUMNS[2], 124.0, 20.0);
        ui.painter().rect_filled(bar, 4.0, theme::BACKGROUND);
        let write = |place: Pos2, align, text: String, color: Color32| {
            ui.painter().text(place, align, text, theme::small(), color);
        };
        if measured.is_enough() {
            let loudness = measured.loudness_db + level_db;
            let share = ((loudness - QUIETEST_DB) / (LOUDEST_DB - QUIETEST_DB)).clamp(0.0, 1.0);
            let filled = bar.with_max_x(bar.left() + share * bar.width());
            ui.painter().rect_filled(filled, 4.0, theme::ACCENT.gamma_multiply(0.45));
            let middle = bar.center();
            write(middle, Align2::CENTER_CENTER, format!("{loudness:.1} LUFS"), theme::TEXT);
            let peak = measured.peak_db + level_db;
            let color = if peak > -1.0 { theme::WARNING } else { theme::TEXT_WEAK };
            let place = pos2(row.left() + COLUMNS[3], bar.center().y);
            write(place, Align2::LEFT_CENTER, format!("{peak:+.1} dB"), color);
        } else {
            let left = (LEAST_SECONDS - measured.seconds).ceil().max(1.0);
            let text = if measured.seconds > 0.0 {
                format!("{left:.0} s more")
            } else {
                "Not heard yet".to_owned()
            };
            write(bar.center(), Align2::CENTER_CENTER, text, theme::TEXT_WEAK);
        }
        if measured.role == Role::Master {
            let place = pos2(row.left() + COLUMNS[4], middle);
            let text = "Hears the sum, and changes nothing.".to_owned();
            write(place, Align2::LEFT_CENTER, text, theme::TEXT_WEAK);
            return is_edited;
        }
        is_edited | draw_level(ui, at(COLUMNS[4], LEVEL_WIDTH, 24.0), track)
    }
}

/// Dragged like a fader. A double click sets it to 0 dB.
fn draw_level(ui: &Ui, rect: Rect, track: &Track) -> bool {
    let id = Id::unique(("mix level", track.number()));
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let (lowest, highest) = (*LEVELS_DB.start(), *LEVELS_DB.end());
    let x = |db: f32| rect.left() + (db - lowest) / (highest - lowest) * rect.width();
    if response.dragged() {
        let fine = if ui.input(|input| input.modifiers.shift) { 0.2 } else { 1.0 };
        let moved = response.drag_delta().x / rect.width() * (highest - lowest);
        track.set_level(track.level_db() + fine * moved);
    }
    if response.double_clicked() {
        track.set_level(0.0);
    }
    let level = track.level_db();
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, theme::RAISED);
    let filled = rect.with_max_x(x(level));
    painter.rect_filled(filled, 4.0, theme::ACCENT.gamma_multiply(0.35));
    painter.vline(x(0.0), rect.y_range(), egui::Stroke::new(1.0, theme::TRACK));
    let color = if response.hovered() { theme::TEXT } else { theme::TEXT_WEAK };
    let text = format!("{level:+.1} dB");
    painter.text(rect.center(), Align2::CENTER_CENTER, text, theme::value(), color);
    response.drag_stopped() || response.double_clicked()
}
