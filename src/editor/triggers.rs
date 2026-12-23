//! Beside a trigger's knobs: whether it is on, what it hears, and a button that takes over what was
//! just played.

use egui::{Align2, Id, Rect, Ui, vec2};
use nice_plug::prelude::{Param, ParamPtr, formatters};

use super::controls::{Hand, Setting, draw_light, text_button};
use super::theme;
use crate::dsp::triggers::Sight;
use crate::triggers::{Condition, TriggerParams};

/// Playing the same again should be enough, so the limit goes a little to the safe side of it.
const LEVEL_ROOM_DB: f32 = 2.0;
const SPEED_ROOM: f32 = 0.9;

/// Buttons, and what they set to what.
type Offers<'a> = Vec<(&'static str, Setting<'a>, f32)>;

fn offers(params: &TriggerParams, last: Option<f32>) -> Offers<'_> {
    let Some(last) = last else { return Vec::new() };
    let TriggerParams { level, speed, low, high, .. } = params;
    let to_level = |db: f32| vec![("Set to last pick", level.into(), level.preview_normalized(db))];
    let to_speed =
        |value: f32| vec![("Set to last notes", speed.into(), speed.preview_normalized(value))];
    let note = last.round() as i32;
    let (at_low, at_high) = (low.preview_normalized(note), high.preview_normalized(note));
    match params.when.value() {
        Condition::Louder => to_level(last - LEVEL_ROOM_DB),
        Condition::Softer => to_level(last + LEVEL_ROOM_DB),
        Condition::Faster => to_speed(last * SPEED_ROOM),
        Condition::Slower => to_speed(last / SPEED_ROOM),
        Condition::Above => vec![("Set to last note", low.into(), at_low)],
        Condition::Below => vec![("Set to last note", high.into(), at_high)],
        Condition::Between => {
            vec![("Set lowest", low.into(), at_low), ("Set highest", high.into(), at_high)]
        }
        Condition::Harder | Condition::Held | Condition::Silence | Condition::Song => Vec::new(),
    }
}

/// What it hears in words, how far along its bar that is, and where the limits are.
fn reading(params: &TriggerParams, now: Option<f32>) -> (String, f32, Vec<f32>) {
    let when = params.when.value();
    let limits: Vec<ParamPtr> = match when {
        Condition::Louder | Condition::Softer => vec![params.level.as_ptr()],
        Condition::Harder => vec![params.harder.as_ptr()],
        Condition::Above => vec![params.low.as_ptr()],
        Condition::Below => vec![params.high.as_ptr()],
        Condition::Between => vec![params.low.as_ptr(), params.high.as_ptr()],
        Condition::Faster | Condition::Slower => vec![params.speed.as_ptr()],
        Condition::Held | Condition::Silence => vec![params.seconds.as_ptr()],
        Condition::Song => {
            let (every, last) = (params.every.value().beats(), params.length.value().beats());
            let start = (1.0 - last / every).max(0.0) as f32;
            let beat = now.unwrap_or(0.0);
            return (format!("Beat {:.0}", beat.floor() + 1.0), beat / every as f32, vec![start]);
        }
    };
    // SAFETY: the parameters are borrowed for the whole call.
    let at = limits.iter().map(|limit| unsafe { limit.modulated_normalized_value() }).collect();
    let Some(now) = now else { return ("Play something".to_owned(), 0.0, at) };
    let text = match when {
        Condition::Louder | Condition::Softer => format!("{:.0} dB", now.max(-99.0)),
        Condition::Harder => format!("{now:+.1} dB"),
        Condition::Above | Condition::Below | Condition::Between => {
            formatters::v2s_i32_key_formatter()(now.round() as i32)
        }
        Condition::Faster | Condition::Slower => format!("{now:.1} n/s"),
        Condition::Held | Condition::Silence | Condition::Song => {
            format!("{:.1} s", now.min(99.0))
        }
    };
    // SAFETY: as above.
    (text, unsafe { limits[0].preview_normalized(now) }, at)
}

pub fn draw(ui: &Ui, hand: Hand, rect: Rect, index: usize, params: &TriggerParams, sight: Sight) {
    let rect = rect.shrink2(vec2(8.0, 0.0));
    let line = |index: usize| {
        Rect::from_min_size(rect.min + vec2(0.0, index as f32 * 26.0), vec2(rect.width(), 20.0))
    };
    let (text, now, limits) = reading(params, sight.now);
    let head = line(0);
    draw_light(ui, head.left_center() + vec2(8.0, 0.0), theme::MOTION, sight.on, false);
    let state = head.left_center() + vec2(22.0, 0.0);
    let on = if sight.on { "On" } else { "Off" };
    ui.painter().text(state, Align2::LEFT_CENTER, on, theme::small(), theme::TEXT);
    let place = head.right_center();
    ui.painter().text(place, Align2::RIGHT_CENTER, text, theme::small(), theme::TEXT);

    let bar = Rect::from_center_size(line(1).center(), vec2(rect.width(), 6.0));
    ui.painter().rect_filled(bar, 2.0, theme::TRACK);
    let size = vec2(bar.width() * now.clamp(0.0, 1.0), bar.height());
    let color = theme::dim_unless(sight.on, theme::MOTION);
    ui.painter().rect_filled(Rect::from_min_size(bar.min, size), 2.0, color);
    for limit in limits {
        let at = bar.left_center() + vec2(limit * bar.width(), 0.0);
        ui.painter().rect_filled(Rect::from_center_size(at, vec2(2.0, 14.0)), 0.0, theme::TEXT);
    }

    let offers = offers(params, sight.last);
    let width = rect.width() / offers.len().max(1) as f32;
    for (place, (label, setting, value)) in offers.into_iter().enumerate() {
        let left = line(2).min + vec2(place as f32 * width, 0.0);
        let button = Rect::from_min_size(left, vec2(width - 4.0, 20.0));
        let response = text_button(ui, button, Id::unique(("trigger", index, label)), label);
        hand.explain(&response, "Takes over what you played last.");
        if response.clicked() {
            hand.change(setting, value);
        }
    }
}
