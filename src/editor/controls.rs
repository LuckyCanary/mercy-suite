//! Knobs, switches and the like, and how they change settings.

use std::cell::{Cell, RefCell};
use std::f32::consts::PI;
use std::marker::PhantomData;

use egui::text::{CCursor, CCursorRange};
use egui::{
    Align, Align2, Area, Button, Color32, Event, Id, Key, MouseWheelUnit, Order, Popup,
    PopupCloseBehavior, Pos2, Rect, Response, ScrollArea, Sense, SetOpenCommand, Shape, Stroke,
    StrokeKind, TextEdit, Ui, Vec2, pos2, vec2,
};
use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::{Param, ParamPtr};

use super::help::Help;
use super::{modulation, theme};
use crate::dsp::modulation::Source;
use crate::library::Targets;
use crate::modulation::KnobMoves;
use crate::params::{EDITS, SuiteParams};
use crate::pedal::Press;

pub const KNOB_SIZE: Vec2 = vec2(68.0, 96.0);

const RADIUS: f32 = 24.0;
/// Where a modulation's range is drawn, outside the knob's own ring.
const MODULATION_RADIUS: f32 = 28.5;
/// The box that shows a choice, in the place of a knob's dial.
const CHOICE_SIZE: Vec2 = vec2(74.0, 40.0);
/// The bottom part of a knob, which shows its value and takes a typed one.
const VALUE_HEIGHT: f32 = 20.0;
const START_ANGLE: f32 = 0.75 * PI;
const SWEEP: f32 = 1.5 * PI;
/// Pixels of vertical movement for the whole range.
const DRAG_DISTANCE: f32 = 200.0;
pub const FINE: f32 = 0.1;
const POINTS_PER_NOTCH: f32 = 50.0;

/// What the footer says while the pointer rests on nothing in particular.
pub const GENERAL_HINT: &str = "Drag a knob up or down, with Shift for fine steps. Double-click \
                                resets it, a click on its value lets you type one.";

/// How much larger than usual a control is drawn to fill its room. In coarse steps, as every size of
/// text is kept in memory.
fn scale_of(rect: Rect) -> f32 {
    (10.0 * rect.height() / KNOB_SIZE.y).round() / 10.0
}

/// Any parameter, whether the host knows it or not, for as long as it is borrowed.
#[derive(Clone, Copy)]
pub struct Setting<'a> {
    param: ParamPtr,
    borrowed: PhantomData<&'a ()>,
}

impl<'a, P: Param> From<&'a P> for Setting<'a> {
    fn from(param: &'a P) -> Self {
        Self { param: param.as_ptr(), borrowed: PhantomData }
    }
}

impl Setting<'_> {
    pub fn id(self) -> Id {
        Id::unique(self.param)
    }

    /// As set, without what the host or a modulation adds.
    pub fn value(self) -> f32 {
        // SAFETY: here and below, the parameter is borrowed for as long as this exists.
        unsafe { self.param.unmodulated_normalized_value() }
    }

    pub fn is_on(self) -> bool {
        self.value() > 0.5
    }

    pub fn default(self) -> f32 {
        // SAFETY: see `value`.
        unsafe { self.param.default_normalized_value() }
    }

    /// Between which positions the plugin's sources, or else the host, move the setting.
    fn moved_range(self, moves: Option<&KnobMoves>) -> Option<(f32, f32)> {
        // SAFETY: see `value`.
        let (set, played) = (self.value(), unsafe { self.param.modulated_normalized_value() });
        match moves.filter(|moves| !moves.pulls.is_empty()) {
            Some(moves) => Some(moves.range(played)),
            None => (set != played).then(|| (set.min(played), set.max(played))),
        }
    }

    pub fn is(self, param: ParamPtr) -> bool {
        self.param == param
    }

    pub fn text(self, value: f32) -> String {
        // SAFETY: see `value`.
        unsafe { self.param.normalized_value_to_string(value, true) }
    }

    fn parse(self, text: &str) -> Option<f32> {
        // SAFETY: see `value`.
        let value = unsafe { self.param.string_to_normalized_value(text) }?;
        value.is_finite().then(|| value.clamp(0.0, 1.0))
    }

    /// The names to choose from, for settings that aren't numbers.
    fn choices(self) -> Option<Vec<(f32, String)>> {
        let ParamPtr::EnumParam(_) = self.param else { return None };
        // SAFETY: see `value`.
        let last = unsafe { self.param.step_count() }?;
        let at = |index: usize| index as f32 / last as f32;
        Some((0..=last).map(|index| (at(index), self.text(at(index)))).collect())
    }

    fn step(self, from: f32, up: bool, fine: bool) -> f32 {
        // SAFETY: see `value`.
        unsafe {
            if up {
                self.param.next_normalized_step(from, fine)
            } else {
                self.param.previous_normalized_step(from, fine)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Tab,
    /// An effect in the list.
    Entry,
    Tile,
    Knob,
    Switch,
    Button,
    /// A part of the window with other things in it.
    Area,
    /// A picture with points to drag. No tooltip covers it.
    Picture,
}

/// Something in the window that can be pointed at, as of this frame.
#[derive(Clone)]
pub struct Target {
    pub kind: Kind,
    /// Empty for what has none.
    pub name: &'static str,
    pub hint: &'static str,
    /// What can be seen of it.
    pub rect: Rect,
    /// The texts of the card it is on.
    pub help: Option<&'static Help>,
    /// What it is set to, in words, while clicks explain.
    pub value: Option<String>,
}

/// What the controls leave behind for the rest of the window.
#[derive(Default)]
pub struct Notes {
    /// Explains whatever the pointer rests on.
    pub hint: Cell<&'static str>,
    /// Everything drawn so far in this frame.
    pub targets: RefCell<Vec<Target>>,
    /// The one the pointer is on.
    pub hovered: RefCell<Option<Target>>,
    /// The texts of the card being drawn.
    pub help: Cell<Option<&'static Help>>,
    /// Whether clicks explain, so that targets need their values.
    pub explains: Cell<bool>,
    /// The source that clicked and dragged knobs are connected to, instead of being turned.
    pub connecting: Cell<Option<Source>>,
    last_edit: Cell<i32>,
    /// Whether anything was changed by hand since this was last reset.
    pub edited: Cell<bool>,
}

impl Notes {
    /// Forgets the last frame.
    pub fn start(&self, explains: bool) {
        self.hint.set(GENERAL_HINT);
        self.targets.borrow_mut().clear();
        self.hovered.replace(None);
        self.help.set(None);
        self.explains.set(explains);
    }

    /// Lets the help know of something, and explains it while the pointer is on it.
    pub fn point(&self, response: &Response, kind: Kind, name: &'static str, hint: &'static str) {
        let hovered = response.hovered() || response.dragged();
        self.note(response.interact_rect, hovered, kind, name, hint, None);
    }

    pub fn mark(&self, rect: Rect, name: &'static str) {
        self.note(rect, false, Kind::Area, name, "", None);
    }

    pub fn note(
        &self,
        rect: Rect,
        hovered: bool,
        kind: Kind,
        name: &'static str,
        hint: &'static str,
        setting: Option<Setting>,
    ) {
        if !rect.is_positive() {
            return;
        }
        let value = setting.filter(|_| self.explains.get()).map(|setting| {
            let (now, start) = (setting.text(setting.value()), setting.text(setting.default()));
            format!("Now {now}. It starts at {start}.")
        });
        let target = Target { kind, name, hint, rect, help: self.help.get(), value };
        if hovered {
            self.hint.set(hint);
            self.hovered.replace(Some(target.clone()));
        }
        self.targets.borrow_mut().push(target);
    }
}

/// Changes settings. The host is asked for those it knows. It doesn't know those of copies, which
/// are set directly.
#[derive(Clone, Copy)]
pub struct Hand<'a> {
    pub host: &'a GuiContext,
    pub params: &'a SuiteParams,
    pub notes: &'a Notes,
    pub for_copy: bool,
}

impl Hand<'_> {
    pub fn begin(&self, setting: Setting) {
        if !self.for_copy {
            // SAFETY: the setting is borrowed.
            unsafe { self.host.raw_begin_set_parameter(setting.param) };
        }
    }

    pub fn set(&self, setting: Setting, value: f32) {
        self.notes.edited.set(true);
        // SAFETY: the setting is borrowed, and storing its value is a single atomic write that the
        // audio thread may read at any time.
        unsafe {
            if self.for_copy {
                setting.param._internal_set_normalized_value(value);
            } else {
                self.host.raw_set_parameter_normalized(setting.param, value);
            }
        }
    }

    pub fn end(&self, setting: Setting) {
        if self.for_copy {
            self.mark_edit();
        } else {
            // SAFETY: the setting is borrowed.
            unsafe { self.host.raw_end_set_parameter(setting.param) };
        }
    }

    pub fn change(&self, setting: Setting, value: f32) {
        self.begin(setting);
        self.set(setting, value);
        self.end(setting);
    }

    /// With a right click the host takes the button's parameter for the last one touched, which is
    /// what it teaches a pedal. It stays off, so nothing happens yet.
    pub fn offer_to_pedal(&self, button: &Response, press: Press) {
        if button.secondary_clicked() {
            self.change(self.params.pedal.button(press).into(), 0.0);
        }
    }

    /// Changes many settings of a copy, and its files, as one step.
    pub fn change_copy(&self, targets: &Targets) {
        for (param, value) in &targets.knobs {
            // SAFETY: targets are used up while the parameters they were made from are borrowed.
            unsafe { param._internal_set_normalized_value(*value) };
        }
        targets.choose_files();
        self.mark_edit();
    }

    /// Tells the host that the saved state is no longer the same, after a change to what it doesn't
    /// know. Hosts save the whole state for their undo when a parameter has been moved, so one that
    /// does nothing else moves here.
    pub fn mark_edit(&self) {
        let edits = &self.params.edits;
        // The host may take a while to pass on the last value, and an undo sets an older one.
        let mut next = (self.notes.last_edit.get() + 1) % (EDITS + 1);
        if next == edits.value() {
            next = (next + 1) % (EDITS + 1);
        }
        self.notes.last_edit.set(next);
        let setter = self.host.param_setter();
        setter.begin_set_parameter(edits);
        setter.set_parameter(edits, next);
        setter.end_set_parameter(edits);
    }

    pub fn explain(&self, response: &Response, hint: &'static str) {
        self.notes.point(response, Kind::Button, "", hint);
    }
}

/// Where a knob's coloured arc starts.
#[derive(Clone, Copy)]
pub enum Origin {
    Minimum,
    Centre,
}

impl Origin {
    fn position(self) -> f32 {
        match self {
            Origin::Minimum => 0.0,
            Origin::Centre => 0.5,
        }
    }
}

/// A setting as a card shows it.
#[derive(Clone, Copy)]
pub struct Control<'a> {
    pub label: &'static str,
    pub setting: Setting<'a>,
    pub origin: Origin,
}

/// Draws controls that belong together.
#[derive(Clone, Copy)]
pub struct Panel<'a> {
    pub ui: &'a Ui,
    pub hand: Hand<'a>,
    pub color: Color32,
    /// Whether what they control is switched on.
    pub on: bool,
}

impl Panel<'_> {
    /// A setting that is one of several names. Clicking it opens the list, and the arrows below step
    /// through it. Everything else works as on a knob.
    fn choice(
        &self,
        rect: Rect,
        control: Control,
        hint: &'static str,
        moves: Option<&KnobMoves>,
        choices: &[(f32, String)],
    ) {
        let Self { ui, hand, on, .. } = *self;
        let Control { label, setting, .. } = control;
        let scale = scale_of(rect);
        let response = ui.interact(rect, setting.id(), Sense::click_and_drag());
        let hovered = response.hovered() || response.dragged();
        hand.notes.note(response.interact_rect, hovered, Kind::Knob, label, hint, Some(setting));
        let moved = -response.drag_delta().y / DRAG_DISTANCE;
        let connects = hand.notes.connecting.get().zip(moves);
        match connects {
            Some((source, moves)) => modulation::connect(ui, hand, source, moves, &response, moved),
            None => self.turn(setting, &response, moved),
        }
        let centre = pos2(rect.center().x, rect.top() + scale * (RADIUS + 6.0));
        let body = Rect::from_center_size(centre, scale * CHOICE_SIZE);
        let below =
            Rect::from_min_max(pos2(rect.left(), rect.bottom() - scale * VALUE_HEIGHT), rect.max);
        let idle = connects.is_none() && !response.dragged();
        let over_steps = idle && ui.rect_contains_pointer(below);
        self.edit_value(setting, &response, body, idle && !over_steps, moves);

        let value = setting.value();
        let name = setting.text(value);
        let current = choices.iter().position(|(_, other)| *other == name).unwrap_or(0);
        let painter = ui.painter();
        let color = theme::dim_unless(on, self.color);
        let lit = hovered && !over_steps;
        painter.rect_filled(body, 6.0, if lit { theme::TRACK } else { theme::RAISED });
        let edge = Stroke::new(1.0, if lit { color } else { theme::TRACK });
        painter.rect_stroke(body, 6.0, edge, StrokeKind::Inside);
        let text = theme::dim_unless(on, theme::TEXT);
        let mut job = egui::text::LayoutJob::simple(
            name,
            theme::scaled(theme::small(), scale),
            text,
            scale * CHOICE_SIZE.x - 8.0,
        );
        job.halign = Align::Center;
        let galley = painter.layout_job(job);
        let top = pos2(centre.x, centre.y - galley.size().y / 2.0);
        painter.galley(top, galley, text);

        // Where sources move it, as on a knob's outer ring.
        let across = |position: f32| body.left() + 5.0 + position * (body.width() - 10.0);
        if let Some((low, high)) = setting.moved_range(moves) {
            let line = Rect::from_x_y_ranges(
                across(low)..=across(high),
                body.bottom() + 1.0..=body.bottom() + 3.0,
            );
            painter.rect_filled(line, 1.0, theme::dim_unless(on, theme::MOTION));
        }
        if let Some(moves) = moves.filter(|moves| !moves.pulls.is_empty()) {
            let now = pos2(across(moves.now.unwrap_or(value)), body.bottom() + 2.0);
            painter.circle_filled(now, 3.0, theme::dim_unless(on, theme::TEXT));
        }

        painter.text(
            pos2(centre.x, below.top() - 1.0),
            Align2::CENTER_BOTTOM,
            label,
            theme::scaled(theme::small(), scale),
            theme::dim_unless(on, theme::TEXT_WEAK),
        );
        if let Some(pull) = connects.and_then(|(source, moves)| moves.pull(source)) {
            let (at, text) = (below.center(), modulation::amount_text(pull));
            painter.text(
                at,
                Align2::CENTER_CENTER,
                text,
                theme::scaled(theme::value(), scale),
                theme::MOTION,
            );
            return;
        }
        let pointer = ui.input(|input| input.pointer.hover_pos()).filter(|_| over_steps);
        for (direction, next) in
            [(Vec2::LEFT, current.checked_sub(1)), (Vec2::RIGHT, Some(current + 1))]
        {
            let next = next.and_then(|next| choices.get(next));
            let is_over = pointer.is_some_and(|at| (at.x - centre.x) * direction.x > 0.0);
            let color = match next {
                Some(_) if is_over => theme::TEXT,
                Some(_) => theme::dim_unless(on, theme::TEXT_WEAK),
                None => theme::TRACK,
            };
            draw_arrow(ui, below.center() + scale * 24.0 * direction, direction, color);
            if let Some((value, _)) = next.filter(|_| is_over && response.clicked()) {
                hand.change(setting, *value);
            }
        }
        painter.text(
            below.center(),
            Align2::CENTER_CENTER,
            format!("{}/{}", current + 1, choices.len()),
            theme::scaled(theme::small(), scale),
            theme::dim_unless(on, theme::TEXT_WEAK),
        );
    }

    /// `moves` is what moves it, or nothing for a knob that can't be moved.
    pub fn knob(
        &self,
        rect: Rect,
        control: Control,
        hint: &'static str,
        moves: Option<&KnobMoves>,
    ) {
        if let Some(choices) = control.setting.choices() {
            self.choice(rect, control, hint, moves, &choices);
            return;
        }
        let Self { ui, hand, on, .. } = *self;
        let Control { label, setting, origin } = control;
        let scale = scale_of(rect);
        let response = ui.interact(rect, setting.id(), Sense::click_and_drag());
        let hovered = response.hovered() || response.dragged();
        let place = response.interact_rect;
        hand.notes.note(place, hovered, Kind::Knob, label, hint, Some(setting));
        let moved = -response.drag_delta().y / DRAG_DISTANCE;
        let connects = hand.notes.connecting.get().zip(moves);
        match connects {
            Some((source, moves)) => modulation::connect(ui, hand, source, moves, &response, moved),
            None => self.turn(setting, &response, moved),
        }
        let value_rect =
            Rect::from_min_max(pos2(rect.left(), rect.bottom() - scale * VALUE_HEIGHT), rect.max);
        let over_value =
            connects.is_none() && !response.dragged() && ui.rect_contains_pointer(value_rect);
        let typing = connects.is_none()
            && self.edit_value(setting, &response, value_rect, over_value, moves);

        let value = setting.value();
        let painter = ui.painter();
        let color = theme::dim_unless(on, self.color);
        let active = response.dragged() || response.hovered() && !over_value;
        let centre = pos2(rect.center().x, rect.top() + scale * (RADIUS + 6.0));
        painter.add(arc(centre, scale * RADIUS, 0.0, 1.0, Stroke::new(scale * 4.0, theme::TRACK)));
        let from = origin.position();
        painter.add(arc(
            centre,
            scale * RADIUS,
            from.min(value),
            from.max(value),
            Stroke::new(scale * 4.0, color),
        ));
        if let Some((low, high)) = setting.moved_range(moves) {
            let stroke = Stroke::new(2.0, theme::dim_unless(on, theme::MOTION));
            painter.add(arc(centre, scale * MODULATION_RADIUS, low, high, stroke));
        }
        if let Some(moves) = moves.filter(|moves| !moves.pulls.is_empty()) {
            let now = on_circle(centre, moves.now.unwrap_or(value), scale * MODULATION_RADIUS);
            painter.circle_filled(now, 3.0, theme::dim_unless(on, theme::TEXT));
        }
        let body = scale * (RADIUS - 5.5);
        painter.circle_filled(centre + vec2(0.0, 1.5), body, theme::BACKGROUND);
        painter.circle(
            centre,
            body,
            if active { theme::TRACK } else { theme::RAISED },
            Stroke::new(1.0, theme::TRACK),
        );
        painter.line_segment(
            [on_circle(centre, value, scale * 7.0), on_circle(centre, value, body - 2.0)],
            Stroke::new(scale * 2.5, theme::dim_unless(on, theme::TEXT)),
        );

        painter.text(
            pos2(centre.x, value_rect.top() - 1.0),
            Align2::CENTER_BOTTOM,
            label,
            theme::scaled(theme::small(), scale),
            theme::dim_unless(on, theme::TEXT_WEAK),
        );
        if typing {
            return;
        }
        if over_value {
            painter.rect_filled(value_rect.shrink2(vec2(2.0, 1.0)), 4.0, theme::RAISED);
        }
        let pull = connects.and_then(|(source, moves)| moves.pull(source));
        painter.text(
            value_rect.center(),
            Align2::CENTER_CENTER,
            pull.map_or_else(|| setting.text(value), modulation::amount_text),
            theme::scaled(theme::value(), scale),
            if pull.is_some() { theme::MOTION } else { theme::dim_unless(on, theme::TEXT) },
        );
    }

    /// A flat bar with its label and value inside, dragged sideways. It needs little height. The id
    /// tells it from a knob for the same setting.
    pub fn slider(&self, id: Id, rect: Rect, control: Control, hint: &'static str) {
        let Self { ui, hand, on, .. } = *self;
        let Control { label, setting, origin } = control;
        let response = ui.interact(rect, id, Sense::click_and_drag());
        let hovered = response.hovered() || response.dragged();
        let place = response.interact_rect;
        hand.notes.note(place, hovered, Kind::Knob, label, hint, Some(setting));
        self.turn(setting, &response, response.drag_delta().x / rect.width());
        if self.edit_value(setting, &response, rect, false, None) {
            return;
        }

        let value = setting.value();
        let painter = ui.painter();
        let active = response.hovered() || response.dragged();
        painter.rect_filled(rect, 4.0, if active { theme::TRACK } else { theme::RAISED });
        let from = origin.position();
        let at = |position: f32| rect.left() + position * rect.width();
        let line = Rect::from_x_y_ranges(
            at(from.min(value))..=at(from.max(value)),
            rect.bottom() - 3.0..=rect.bottom(),
        );
        painter.rect_filled(line, 1.0, theme::dim_unless(on, self.color));
        painter.text(
            rect.center() - vec2(0.0, 1.0),
            Align2::CENTER_CENTER,
            format!("{label} {}", setting.text(value)),
            theme::small(),
            theme::dim_unless(on, theme::TEXT),
        );
    }

    /// The menu of a setting, and choosing or typing its value. Returns whether one is being typed
    /// where the value would be.
    fn edit_value(
        &self,
        setting: Setting,
        response: &Response,
        rect: Rect,
        over_value: bool,
        moves: Option<&KnobMoves>,
    ) -> bool {
        let choices = setting.choices();
        let mut start = over_value && response.clicked();
        context_menu(response, |ui| {
            self.setting_menu(ui, setting, &mut start);
            if let Some(moves) = moves {
                ui.separator();
                modulation::draw_menu(ui, self.hand, moves);
            }
        });

        if let Some(choices) = choices {
            let open = start.then_some(SetOpenCommand::Toggle);
            Popup::from_response(response).id(response.id.with("choices")).open_memory(open).show(
                |ui| {
                    ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for (value, name) in choices {
                            let chosen = setting.text(setting.value()) == name;
                            if ui.selectable_label(chosen, name).clicked() {
                                self.hand.change(setting, value);
                                ui.close();
                            }
                        }
                    });
                },
            );
            return false;
        }
        self.type_value(setting, response.id.with("typed"), rect, start)
    }

    /// What a right click on any knob or slider offers.
    fn setting_menu(&self, ui: &mut Ui, setting: Setting, start: &mut bool) {
        let choose = setting.choices().is_some();
        if ui.button(if choose { "Choose..." } else { "Type a value..." }).clicked() {
            *start = true;
            ui.close();
        }
        let reset = format!("Reset to {}", setting.text(setting.default()));
        if ui.button(reset).clicked() {
            self.hand.change(setting, setting.default());
            ui.close();
        }
    }

    fn type_value(&self, setting: Setting, id: Id, rect: Rect, start: bool) -> bool {
        let context = self.ui.ctx();
        if start {
            context.data_mut(|data| data.insert_temp(id, setting.text(setting.value())));
        }
        let Some(mut text) = context.data(|data| data.get_temp::<String>(id)) else {
            return false;
        };
        let field = id.with("field");
        let area = Area::new(id).order(Order::Foreground).fixed_pos(rect.min).constrain(false);
        let done = area.show(context, |ui| {
            let mut output = TextEdit::singleline(&mut text)
                .id(field)
                .font(theme::small())
                .align(egui::Align2::CENTER_CENTER)
                .margin(vec2(2.0, 2.0))
                .desired_width(rect.width() - 4.0)
                .show(ui);
            if start {
                let all = CCursorRange::two(CCursor::new(0), CCursor::new(text.chars().count()));
                output.state.cursor.set_char_range(Some(all));
                output.state.store(ui.ctx(), field);
                output.response.request_focus();
            }
            !start && !output.response.has_focus()
        });
        if !done.inner {
            context.data_mut(|data| data.insert_temp(id, text));
            return true;
        }
        context.data_mut(|data| data.remove::<String>(id));
        if !self.ui.input(|input| input.key_pressed(Key::Escape))
            && text != setting.text(setting.value())
            && let Some(value) = setting.parse(&text)
        {
            self.hand.change(setting, value);
        }
        false
    }

    /// `moved` is how far the pointer went since the last frame, as a share of the whole range.
    fn turn(&self, setting: Setting, response: &Response, moved: f32) {
        let Self { ui, hand, .. } = *self;
        if response.double_clicked() {
            hand.change(setting, setting.default());
        }

        // The exact drag position is kept apart from the value, which may only move in steps.
        let position = response.id.with("drag");
        if response.drag_started_by(egui::PointerButton::Primary) {
            hand.begin(setting);
            ui.data_mut(|data| data.insert_temp(position, setting.value()));
        }
        if response.dragged_by(egui::PointerButton::Primary) {
            let fine = if ui.input(|input| input.modifiers.shift) { FINE } else { 1.0 };
            let value = ui.data_mut(|data| {
                let value: &mut f32 = data.get_temp_mut_or(position, setting.value());
                *value = (*value + moved * fine).clamp(0.0, 1.0);
                *value
            });
            hand.set(setting, value);
        }
        if response.drag_stopped_by(egui::PointerButton::Primary) {
            hand.end(setting);
        }

        if response.hovered() && !response.dragged() {
            self.turn_with_wheel(setting, response.id.with("wheel"));
        }
    }

    /// One step per notch.
    pub fn turn_with_wheel(&self, setting: Setting, id: Id) {
        let notches = wheel_notches(self.ui, id);
        let fine = self.ui.input(|input| input.modifiers.shift);
        let mut value = setting.value();
        for _ in 0..notches.abs() as usize {
            value = setting.step(value, notches > 0.0, fine);
        }
        if notches != 0.0 {
            self.hand.change(setting, value);
        }
    }

    /// `moves` is what moves it, which can be changed here, or nothing if it can't be moved.
    fn toggle(&self, rect: Rect, setting: Setting, moves: Option<&KnobMoves>) -> Response {
        let response = self.ui.interact(rect, setting.id(), Sense::click());
        match self.hand.notes.connecting.get().zip(moves) {
            Some((source, moves)) => {
                modulation::connect(self.ui, self.hand, source, moves, &response, 0.0);
            }
            None if response.clicked() => {
                self.hand.change(setting, if setting.is_on() { 0.0 } else { 1.0 });
            }
            None => {}
        }
        if let Some(moves) = moves {
            if !moves.pulls.is_empty() {
                let corner = response.rect.right_top() + vec2(-1.0, 1.0);
                self.ui.painter().circle_filled(corner, 3.0, theme::MOTION);
            }
            context_menu(&response, |ui| modulation::draw_menu(ui, self.hand, moves));
        }
        response
    }

    /// An on/off light at the left of the area that switches it.
    pub fn light(&self, rect: Rect, setting: Setting, moves: Option<&KnobMoves>) -> Response {
        let response = self.toggle(rect, setting, moves);
        let centre = pos2(rect.left() + 9.0, rect.center().y);
        draw_light(self.ui, centre, self.color, setting.is_on(), response.hovered());
        response
    }

    pub fn chip(
        &self,
        rect: Rect,
        control: Control,
        hint: &'static str,
        moves: Option<&KnobMoves>,
    ) {
        let response = self.toggle(rect, control.setting, moves);
        let (place, hovered) = (response.interact_rect, response.hovered());
        let setting = Some(control.setting);
        self.hand.notes.note(place, hovered, Kind::Switch, control.label, hint, setting);
        let color = if control.setting.is_on() {
            let color = theme::dim_unless(self.on, self.color);
            self.ui.painter().rect_filled(rect, 4.0, color.gamma_multiply(0.2));
            color
        } else if response.hovered() {
            theme::TEXT
        } else {
            theme::dim_unless(self.on, theme::TEXT_WEAK)
        };
        frame_text(self.ui, rect, control.label, color);
    }
}

/// Stays open while things in it are clicked, unless they close it.
fn context_menu(response: &Response, contents: impl FnOnce(&mut Ui)) {
    let behavior = PopupCloseBehavior::CloseOnClickOutside;
    Popup::context_menu(response).close_behavior(behavior).show(contents);
}

fn frame_text(ui: &Ui, rect: Rect, text: &str, color: Color32) {
    ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, color), StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, theme::small(), color);
}

/// How wide a chip or button must be for its text.
pub fn chip_width(ui: &Ui, text: &str) -> f32 {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), theme::small(), theme::TEXT);
    galley.size().x.ceil() + 14.0
}

/// How many notches the wheel was turned up. Touchpads send fractions of a notch, which add up until
/// they make one.
pub fn wheel_notches(ui: &Ui, id: Id) -> f32 {
    let scrolled: f32 = ui.input(|input| {
        let turned = |event: &Event| match event {
            Event::MouseWheel { unit: MouseWheelUnit::Point, delta, .. } => {
                delta.y / POINTS_PER_NOTCH
            }
            Event::MouseWheel { delta, .. } => delta.y,
            _ => 0.0,
        };
        input.events.iter().map(turned).sum()
    });
    if scrolled == 0.0 {
        return 0.0;
    }
    ui.data_mut(|data| {
        let pending: &mut f32 = data.get_temp_mut_or(id, 0.0);
        *pending += scrolled;
        let notches = pending.trunc();
        *pending -= notches;
        notches
    })
}

/// A button that looks like a chip.
pub fn text_button(ui: &Ui, rect: Rect, id: Id, text: &str) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    frame_text(ui, rect, text, if response.hovered() { theme::TEXT } else { theme::TEXT_WEAK });
    response
}

/// A menu entry that says it was clicked, and closes the menu then.
pub fn menu_entry(ui: &mut Ui, text: &str) -> bool {
    let clicked = ui.add(Button::new(text)).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

pub fn draw_light(ui: &Ui, centre: Pos2, color: Color32, on: bool, hovered: bool) {
    if on {
        ui.painter().circle_filled(centre, 8.0, color.gamma_multiply(0.2));
        ui.painter().circle_filled(centre, 5.0, color);
    } else {
        let color = if hovered { theme::TEXT } else { theme::TEXT_WEAK };
        ui.painter().circle_stroke(centre, 4.5, Stroke::new(1.5, color));
    }
}

pub fn draw_cross(ui: &Ui, centre: Pos2, hovered: bool) {
    let stroke = Stroke::new(1.5, if hovered { theme::WARNING } else { theme::TEXT_WEAK });
    for side in [vec2(3.5, 3.5), vec2(3.5, -3.5)] {
        ui.painter().line_segment([centre - side, centre + side], stroke);
    }
}

/// A text that ends in dots where it has no more room.
pub fn cut_text(ui: &Ui, left_top: Pos2, width: f32, text: &str, color: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), theme::small(), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(left_top, galley, color);
}

/// A small triangle that points the way it goes.
pub fn arrow(ui: &Ui, rect: Rect, id: Id, direction: Vec2) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    let color = if response.hovered() { theme::TEXT } else { theme::TEXT_WEAK };
    draw_arrow(ui, rect.center(), direction, color);
    response
}

pub fn draw_arrow(ui: &Ui, centre: Pos2, direction: Vec2, color: Color32) {
    let side = direction.rot90();
    let points = vec![
        centre + 4.0 * direction,
        centre - 3.0 * direction + 5.0 * side,
        centre - 3.0 * direction - 5.0 * side,
    ];
    ui.painter().add(Shape::convex_polygon(points, color, Stroke::NONE));
}

fn on_circle(centre: Pos2, value: f32, radius: f32) -> Pos2 {
    centre + radius * Vec2::angled(START_ANGLE + SWEEP * value)
}

fn arc(centre: Pos2, radius: f32, from: f32, to: f32, stroke: Stroke) -> Shape {
    const SEGMENTS: usize = 48;
    let points = (0..=SEGMENTS)
        .map(|i| on_circle(centre, from + (to - from) * i as f32 / SEGMENTS as f32, radius))
        .collect();
    Shape::line(points, stroke)
}
