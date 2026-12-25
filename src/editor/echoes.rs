//! When each echo of the delay comes, how loud it is and on which side.

use egui::{Align2, Color32, Id, Rect, Sense, Stroke, pos2, vec2};

use super::controls::{Kind, Panel};
use super::theme;
use crate::dsp::{gain_to_db, mix_gains};
use crate::params::DelayParams;

const HINT: &str = "The grey bar is what you play, the others its echoes, by how loud they are. With \
                    Ping-pong they go up on the left side and down on the right.";
/// What is as good as silent, and drawn no more.
const FLOOR_DB: f32 = -42.0;
/// How much time there is to see: two bars, or as many seconds.
const BEATS: f32 = 8.0;
const SECONDS: f32 = 3.0;
/// The shortest delays repeat more often than anyone could tell apart.
const MOST: usize = 256;

#[derive(Debug, PartialEq)]
struct Echo {
    /// In beats or seconds.
    at: f32,
    gain: f32,
    /// Whether it sounds on the left and on the right.
    sides: [bool; 2],
    is_second: bool,
}

/// The echoes of one note until they are silent or out of sight.
fn echoes(params: &DelayParams, every: f32, until: f32) -> Vec<Echo> {
    let (_, wet) = mix_gains(params.mix.value());
    let feedback = params.feedback.value();
    let heads = [(1.0, 1.0), (params.second_place.value(), params.second_head.value())];
    let mut echoes = Vec::new();
    let mut gain = wet;
    for round in 0..MOST {
        let on_left = round.is_multiple_of(2);
        let sides = if params.ping_pong.value() { [on_left, !on_left] } else { [true; 2] };
        for (index, (place, level)) in heads.into_iter().enumerate() {
            let at = (round as f32 + place) * every;
            if at <= until && gain_to_db(gain * level) > FLOOR_DB {
                echoes.push(Echo { at, gain: gain * level, sides, is_second: index == 1 });
            }
        }
        gain *= feedback;
    }
    echoes
}

pub fn draw(panel: &Panel, rect: Rect, params: &DelayParams) {
    let Panel { ui, hand, on, .. } = *panel;
    let rect = Rect::from_min_max(rect.min + vec2(8.0, 0.0), rect.max);
    let behind = ui.interact(rect, Id::unique("echoes"), Sense::hover());
    hand.notes.point(&behind, Kind::Picture, "Echoes", HINT);
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 4.0, theme::BACKGROUND);

    let is_synced = params.sync.value();
    let (every, until, unit) = match is_synced {
        // At 60 beats a minute a beat is a second.
        true => (params.division.value().seconds(60.0), BEATS, 4.0),
        false => (params.time.value() / 1_000.0, SECONDS, 1.0),
    };
    let inside = rect.shrink2(vec2(8.0, 14.0));
    let x = |at: f32| inside.left() + at / until * inside.width();
    let lines = if is_synced { BEATS as usize } else { 2 * SECONDS as usize };
    for index in 0..=lines {
        let at = index as f32 * until / lines as f32;
        let is_strong = (at / unit).fract() == 0.0;
        let color = if is_strong { theme::TRACK } else { theme::RAISED };
        painter.vline(x(at), rect.y_range(), Stroke::new(1.0, color));
        if is_strong && at < until {
            let text =
                if is_synced { format!("Bar {}", 1 + index / 4) } else { format!("{at:.0} s") };
            let place = pos2(x(at) + 3.0, rect.bottom() - 2.0);
            painter.text(place, Align2::LEFT_BOTTOM, text, theme::small(), theme::TEXT_WEAK);
        }
    }

    let half = inside.height() / 2.0;
    let bar = |at: f32, gain: f32, sides: [bool; 2], color: Color32| {
        let height = half * (1.0 - gain_to_db(gain) / FLOOR_DB).clamp(0.0, 1.0);
        let [up, down] = sides.map(|on| if on { height } else { 0.0 });
        let middle = inside.center().y;
        let from = pos2(x(at) - 1.5, middle - up);
        painter.rect_filled(Rect::from_min_max(from, pos2(x(at) + 1.5, middle + down)), 1.5, color);
    };
    painter.hline(rect.x_range(), inside.center().y, Stroke::new(1.0, theme::TRACK));
    let (dry, _) = mix_gains(params.mix.value());
    bar(0.0, dry, [true; 2], theme::TEXT_WEAK);
    let color = theme::dim_unless(on, panel.color);
    for echo in echoes(params, every, until) {
        let color = if echo.is_second { color.gamma_multiply(0.5) } else { color };
        bar(echo.at, echo.gain, echo.sides, color);
    }
}

#[cfg(test)]
mod tests {
    use nice_plug::prelude::Param;

    use super::*;
    use crate::params::EightfoldParams;

    #[test]
    fn echoes_are_drawn_where_the_delay_plays_them() {
        let all = EightfoldParams::default();
        let params = &all.layers[0].delay;
        let set = |param: &nice_plug::prelude::FloatParam, value: f32| {
            // SAFETY: the parameters are alive and used on one thread.
            unsafe {
                param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value))
            };
        };
        set(&params.mix, 1.0);
        set(&params.feedback, 0.5);
        set(&params.second_head, 0.5);
        set(&params.second_place, 0.75);
        // SAFETY: as above.
        unsafe { params.ping_pong.as_ptr()._internal_set_normalized_value(1.0) };
        let drawn = echoes(params, 0.5, 1.0);
        let found: Vec<_> = drawn.iter().map(|echo| (echo.at, echo.sides)).collect();
        let (left, right) = ([true, false], [false, true]);
        assert_eq!(found, [(0.5, left), (0.375, left), (1.0, right), (0.875, right)]);
        assert!((drawn[2].gain / drawn[0].gain - 0.5).abs() < 0.01);
        assert!((drawn[1].gain / drawn[0].gain - 0.5).abs() < 0.01);
        // Half as loud each time, it is silent after seven.
        set(&params.second_head, 0.0);
        assert_eq!(echoes(params, 0.01, 1.0).len(), 7);
        set(&params.mix, 0.0);
        assert!(echoes(params, 0.5, 1.0).is_empty());
    }
}
