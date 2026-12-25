//! What the EQ does to each frequency, with a point to drag for each of its bands.

use egui::{Align2, Id, PointerButton, Pos2, Rect, Sense, Shape, Stroke, Vec2, pos2};
use nice_plug::prelude::{FloatParam, Param};

use super::controls::{FINE, Kind, Panel, Setting};
use super::spectrum::Spectrum;
use super::theme;
use crate::params::{EqParams, HIGHEST_HZ, LOWEST_HZ};

/// From the middle to the edges. A little more than a band can do, so its point stays inside.
const RANGE_DB: f32 = 18.0;
/// Only the last octave looks different at other rates.
const SAMPLE_RATE: f32 = 48_000.0;
const RADIUS: f32 = 6.0;
/// The part around a point that takes hold of it.
const GRIP: f32 = 18.0;
const POINT_HINT: &str = "Drag it to move the band, with Shift for fine steps. The mouse wheel \
                          changes its slope or width, a double-click levels it.";

const SPECTRUM_HINT: &str = "What this EQ does to lows and highs. The grey shape behind it is the \
                             sound that leaves the plugin.";

struct Point<'a> {
    name: &'static str,
    frequency: &'a FloatParam,
    /// A cut has none.
    gain: Option<&'a FloatParam>,
    /// The slope or the Q. A shelf has neither.
    width: Option<Setting<'a>>,
}

fn points(p: &EqParams) -> [Point<'_>; 6] {
    let point = |name, frequency, gain, width| Point { name, frequency, gain, width };
    [
        point("Low cut", &p.low_cut, None, Some((&p.low_slope).into())),
        point("High cut", &p.high_cut, None, Some((&p.high_slope).into())),
        point("Low", &p.low_frequency, Some(&p.low), None),
        point("High", &p.high_frequency, Some(&p.high), None),
        point("Mid", &p.mid_frequency, Some(&p.mid), Some((&p.mid_q).into())),
        point(
            "Mid 2",
            &p.second_mid_frequency,
            Some(&p.second_mid),
            Some((&p.second_mid_q).into()),
        ),
    ]
}

fn x_of(rect: Rect, hz: f32) -> f32 {
    rect.left() + rect.width() * (hz / LOWEST_HZ).ln() / (HIGHEST_HZ / LOWEST_HZ).ln()
}

fn hz_at(rect: Rect, x: f32) -> f32 {
    LOWEST_HZ * (HIGHEST_HZ / LOWEST_HZ).powf((x - rect.left()) / rect.width())
}

fn y_of(rect: Rect, db: f32) -> f32 {
    rect.center().y - db / RANGE_DB * rect.height() / 2.0
}

fn db_at(rect: Rect, y: f32) -> f32 {
    (rect.center().y - y) / (rect.height() / 2.0) * RANGE_DB
}

pub fn draw(panel: &Panel, rect: Rect, params: &EqParams, spectrum: &Spectrum) {
    let Panel { ui, on, .. } = *panel;
    let rect = rect.with_min_x(rect.left() + 8.0);
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 4.0, theme::BACKGROUND);
    let grid = Stroke::new(1.0, theme::RAISED);
    for (hz, name) in [(100.0, "100"), (1_000.0, "1k"), (10_000.0, "10k")] {
        let x = x_of(rect, hz);
        painter.vline(x, rect.y_range(), grid);
        let place = pos2(x + 3.0, rect.bottom() - 2.0);
        painter.text(place, Align2::LEFT_BOTTOM, name, theme::small(), theme::TEXT_WEAK);
    }
    for db in [-12.0, 12.0] {
        painter.hline(rect.x_range(), y_of(rect, db), grid);
    }
    painter.hline(rect.x_range(), y_of(rect, 0.0), Stroke::new(1.0, theme::TRACK));

    spectrum.draw(&painter, rect, theme::TEXT_WEAK);
    let behind = ui.interact(rect, Id::unique("spectrum"), Sense::hover());
    panel.hand.notes.point(&behind, Kind::Picture, "Curve", SPECTRUM_HINT);

    let points = points(params);
    let places = points.each_ref().map(|point| {
        let db = point.gain.map_or(0.0, FloatParam::unmodulated_plain_value);
        let hz = point.frequency.unmodulated_plain_value();
        pos2(x_of(rect, hz), y_of(rect, db)).clamp(rect.min, rect.max)
    });
    let held = points.each_ref().map(|point| hold(panel, rect, point));

    let color = theme::dim_unless(on, panel.color);
    let line = (0..=rect.width() as usize).map(|step| {
        let x = rect.left() + step as f32;
        let db = params.response_db(SAMPLE_RATE, hz_at(rect, x));
        pos2(x, y_of(rect, db.clamp(-2.0 * RANGE_DB, 2.0 * RANGE_DB)))
    });
    painter.add(Shape::line(line.collect(), Stroke::new(2.0, color)));
    for ((point, place), is_held) in points.iter().zip(places).zip(held) {
        let fill = if is_held { theme::TEXT } else { theme::RAISED };
        painter.circle(place, RADIUS, fill, Stroke::new(2.0, color));
        if is_held {
            let above = place.y > rect.top() + 26.0;
            let at = pos2(place.x, if above { place.y - 9.0 } else { place.y + 9.0 });
            let mut text = point.name.to_owned();
            for setting in [Some(point.frequency), point.gain].into_iter().flatten() {
                let setting = Setting::from(setting);
                text += &format!("  {}", setting.text(setting.value()));
            }
            let font = theme::small();
            let galley = painter.layout_no_wrap(text, font, theme::TEXT);
            let half = galley.size().x / 2.0 + 4.0;
            let x = at.x.clamp(rect.left() + half, rect.right() - half);
            let top = if above { at.y - galley.size().y } else { at.y };
            painter.galley(pos2(x - half + 4.0, top), galley, theme::TEXT);
        }
    }
}

/// Lets the pointer move a point, and returns whether it is on it.
fn hold(panel: &Panel, rect: Rect, point: &Point) -> bool {
    let Panel { ui, hand, .. } = *panel;
    let frequency = Setting::from(point.frequency);
    let gain = point.gain.map(Setting::from);
    let place = pos2(
        x_of(rect, point.frequency.unmodulated_plain_value()),
        y_of(rect, point.gain.map_or(0.0, FloatParam::unmodulated_plain_value)),
    );
    // Knobs are connected to sources, points aren't.
    let connects = hand.notes.connecting.get().is_some();
    let sense = if connects { Sense::hover() } else { Sense::click_and_drag() };
    let id: Id = frequency.id().with("point");
    let response = ui.interact(Rect::from_center_size(place, Vec2::splat(GRIP)), id, sense);
    hand.notes.point(&response, Kind::Button, point.name, POINT_HINT);
    if connects {
        return false;
    }

    let settings = || [Some(frequency), gain].into_iter().flatten();
    // A change of a copy is a single step, whatever it changed.
    let end = || {
        if hand.for_copy {
            hand.mark_edit();
        } else {
            settings().for_each(|setting| hand.end(setting));
        }
    };
    if response.double_clicked() {
        let level = gain.unwrap_or(frequency);
        hand.change(level, level.default());
    }
    // Kept apart from the values, which stop at the ends of their ranges.
    let exact = id.with("drag");
    if response.drag_started_by(PointerButton::Primary) {
        settings().for_each(|setting| hand.begin(setting));
        ui.data_mut(|data| data.insert_temp(exact, place));
    }
    if response.dragged_by(PointerButton::Primary) {
        let speed = if ui.input(|input| input.modifiers.shift) { FINE } else { 1.0 };
        let moved = response.drag_delta() * speed;
        let to = ui.data_mut(|data| {
            let to: &mut Pos2 = data.get_temp_mut_or(exact, place);
            *to = (*to + moved).clamp(rect.min, rect.max);
            *to
        });
        hand.set(frequency, point.frequency.preview_normalized(hz_at(rect, to.x)));
        if let Some(gain) = point.gain {
            hand.set(gain.into(), gain.preview_normalized(db_at(rect, to.y)));
        }
    }
    if response.drag_stopped_by(PointerButton::Primary) {
        end();
    }
    if let Some(width) = point.width.filter(|_| response.hovered() && !response.dragged()) {
        panel.turn_with_wheel(width, id.with("wheel"));
    }
    response.hovered() || response.dragged()
}
