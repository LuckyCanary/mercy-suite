//! Beside a trigger's knobs: whether it is on, what it hears, and a button that takes over what was
//! just played.

use std::cell::Cell;

use egui::{Align2, Id, Pos2, Rect, Ui, vec2};
use nice_plug::prelude::{Param, ParamPtr, formatters};

use super::controls::{Hand, Kind, Setting, draw_light, text_button};
use super::{ROW_WIDTH, theme};
use crate::dsp::modulation::Source;
use crate::dsp::triggers::{Sight, TRIGGERS};
use crate::modulation::source_name;
use crate::triggers::{Condition, TriggerParams};

/// Playing the same again should be enough, so the limit goes a little to the safe side of it.
const LEVEL_ROOM_DB: f32 = 2.0;
const SPEED_ROOM: f32 = 0.9;

/// How far from the right end of the card the choice ends, clear of what stands there.
const CHOICE_END: f32 = 190.0;
const CHOICE_WIDTH: f32 = 70.0;

/// In the head of the card that starts at `card`: the list of what moves what, or one of the
/// triggers. Those in use have a dot.
pub fn draw_choice(
    ui: &Ui,
    hand: Hand,
    card: Pos2,
    shown: &Cell<Option<usize>>,
    used: [bool; TRIGGERS],
) {
    let start = card + vec2(ROW_WIDTH - CHOICE_END - (TRIGGERS + 1) as f32 * CHOICE_WIDTH, 7.0);
    for place in 0..=TRIGGERS {
        let trigger = place.checked_sub(1);
        let left = start + vec2(place as f32 * CHOICE_WIDTH, 0.0);
        let rect = Rect::from_min_size(left, vec2(CHOICE_WIDTH - 6.0, 20.0));
        let (name, hint) = match trigger {
            None => ("List", "Everything that moves a knob or switches an effect."),
            Some(index) => {
                let source = Source::ALL[Source::Trigger1 as usize + index];
                (source_name(source), "Switches effects by how and what you play.")
            }
        };
        if shown.get() == trigger {
            ui.painter().rect_filled(rect, theme::CORNER, theme::RAISED);
        }
        let response = text_button(ui, rect, Id::unique(("motion shows", place)), name);
        hand.notes.point(&response, Kind::Button, name, hint);
        if shown.get() == trigger {
            let line = Rect::from_min_max(
                rect.left_bottom() + vec2(6.0, 1.0),
                rect.right_bottom() + vec2(-6.0, 3.0),
            );
            ui.painter().rect_filled(line, 1.0, theme::MOTION);
        }
        if trigger.is_some_and(|index| used[index]) {
            let dot = rect.right_top() + vec2(-5.0, 5.0);
            ui.painter().circle_filled(dot, 2.0, theme::MOTION);
        }
        if response.clicked() {
            shown.set(trigger);
        }
    }
}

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
