//! The steps of a pattern as bars to draw.

use egui::{Id, PointerButton, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use nice_plug::prelude::{EnumParam, FloatParam, IntParam, Param};

use super::controls::{Kind, Panel, Setting};
use super::theme;
use crate::dsp::STEPS;
use crate::modulation::{LfoParams, LfoShape};
use crate::params::{GatePattern, SequencerParams, StepPattern, TremoloParams};

const HINT: &str = "Draw the steps with the mouse. A built-in pattern is where you start, and \
                    turns into Drawn. Right-click a bar to put it back.";

const LFO_HINT: &str = "Draw the wave with the mouse. A built-in shape is where you start, and turns \
                        into a drawn one. Right-click a bar to put it in the middle.";

/// A pattern as the window sees it, whatever its steps mean.
struct Pattern<'a> {
    knobs: [&'a FloatParam; STEPS],
    /// What is heard now, by the knobs' own range from 0 to 1.
    shown: Vec<f32>,
    /// What an untouched step is.
    rest: f32,
    /// What turns a built-in pattern into a drawn one, or nothing if it is one.
    start: Vec<(Setting<'a>, f32)>,
    hint: &'static str,
}

pub fn lfo(panel: &Panel, rect: Rect, params: &LfoParams) {
    let knob = &params.drawn[0].value;
    let start = match params.shape.value() {
        LfoShape::Steps | LfoShape::Curve => Vec::new(),
        LfoShape::Square | LfoShape::Hold => choose(&params.shape, LfoShape::Steps),
        _ => choose(&params.shape, LfoShape::Curve),
    };
    draw(
        panel,
        rect,
        Pattern {
            knobs: params.drawn.each_ref().map(|step| &step.value),
            shown: params.steps().iter().map(|step| knob.preview_normalized(*step)).collect(),
            rest: knob.preview_normalized(0.0),
            start,
            hint: LFO_HINT,
        },
    );
}

pub fn tremolo(panel: &Panel, rect: Rect, params: &TremoloParams) {
    let steps = params.steps();
    let is_drawn = params.pattern.value() == GatePattern::Drawn;
    draw(
        panel,
        rect,
        Pattern {
            knobs: params.drawn.each_ref().map(|step| &step.value),
            shown: steps.to_vec(),
            rest: 0.0,
            start: if is_drawn { Vec::new() } else { choose(&params.pattern, GatePattern::Drawn) },
            hint: HINT,
        },
    );
}

pub fn sequencer(panel: &Panel, rect: Rect, params: &SequencerParams) {
    let steps = params.steps();
    let knob = &params.drawn[0].value;
    let shown = steps.semitones[..steps.count].iter();
    let mut start = Vec::new();
    if params.pattern.value() != StepPattern::Drawn {
        start = choose(&params.pattern, StepPattern::Drawn);
        let count: &IntParam = &params.count;
        start.push((count.into(), count.preview_normalized(steps.count as i32)));
    }
    draw(
        panel,
        rect,
        Pattern {
            knobs: params.drawn.each_ref().map(|step| &step.value),
            shown: shown.map(|step| knob.preview_normalized(f32::from(*step))).collect(),
            rest: knob.preview_normalized(0.0),
            start,
            hint: HINT,
        },
    );
}

fn choose<T: nice_plug::prelude::Enum + PartialEq + 'static>(
    pattern: &EnumParam<T>,
    drawn: T,
) -> Vec<(Setting<'_>, f32)> {
    vec![(pattern.into(), pattern.preview_normalized(drawn))]
}

fn draw(panel: &Panel, rect: Rect, pattern: Pattern) {
    let Panel { ui, hand, on, .. } = *panel;
    let rect = Rect::from_min_max(rect.min + vec2(8.0, 0.0), rect.max);
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, theme::BACKGROUND);
    let count = pattern.shown.len();
    let width = rect.width() / count as f32;
    let inside = rect.shrink2(vec2(0.0, 6.0));
    let y = |value: f32| inside.bottom() - value * inside.height();

    let id: Id = Setting::from(pattern.knobs[0]).id().with("steps");
    let response = ui.interact(rect, id, Sense::click_and_drag());
    hand.notes.point(&response, Kind::Button, "Steps", pattern.hint);
    let pointer = response.hover_pos().or_else(|| response.interact_pointer_pos());
    let under = pointer.map(|at| {
        let step = (((at.x - rect.left()) / width).max(0.0) as usize).min(count - 1);
        (step, ((inside.bottom() - at.y) / inside.height()).clamp(0.0, 1.0))
    });
    // Knobs are connected to sources, bars aren't.
    let is_free = hand.notes.connecting.get().is_none();
    let draws = response.is_pointer_button_down_on()
        && ui.input(|input| input.pointer.button_down(PointerButton::Primary));
    let drawn = under.filter(|_| is_free && (draws || response.secondary_clicked()));
    if let Some((step, value)) = drawn {
        let knob: &FloatParam = pattern.knobs[step];
        let value = if draws { value } else { pattern.rest };
        // The steps of the range, so that a held mouse doesn't change it over and over.
        let value = knob.preview_normalized(knob.preview_plain(value));
        if !pattern.start.is_empty() {
            for (index, (knob, shown)) in pattern.knobs.iter().zip(&pattern.shown).enumerate() {
                hand.change((*knob).into(), if index == step { value } else { *shown });
            }
            for (setting, value) in &pattern.start {
                hand.change(*setting, *value);
            }
        } else if (value - Setting::from(knob).value()).abs() > 1e-4 {
            hand.change(knob.into(), value);
        }
    }

    let color = theme::dim_unless(on, panel.color);
    for (step, shown) in pattern.shown.iter().enumerate() {
        let left = rect.left() + step as f32 * width;
        let place = Rect::from_x_y_ranges(left + 1.5..=left + width - 1.5, inside.y_range());
        // Beats stand out, four steps each.
        if step % 4 == 0 {
            painter.rect_filled(place, 2.0, theme::CARD);
        }
        let (from, to) = (y(pattern.rest), y(*shown));
        let bar = Rect::from_x_y_ranges(place.x_range(), from.min(to) - 1.0..=from.max(to) + 1.0);
        painter.rect_filled(bar, 2.0, color);
        if is_free && under.is_some_and(|(under, _)| under == step) && response.hovered() {
            let edge = Stroke::new(1.0, theme::TEXT_WEAK);
            painter.rect_stroke(place, 2.0, edge, StrokeKind::Inside);
            let setting = Setting::from(pattern.knobs[step]);
            let above = place.center().y > to;
            let text = pos2(place.center().x, if above { place.bottom() } else { place.top() });
            let align = if above { egui::Align2::CENTER_BOTTOM } else { egui::Align2::CENTER_TOP };
            painter.text(text, align, setting.text(*shown), theme::small(), theme::TEXT);
        }
    }
}
