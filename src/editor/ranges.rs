//! Which part of the sound each layer hears, one bar above the other.

use egui::{Align2, Rect, Stroke, Ui, pos2, vec2};

use super::theme;
use crate::params::{EightfoldParams, HIGHEST_HZ, LOWEST_HZ};

pub fn draw(ui: &Ui, rect: Rect, params: &EightfoldParams) {
    let rect = Rect::from_min_max(rect.min + vec2(30.0, 4.0), rect.max - vec2(0.0, 14.0));
    let painter = ui.painter();
    let x = |hz: f32| {
        rect.left() + rect.width() * (hz / LOWEST_HZ).ln() / (HIGHEST_HZ / LOWEST_HZ).ln()
    };
    for (hz, name) in [(100.0, "100"), (1_000.0, "1k"), (10_000.0, "10k")] {
        painter.vline(x(hz), rect.y_range(), Stroke::new(1.0, theme::RAISED));
        let place = pos2(x(hz), rect.bottom() + 1.0);
        painter.text(place, Align2::CENTER_TOP, name, theme::small(), theme::TEXT_WEAK);
    }
    let row = rect.height() / params.layers.len() as f32;
    for (index, layer) in params.layers.iter().enumerate() {
        let on = layer.mix.on.value();
        let middle = rect.top() + (index as f32 + 0.5) * row;
        let track = Rect::from_x_y_ranges(rect.x_range(), middle - 4.0..=middle + 4.0);
        painter.rect_filled(track, 4.0, theme::BACKGROUND);
        let range = layer.mix.range();
        let (from, to) = (range.lowest.unwrap_or(LOWEST_HZ), range.highest.unwrap_or(HIGHEST_HZ));
        // A range upside down lets nothing but a narrow band through.
        let heard = track.with_min_x(x(from.min(to))).with_max_x(x(to.max(from)));
        let color = if from < to { theme::ACCENT } else { theme::WARNING };
        painter.rect_filled(heard, 4.0, theme::dim_unless(on, color));
        painter.text(
            pos2(rect.left() - 10.0, middle),
            Align2::RIGHT_CENTER,
            (index + 1).to_string(),
            theme::small(),
            theme::dim_unless(on, theme::TEXT),
        );
    }
}
