use std::f32::consts::PI;

use egui::{
    Align2, Event, Id, MouseWheelUnit, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui,
    Vec2, pos2, vec2,
};
use nice_plug::prelude::{BoolParam, Param, ParamSetter};

use super::theme;

pub const KNOB_SIZE: Vec2 = vec2(62.0, 82.0);

const RADIUS: f32 = 19.0;
const START_ANGLE: f32 = 0.75 * PI;
const SWEEP: f32 = 1.5 * PI;
/// Pixels of vertical movement for the whole range.
const DRAG_DISTANCE: f32 = 200.0;
const FINE: f32 = 0.1;
const POINTS_PER_NOTCH: f32 = 50.0;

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

pub fn knob<P: Param>(
    ui: &Ui,
    setter: &ParamSetter,
    rect: Rect,
    label: &str,
    param: &P,
    origin: Origin,
    on: bool,
) {
    let response = ui.interact(rect, Id::unique(param.name()), Sense::click_and_drag());
    handle_input(ui, setter, param, &response, -response.drag_delta().y / DRAG_DISTANCE);

    let value = param.modulated_normalized_value();
    let painter = ui.painter();
    let centre = pos2(rect.center().x, rect.top() + RADIUS + 5.0);
    let accent = theme::dim_unless(on, theme::ACCENT);
    let body = if response.hovered() || response.dragged() { theme::TRACK } else { theme::KNOB };
    painter.circle_filled(centre, RADIUS - 4.0, body);
    painter.add(arc(centre, 0.0, 1.0, Stroke::new(3.0, theme::TRACK)));
    let from = origin.position();
    painter.add(arc(centre, from.min(value), from.max(value), Stroke::new(3.0, accent)));
    painter.line_segment(
        [on_circle(centre, value, 6.0), on_circle(centre, value, RADIUS - 5.0)],
        Stroke::new(2.0, theme::dim_unless(on, theme::TEXT)),
    );

    painter.text(
        pos2(centre.x, rect.top() + 47.0),
        Align2::CENTER_TOP,
        label,
        theme::small(),
        theme::dim_unless(on, theme::TEXT_WEAK),
    );
    painter.text(
        pos2(centre.x, rect.top() + 62.0),
        Align2::CENTER_TOP,
        param.normalized_value_to_string(value, true),
        theme::small(),
        theme::dim_unless(on, theme::TEXT),
    );
}

/// A flat bar with its label and value inside, dragged sideways. It needs little height.
pub fn slider<P: Param>(
    ui: &Ui,
    setter: &ParamSetter,
    rect: Rect,
    label: &str,
    param: &P,
    origin: Origin,
    on: bool,
) {
    let response = ui.interact(rect, Id::unique(param.name()), Sense::click_and_drag());
    handle_input(ui, setter, param, &response, response.drag_delta().x / rect.width());

    let value = param.modulated_normalized_value();
    let painter = ui.painter();
    let body = if response.hovered() || response.dragged() { theme::TRACK } else { theme::KNOB };
    painter.rect_filled(rect, 4.0, body);
    let from = origin.position();
    let line = Rect::from_x_y_ranges(
        rect.left() + from.min(value) * rect.width()..=rect.left() + from.max(value) * rect.width(),
        rect.bottom() - 3.0..=rect.bottom(),
    );
    painter.rect_filled(line, 1.0, theme::dim_unless(on, theme::ACCENT));
    painter.text(
        rect.center() - vec2(0.0, 1.0),
        Align2::CENTER_CENTER,
        format!("{label} {}", param.normalized_value_to_string(value, true)),
        theme::small(),
        theme::dim_unless(on, theme::TEXT),
    );
}

/// `moved` is how far the pointer went since the last frame, as a share of the whole range.
fn handle_input<P: Param>(
    ui: &Ui,
    setter: &ParamSetter,
    param: &P,
    response: &Response,
    moved: f32,
) {
    if response.double_clicked() {
        change(setter, param, param.default_normalized_value());
    }

    // The exact drag position is kept apart from the value, which may only move in steps.
    let position = response.id.with("drag");
    if response.drag_started() {
        setter.begin_set_parameter(param);
        ui.data_mut(|data| data.insert_temp(position, param.unmodulated_normalized_value()));
    }
    if response.dragged() {
        let fine = if ui.input(|input| input.modifiers.shift) { FINE } else { 1.0 };
        let value = ui.data_mut(|data| {
            let value: &mut f32 =
                data.get_temp_mut_or(position, param.unmodulated_normalized_value());
            *value = (*value + moved * fine).clamp(0.0, 1.0);
            *value
        });
        setter.set_parameter_normalized(param, value);
    }
    if response.drag_stopped() {
        setter.end_set_parameter(param);
    }

    if response.hovered() && !response.dragged() {
        turn_with_wheel(ui, setter, param, response.id.with("wheel"));
    }
}

/// One step per notch. Touchpads send fractions of a notch, which add up until they make one.
fn turn_with_wheel<P: Param>(ui: &Ui, setter: &ParamSetter, param: &P, id: Id) {
    let (scrolled, fine) = ui.input(|input| {
        let scrolled: f32 = input
            .events
            .iter()
            .map(|event| match event {
                Event::MouseWheel { unit: MouseWheelUnit::Point, delta, .. } => {
                    delta.y / POINTS_PER_NOTCH
                }
                Event::MouseWheel { delta, .. } => delta.y,
                _ => 0.0,
            })
            .sum();
        (scrolled, input.modifiers.shift)
    });
    if scrolled == 0.0 {
        return;
    }

    let notches = ui.data_mut(|data| {
        let pending: &mut f32 = data.get_temp_mut_or(id, 0.0);
        *pending += scrolled;
        let notches = pending.trunc();
        *pending -= notches;
        notches
    });
    let mut value = param.unmodulated_normalized_value();
    for _ in 0..notches.abs() as usize {
        value = if notches > 0.0 {
            param.next_normalized_step(value, fine)
        } else {
            param.previous_normalized_step(value, fine)
        };
    }
    if notches != 0.0 {
        change(setter, param, value);
    }
}

pub fn change<P: Param>(setter: &ParamSetter, param: &P, normalized: f32) {
    setter.begin_set_parameter(param);
    setter.set_parameter_normalized(param, normalized);
    setter.end_set_parameter(param);
}

fn on_circle(centre: Pos2, value: f32, radius: f32) -> Pos2 {
    centre + radius * Vec2::angled(START_ANGLE + SWEEP * value)
}

fn arc(centre: Pos2, from: f32, to: f32, stroke: Stroke) -> Shape {
    const SEGMENTS: usize = 48;
    let points = (0..=SEGMENTS)
        .map(|i| on_circle(centre, from + (to - from) * i as f32 / SEGMENTS as f32, RADIUS))
        .collect();
    Shape::line(points, stroke)
}

fn toggle(ui: &Ui, setter: &ParamSetter, rect: Rect, param: &BoolParam) -> Response {
    let response = ui.interact(rect, Id::unique(param.name()), Sense::click());
    if response.clicked() {
        change(setter, param, if param.value() { 0.0 } else { 1.0 });
    }
    response
}

/// A small triangle that points the way it goes.
pub fn arrow(ui: &Ui, rect: Rect, id: Id, direction: Vec2) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    let color = if response.hovered() { theme::TEXT } else { theme::TEXT_WEAK };
    let (centre, side) = (rect.center(), direction.rot90());
    let points = vec![
        centre + 4.0 * direction,
        centre - 3.0 * direction + 5.0 * side,
        centre - 3.0 * direction - 5.0 * side,
    ];
    ui.painter().add(Shape::convex_polygon(points, color, Stroke::NONE));
    response
}

/// An on/off light at the left of the area that switches it.
pub fn light(ui: &Ui, setter: &ParamSetter, rect: Rect, param: &BoolParam) -> Response {
    let response = toggle(ui, setter, rect, param);
    let light = pos2(rect.left() + 9.0, rect.center().y);
    if param.value() {
        ui.painter().circle_filled(light, 5.0, theme::ACCENT);
    } else {
        let color = if response.hovered() { theme::TEXT } else { theme::TEXT_WEAK };
        ui.painter().circle_stroke(light, 4.5, Stroke::new(1.5, color));
    }
    response
}

/// An effect's name with its on/off light. The whole area is the switch.
pub fn power_switch(ui: &Ui, setter: &ParamSetter, rect: Rect, name: &str, param: &BoolParam) {
    let response = light(ui, setter, rect, param);
    let on = param.value();
    ui.painter().text(
        pos2(rect.left() + 21.0, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        theme::heading(),
        if on || response.hovered() { theme::TEXT } else { theme::TEXT_WEAK },
    );
}

pub fn chip(ui: &Ui, setter: &ParamSetter, rect: Rect, name: &str, param: &BoolParam, on: bool) {
    let response = toggle(ui, setter, rect, param);
    let color = if param.value() {
        theme::dim_unless(on, theme::ACCENT)
    } else if response.hovered() {
        theme::TEXT
    } else {
        theme::dim_unless(on, theme::TEXT_WEAK)
    };
    ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, color), StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, name, theme::small(), color);
}
