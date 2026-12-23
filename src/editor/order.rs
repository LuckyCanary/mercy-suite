use egui::{Align2, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use nice_plug::prelude::{Param, ParamSetter};

use super::{CARD_HEIGHT, GAP, ROW_WIDTH, theme};
use crate::dsp::{Order, Stage};
use crate::params::{LayerParams, LimiterParams, stage_name};

const COLUMNS: usize = 7;
const TILE: Vec2 = vec2((ROW_WIDTH - (COLUMNS - 1) as f32 * GAP) / COLUMNS as f32, CARD_HEIGHT);

/// Where the tile at `index` goes, row by row.
fn tile(top_left: Pos2, index: usize) -> Rect {
    let cell = vec2((index % COLUMNS) as f32, (index / COLUMNS) as f32);
    Rect::from_min_size(top_left + cell * (TILE + Vec2::splat(GAP)), TILE)
}

/// Every effect as a tile, in the order the sound runs through them. Dragging a tile moves the
/// effect, and clicking it switches it.
pub fn draw(
    ui: &Ui,
    setter: &ParamSetter,
    params: &LayerParams,
    limiter: &LimiterParams,
    top_left: Pos2,
) {
    let saved = params.order();
    let mut shown = saved;
    let mut dragged = None;
    for (index, stage) in saved.into_iter().enumerate() {
        let rect = tile(top_left, index);
        let response =
            ui.interact(rect, Id::unique(("order", stage_name(stage))), Sense::click_and_drag());
        if response.clicked() {
            let switch = params.switch(stage);
            setter.begin_set_parameter(switch);
            setter.set_parameter(switch, !switch.value());
            setter.end_set_parameter(switch);
        }
        // The tile follows the pointer by its middle, and the others make room.
        if let Some(pointer) = response.interact_pointer_pos()
            && (response.dragged() || response.drag_stopped())
        {
            move_to(&mut shown, index, nearest(top_left, pointer));
            if response.drag_stopped() {
                save(setter, params, &shown);
            } else {
                dragged = Some((stage, pointer));
            }
        }
    }

    for (index, stage) in shown.into_iter().enumerate() {
        let rect = tile(top_left, index);
        if dragged.is_some_and(|(held, _)| held == stage) {
            let outline = Stroke::new(1.0, theme::ACCENT);
            ui.painter().rect_stroke(rect, 6.0, outline, StrokeKind::Inside);
        } else {
            let hovered = dragged.is_none() && ui.rect_contains_pointer(rect);
            paint(ui, rect, Some(index), stage_name(stage), params.switch(stage).value(), hovered);
        }
    }
    let last = tile(top_left, shown.len());
    paint(ui, last, None, "Limiter", limiter.on.value(), false);
    ui.painter().text(
        last.center() + vec2(0.0, 24.0),
        Align2::CENTER_CENTER,
        "after all layers",
        theme::small(),
        theme::TEXT_WEAK,
    );

    let reset = tile(top_left, shown.len() + 1);
    let hint = pos2(reset.left() + 8.0, reset.top() + 20.0);
    ui.painter().text(
        hint,
        Align2::LEFT_CENTER,
        "Drag an effect to move it, click it to switch it on or off.",
        theme::small(),
        theme::TEXT_WEAK,
    );
    if saved != Stage::ALL {
        let button = Rect::from_min_size(hint + vec2(0.0, 18.0), vec2(120.0, 24.0));
        let response = ui.interact(button, Id::unique("default order"), Sense::click());
        if response.clicked() {
            save(setter, params, &Stage::ALL);
        }
        let color = if response.hovered() { theme::TEXT } else { theme::TEXT_WEAK };
        ui.painter().rect_stroke(button, 4.0, Stroke::new(1.0, color), StrokeKind::Inside);
        ui.painter().text(
            button.center(),
            Align2::CENTER_CENTER,
            "Default order",
            theme::small(),
            color,
        );
    }

    if let Some((stage, pointer)) = dragged {
        let rect = Rect::from_center_size(pointer, TILE);
        paint(ui, rect, None, stage_name(stage), params.switch(stage).value(), true);
    }
}

fn paint(ui: &Ui, rect: Rect, place: Option<usize>, name: &str, on: bool, raised: bool) {
    ui.painter().rect_filled(rect, 6.0, if raised { theme::KNOB } else { theme::CARD });
    if let Some(place) = place {
        ui.painter().text(
            rect.min + vec2(10.0, 8.0),
            Align2::LEFT_TOP,
            place + 1,
            theme::small(),
            theme::TEXT_WEAK,
        );
    }
    let light = rect.center() - vec2(0.0, 18.0);
    if on {
        ui.painter().circle_filled(light, 5.0, theme::ACCENT);
    } else {
        ui.painter().circle_stroke(light, 4.5, Stroke::new(1.5, theme::TEXT_WEAK));
    }
    ui.painter().text(
        rect.center() + vec2(0.0, 4.0),
        Align2::CENTER_CENTER,
        name,
        theme::heading(),
        if on { theme::TEXT } else { theme::TEXT_WEAK },
    );
}

/// The place whose tile is closest to the pointer.
fn nearest(top_left: Pos2, pointer: Pos2) -> usize {
    let distance = |index: &usize| tile(top_left, *index).center().distance_sq(pointer);
    (0..Stage::ALL.len()).min_by(|a, b| distance(a).total_cmp(&distance(b))).unwrap_or(0)
}

fn move_to(order: &mut Order, from: usize, to: usize) {
    if from < to {
        order[from..=to].rotate_left(1);
    } else {
        order[to..=from].rotate_right(1);
    }
}

fn save(setter: &ParamSetter, params: &LayerParams, order: &Order) {
    for (index, stage) in order.iter().enumerate() {
        let place = params.places.of(*stage);
        if place.unmodulated_plain_value() != index as i32 {
            setter.begin_set_parameter(place);
            setter.set_parameter(place, index as i32);
            setter.end_set_parameter(place);
        }
    }
}
