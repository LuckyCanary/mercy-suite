//! Sets the input gain by playing: it listens for the loudest picking and shows the gain that
//! would bring it to a good level, which only applies once accepted.

use std::sync::atomic::Ordering;

use egui::{Align2, Id, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use nice_plug::prelude::{FloatParam, Param};

use super::controls::{Hand, Kind};
use super::meters::Meters;
use super::theme;
use crate::dsp::gain_to_db;
use crate::params::AutoLevelParams;

/// Where the loudest picking should peak: hot enough for drives and amps, with room for harder
/// playing than while listening.
const TARGET_DB: f32 = -12.0;
/// Anything quieter is the noise of an instrument nobody plays.
const QUIETEST_DB: f32 = -70.0;

/// The gain that brings a peak to the target, as far as the knob goes.
fn gain_for(peak_db: f32, param: &FloatParam) -> Option<f32> {
    let wanted = param.preview_normalized(TARGET_DB - peak_db);
    (peak_db > QUIETEST_DB).then(|| param.preview_plain(wanted))
}

pub fn draw(ui: &Ui, hand: Hand, rect: Rect, meters: &Meters, gain: &FloatParam) {
    let line = |index: usize| {
        Rect::from_min_size(rect.min + vec2(0.0, index as f32 * 22.0), vec2(rect.width(), 18.0))
    };
    let text = |index: usize, text: String, color| {
        let at = line(index).center();
        ui.painter().text(at, Align2::CENTER_CENTER, text, theme::small(), color);
    };
    if !meters.is_listening() {
        text(0, "Too quiet or too loud?".to_owned(), theme::TEXT_WEAK);
        if button(ui, hand, line(1), "Set gain by playing", true) {
            meters.listen(true);
        }
        return;
    }

    let peak_db = gain_to_db(meters.loudest());
    let found = gain_for(peak_db, gain);
    match found {
        Some(found) => {
            text(0, format!("Loudest {peak_db:.1} dB"), theme::TEXT_WEAK);
            text(1, format!("Gain {found:+.1} dB"), theme::TEXT);
        }
        None => text(0, "Play as hard as you ever do".to_owned(), theme::TEXT),
    }
    let (left, right) = line(2).split_left_right_at_fraction(0.5);
    if button(ui, hand, left.with_max_x(left.right() - 3.0), "Apply", found.is_some())
        && let Some(found) = found
    {
        hand.change(gain.into(), gain.preview_normalized(found));
        meters.listen(false);
    }
    if button(ui, hand, right.with_min_x(right.left() + 3.0), "Cancel", true) {
        meters.listen(false);
    }
}

/// What the automatic level does right now.
pub fn draw_found(ui: &Ui, rect: Rect, params: &AutoLevelParams) {
    let is_on = params.on.value();
    let found = &params.found;
    let lines = [
        (0.2, if params.lock.value() { "Locked" } else { "Now" }.to_owned(), theme::TEXT_WEAK),
        (0.45, format!("Input {:+.1} dB", found.input_db.load(Ordering::Relaxed)), theme::TEXT),
        (0.7, format!("Sound {:+.1} dB", found.output_db.load(Ordering::Relaxed)), theme::TEXT),
    ];
    for (height, text, color) in lines {
        let at = pos2(rect.center().x, rect.top() + height * rect.height());
        let color = theme::dim_unless(is_on, color);
        ui.painter().text(at, Align2::CENTER_CENTER, text, theme::value(), color);
    }
}

fn button(ui: &Ui, hand: Hand, rect: Rect, label: &'static str, ready: bool) -> bool {
    let sense = if ready { Sense::click() } else { Sense::hover() };
    let response = ui.interact(rect, Id::unique(("input level", label)), sense);
    let hint = match label {
        "Apply" => "Takes over the gain that was found.",
        "Cancel" => "Stops listening and leaves the gain as it was.",
        _ => "Listens to you play and finds the right input gain.",
    };
    hand.notes.point(&response, Kind::Button, label, hint);
    let color = match (ready, response.hovered()) {
        (true, true) => theme::TEXT,
        (true, false) => theme::ACCENT,
        (false, _) => theme::TEXT_WEAK,
    };
    ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, color), StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, theme::small(), color);
    response.clicked()
}
