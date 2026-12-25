//! What the compressor makes of each level, with its threshold and ratio to drag, and where the
//! sound is on it now.

use egui::{
    Align2, Id, PointerButton, Pos2, Rect, Response, Sense, Shape, Stroke, Vec2, pos2, vec2,
};
use nice_plug::prelude::{FloatParam, Param};

use super::controls::{Kind, Panel, Setting};
use super::theme;
use crate::params::CompressorParams;

const LOWEST_DB: f32 = -60.0;
const RADIUS: f32 = 6.0;
/// The part around a point that takes hold of it.
const GRIP: f32 = 20.0;
const PICTURE_HINT: &str = "How loud each level comes out, from soft on the left to loud on the \
                            right. Along the thin line nothing changes.";
const THRESHOLD_HINT: &str =
    "Sound louder than this is turned down. Drag it sideways, double-click it to reset.";
const RATIO_HINT: &str = "How much of the loudest sound is left. Drag it down for a higher ratio, double-click it to \
     reset.";

fn x_of(rect: Rect, db: f32) -> f32 {
    rect.right() - rect.width() * db / LOWEST_DB
}

fn y_of(rect: Rect, db: f32) -> f32 {
    rect.top() + rect.height() * db / LOWEST_DB
}

pub fn draw(panel: &Panel, rect: Rect, params: &CompressorParams, reduction_db: f32) {
    let Panel { ui, on, .. } = *panel;
    let side = rect.width().min(rect.height() * 1.6);
    let rect =
        Rect::from_min_size(rect.min + vec2(rect.width() - side, 0.0), vec2(side, rect.height()));
    let painter = ui.painter().with_clip_rect(rect.expand(RADIUS + 1.0));
    painter.rect_filled(rect, 4.0, theme::BACKGROUND);
    let grid = Stroke::new(1.0, theme::RAISED);
    for db in [-48.0, -36.0, -24.0, -12.0] {
        painter.vline(x_of(rect, db), rect.y_range(), grid);
        painter.hline(rect.x_range(), y_of(rect, db), grid);
    }
    let untouched = [rect.left_bottom(), rect.right_top()];
    painter.line_segment(untouched, Stroke::new(1.0, theme::TRACK));

    let behind = ui.interact(rect, Id::unique("compressor picture"), Sense::hover());
    panel.hand.notes.point(&behind, Kind::Picture, "Curve", PICTURE_HINT);

    // Before the makeup, which moves all of it up alike.
    let output = |db: f32| db - params.wanted_reduction(db);
    let threshold = params.threshold.unmodulated_plain_value();
    let points = [
        pos2(x_of(rect, threshold), y_of(rect, output(threshold))),
        pos2(rect.right(), y_of(rect, output(0.0))),
    ];
    let held = [
        hold(panel, points[0], "Threshold point", THRESHOLD_HINT, &params.threshold, |at| {
            (rect.right() - at.x) / rect.width() * LOWEST_DB
        }),
        hold(panel, points[1], "Ratio point", RATIO_HINT, &params.ratio, |at| {
            let left = (at.y - rect.top()) / rect.height() * LOWEST_DB - threshold;
            if left <= 0.0 { f32::MAX } else { -threshold / left }
        }),
    ];

    let color = theme::dim_unless(on, panel.color);
    let line = (0..=rect.width() as usize).map(|step| {
        let x = rect.left() + step as f32;
        let db = (rect.right() - x) / rect.width() * LOWEST_DB;
        pos2(x, y_of(rect, output(db)))
    });
    painter.add(Shape::line(line.collect(), Stroke::new(2.0, color)));

    // The level that is turned down by as much as the sound is now.
    if on && reduction_db > 0.1 {
        let steps = (0..=240).map(|step| LOWEST_DB * (1.0 - step as f32 / 240.0));
        let level = steps.into_iter().find(|db| params.wanted_reduction(*db) >= reduction_db);
        let level = level.unwrap_or(0.0);
        let place = pos2(x_of(rect, level), y_of(rect, output(level)));
        painter.vline(place.x, y_of(rect, level)..=place.y, Stroke::new(3.0, theme::WARNING));
        painter.circle_filled(place, 4.0, theme::TEXT);
    }
    for ((place, is_held), param) in points.iter().zip(held).zip([&params.threshold, &params.ratio])
    {
        let fill = if is_held { theme::TEXT } else { theme::RAISED };
        painter.circle(*place, RADIUS, fill, Stroke::new(2.0, color));
        if is_held {
            let setting = Setting::from(param);
            let text = setting.text(setting.value());
            let at = rect.left_top() + vec2(6.0, 4.0);
            painter.text(at, Align2::LEFT_TOP, text, theme::small(), theme::TEXT);
        }
    }
}

/// Lets the pointer move a point, and returns whether it is on it.
pub fn hold(
    panel: &Panel,
    place: Pos2,
    name: &'static str,
    hint: &'static str,
    param: &FloatParam,
    value_at: impl Fn(Pos2) -> f32,
) -> bool {
    let Panel { ui, hand, .. } = *panel;
    let setting = Setting::from(param);
    // Knobs are connected to sources, points aren't.
    let connects = hand.notes.connecting.get().is_some();
    let sense = if connects { Sense::hover() } else { Sense::click_and_drag() };
    let id: Id = setting.id().with("point");
    let grip = Rect::from_center_size(place, Vec2::splat(GRIP));
    let response: Response = ui.interact(grip, id, sense);
    hand.notes.point(&response, Kind::Button, name, hint);
    if connects {
        return false;
    }
    if response.double_clicked() {
        hand.change(setting, setting.default());
    }
    if response.drag_started_by(PointerButton::Primary) {
        hand.begin(setting);
    }
    if response.dragged_by(PointerButton::Primary)
        && let Some(at) = response.interact_pointer_pos()
    {
        hand.set(setting, param.preview_normalized(value_at(at)));
    }
    if response.drag_stopped_by(PointerButton::Primary) {
        hand.end(setting);
    }
    response.hovered() || response.dragged()
}
