//! An octave of piano keys, to choose the notes that autotune moves to.

use egui::{Align2, Id, Pos2, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use nice_plug::prelude::Param;

use super::controls::{Kind, Panel};
use super::theme;
use crate::params::AutotuneParams;

const HINT: &str = "The notes it moves to are lit. Click one to leave it out of the scale, or to put \
                    it back.";
const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
const WHITE: [usize; 7] = [0, 2, 4, 5, 7, 9, 11];
/// The black keys, with how many white ones lie to their left.
const BLACK: [(usize, f32); 5] = [(1, 1.0), (3, 2.0), (6, 4.0), (8, 5.0), (10, 6.0)];

/// The keys as they lie over each other, white ones first.
fn keys(rect: Rect) -> impl DoubleEndedIterator<Item = (usize, Rect)> {
    let width = rect.width() / WHITE.len() as f32;
    let white = WHITE.into_iter().enumerate().map(move |(index, note)| {
        let left = rect.left() + index as f32 * width;
        (note, Rect::from_min_size(pos2(left, rect.top()), vec2(width - 2.0, rect.height())))
    });
    let black = BLACK.into_iter().map(move |(note, before)| {
        let size = vec2(0.64 * width, 0.6 * rect.height());
        let left = rect.left() + before * width - 1.0 - size.x / 2.0;
        (note, Rect::from_min_size(pos2(left, rect.top()), size))
    });
    white.chain(black)
}

pub fn draw(panel: &Panel, rect: Rect, params: &AutotuneParams) {
    let Panel { ui, hand, on, .. } = *panel;
    let rect = Rect::from_min_max(rect.min + vec2(8.0, 0.0), rect.max);
    let response = ui.interact(rect, Id::unique("autotune keys"), Sense::click());
    hand.notes.point(&response, Kind::Button, "Keys", HINT);
    // Knobs are connected to sources, keys aren't.
    let is_free = hand.notes.connecting.get().is_none();
    let at = |pos: Pos2| keys(rect).rev().find(|(_, key)| key.contains(pos)).map(|(note, _)| note);
    let under = response.hover_pos().filter(|_| is_free).and_then(at);

    let (scale, left_out) = (params.scale_notes(), params.left_out.value());
    if let Some(note) = under.filter(|_| response.clicked())
        && scale & (1 << note) != 0
    {
        let left_out = &params.left_out;
        let notes = left_out.unmodulated_plain_value() ^ (1 << note);
        hand.change(left_out.into(), left_out.preview_normalized(notes));
    }
    let color = theme::dim_unless(on, panel.color);
    for (note, key) in keys(rect) {
        let is_black = NAMES[note].len() > 1;
        let is_in = scale & (1 << note) != 0;
        let is_lit = is_in && left_out & (1 << note) == 0;
        let body = match (is_lit, is_black) {
            (true, _) => color.gamma_multiply(if is_black { 0.8 } else { 0.55 }),
            (false, true) => theme::BACKGROUND,
            (false, false) => theme::RAISED,
        };
        let painter = ui.painter();
        // Lit ones let what is below shine through otherwise.
        painter.rect_filled(key, 3.0, theme::CARD);
        painter.rect_filled(key, 3.0, body);
        let edge = if is_in && under == Some(note) { theme::TEXT } else { theme::CARD };
        painter.rect_stroke(key, 3.0, Stroke::new(1.0, edge), StrokeKind::Inside);
        let text = match (is_lit, is_in) {
            (true, _) => theme::TEXT,
            (false, true) => theme::TEXT_WEAK,
            (false, false) => theme::TRACK,
        };
        let place = key.center_bottom() - vec2(0.0, 5.0);
        painter.text(place, Align2::CENTER_BOTTOM, NAMES[note], theme::small(), text);
    }
}
