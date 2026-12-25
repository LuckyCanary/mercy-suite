//! The level the gate hears, with the levels it opens and closes at to drag.

use egui::{Align2, Id, Rect, Sense, Stroke, pos2, vec2};
use nice_plug::prelude::Param;

use super::controls::{Kind, Panel};
use super::squeeze::hold;
use super::theme;
use crate::params::GateParams;

const LOWEST_DB: f32 = -80.0;
const PICTURE_HINT: &str = "The bar is how loud what the gate listens to is, while the gate is on. Set \
                            the threshold between your noise and your softest notes.";
const OPEN_HINT: &str = "The gate opens above this. Drag it sideways, double-click it to reset.";
const CLOSE_HINT: &str =
    "The gate closes below this. Drag it left to let notes ring longer, double-click it to reset.";

pub fn draw(panel: &Panel, rect: Rect, params: &GateParams, heard_db: f32, reduction_db: f32) {
    let Panel { ui, hand, on, .. } = *panel;
    let rect = Rect::from_min_max(rect.min + vec2(8.0, 0.0), rect.max);
    let behind = ui.interact(rect, Id::unique("gate picture"), Sense::hover());
    hand.notes.point(&behind, Kind::Picture, "Gate level", PICTURE_HINT);
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, theme::BACKGROUND);
    let inside = rect.shrink2(vec2(12.0, 0.0));
    let x = |db: f32| inside.right() - inside.width() * (db / LOWEST_DB).clamp(0.0, 1.0);
    for db in [-60.0, -40.0, -20.0] {
        painter.vline(x(db), rect.y_range(), Stroke::new(1.0, theme::RAISED));
        let place = pos2(x(db), rect.bottom() - 2.0);
        let text = format!("{db:.0} dB");
        painter.text(place, Align2::CENTER_BOTTOM, text, theme::small(), theme::TEXT_WEAK);
    }

    let color = theme::dim_unless(on, panel.color);
    let track = Rect::from_center_size(inside.center(), vec2(inside.width(), 14.0));
    painter.rect_filled(track, 3.0, theme::CARD);
    let is_open = reduction_db < 0.1;
    if on && heard_db > LOWEST_DB {
        let level = if is_open { color } else { theme::WARNING };
        painter.rect_filled(track.with_max_x(x(heard_db)), 3.0, level);
    }

    let threshold = params.threshold.unmodulated_plain_value();
    let close = threshold - params.close.unmodulated_plain_value();
    let db_at = |x: f32| (inside.right() - x) / inside.width() * LOWEST_DB;
    // The upper half opens and the lower one closes, so they can't cover each other.
    let marks = [
        (
            threshold,
            "Opens",
            -1.0,
            hold(
                panel,
                pos2(x(threshold), track.top() - 10.0),
                "Opens at",
                OPEN_HINT,
                &params.threshold,
                |at| db_at(at.x),
            ),
        ),
        (
            close,
            "Closes",
            1.0,
            hold(
                panel,
                pos2(x(close), track.bottom() + 10.0),
                "Closes at",
                CLOSE_HINT,
                &params.close,
                |at| threshold - db_at(at.x),
            ),
        ),
    ];
    for (db, name, side, is_held) in marks {
        let edge = if side < 0.0 { track.top() } else { track.bottom() };
        let line = [pos2(x(db), track.center().y), pos2(x(db), edge + side * 10.0)];
        painter.line_segment(line, Stroke::new(2.0, color));
        let fill = if is_held { theme::TEXT } else { theme::RAISED };
        painter.circle(line[1], 6.0, fill, Stroke::new(2.0, color));
        let text = if is_held { format!("{name} at {db:.1} dB") } else { name.to_owned() };
        let galley = painter.layout_no_wrap(text, theme::small(), theme::TEXT);
        let half = galley.size().x / 2.0;
        let left = line[1].x.clamp(rect.left() + half + 4.0, rect.right() - half - 4.0) - half;
        let top = line[1].y + side * 18.0 - galley.size().y / 2.0;
        painter.galley(pos2(left, top), galley, theme::TEXT);
    }
}
