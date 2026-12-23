//! What moves which knob, and how far: in the menu of each knob, and all of a layer's in a list.

use egui::{Align2, Id, Pos2, Rect, ScrollArea, Sense, Stroke, Ui, UiBuilder, Vec2, pos2, vec2};

use nice_plug::prelude::ParamPtr;

use super::browser::line;
use super::chain::all_names;
use super::controls::{Hand, cut_text, draw_cross};
use super::{CARD_HEIGHT, ROW_WIDTH, theme};
use crate::dsp::modulation::Source;
use crate::modulation::{Assignment, KnobMoves, source_name};
use crate::params::{EightfoldParams, Link, stage_name};

const LINE_HEIGHT: f32 = 22.0;
const HEAD_HEIGHT: f32 = 32.0;
const PADDING: f32 = 12.0;
const COLUMNS: usize = 2;
/// As many as keep the menu from growing under the pointer with the first choice.
const MENU_COLUMNS: usize = 3;
const REMOVE_WIDTH: f32 = 24.0;
const AMOUNT_WIDTH: f32 = 150.0;
const MENU_WIDTH: f32 = 240.0;
/// What a new assignment starts with: enough to hear.
const FIRST_AMOUNT: f32 = 0.5;

/// A trigger turns a switch over whichever way it is set.
fn first_amount(source: Source, moves: &KnobMoves) -> f32 {
    match moves.param {
        // SAFETY: the window shows only parameters that are alive.
        ParamPtr::BoolParam(switch) if source.is_trigger() => unsafe {
            if (*switch).value() { -1.0 } else { 1.0 }
        },
        _ => FIRST_AMOUNT,
    }
}

/// Part of a knob's menu: what moves it, and what else could.
pub fn draw_menu(ui: &mut Ui, hand: Hand, moves: &KnobMoves) {
    ui.set_width(MENU_WIDTH);
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let mut row = || ui.allocate_exact_size(vec2(MENU_WIDTH, LINE_HEIGHT), Sense::hover()).0;
    let head = row();
    let pulls: Vec<_> = moves.pulls.iter().map(|pull| (*pull, row())).collect();
    let others: Vec<Source> = Source::ALL
        .into_iter()
        .filter(|source| moves.pulls.iter().all(|(used, _)| used != source))
        .collect();
    let others: Vec<_> = others.chunks(MENU_COLUMNS).map(|pair| (pair, row())).collect();

    let text = head.left_center() + vec2(4.0, 0.0);
    ui.painter().text(text, Align2::LEFT_CENTER, "Move with", theme::small(), theme::MOTION);
    for ((source, amount), rect) in pulls {
        let name = rect.min + vec2(4.0, 3.0);
        cut_text(ui, name, 60.0, source_name(source), theme::TEXT);
        let assignment = Assignment::new(source, moves.target.clone(), amount);
        draw_amount(ui, hand, rect, moves.layer, &assignment, moves.now);
    }
    for (pair, rect) in others {
        for (column, source) in pair.iter().enumerate() {
            let width = MENU_WIDTH / MENU_COLUMNS as f32;
            let left = rect.left() + column as f32 * width;
            let entry =
                Rect::from_min_size(pos2(left, rect.top()), vec2(width - 3.0, LINE_HEIGHT - 3.0));
            let response =
                ui.interact(entry, Id::unique(("move with", *source as usize)), Sense::click());
            line(ui, entry, source_name(*source), false, response.hovered());
            if response.clicked() {
                let assignment =
                    Assignment::new(*source, moves.target.clone(), first_amount(*source, moves));
                hand.params.assign(moves.layer, assignment);
                hand.mark_edit();
            }
        }
    }
}

/// Everything that moves in a layer, from `top_left` down.
pub fn draw_list(ui: &mut Ui, hand: Hand, layer: usize, top_left: Pos2) {
    let area = Rect::from_min_size(top_left, vec2(ROW_WIDTH, CARD_HEIGHT));
    ui.painter().rect_filled(area, theme::CORNER, theme::CARD);
    let assignments = hand.params.assignments(layer);
    let head = pos2(area.left() + 14.0, area.top() + HEAD_HEIGHT / 2.0 + 2.0);
    let title = format!("Moving in layer {}", layer + 1);
    let title = ui.painter().text(head, Align2::LEFT_CENTER, title, theme::heading(), theme::TEXT);
    ui.painter().text(
        pos2(title.right() + 14.0, head.y),
        Align2::LEFT_CENTER,
        if assignments.is_empty() {
            "Nothing yet. Right-click a knob or switch of any effect to choose what moves it."
        } else {
            "Drag an amount to change it, double-click it for 0%. Right-click any effect's knob to add more."
        },
        theme::small(),
        theme::TEXT_WEAK,
    );

    // Only the effects with something to show are looked up, once each.
    let effects: Vec<(Link, String, Vec<KnobMoves>)> = all_names(hand.params, layer)
        .into_iter()
        .filter(|(link, _)| {
            assignments.iter().any(|other| other.target.stage() == Some(link.stage()))
        })
        .map(|(link, name)| (hand.params.moves(layer, &link), link, name))
        .filter(|(moves, ..)| moves.iter().any(|moves| !moves.pulls.is_empty()))
        .map(|(moves, link, name)| (link, name, moves))
        .collect();
    let inner = Rect::from_min_max(
        area.min + vec2(PADDING, HEAD_HEIGHT + 4.0),
        area.max - vec2(PADDING, PADDING),
    );
    ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ScrollArea::vertical().id_salt("moves").auto_shrink(false).show(ui, |ui| {
            for pair in assignments.chunks(COLUMNS) {
                let size = vec2(inner.width() - PADDING, LINE_HEIGHT + 2.0);
                let (row, _) = ui.allocate_exact_size(size, Sense::hover());
                for (column, assignment) in pair.iter().enumerate() {
                    let width = row.width() / COLUMNS as f32;
                    let left = row.left() + column as f32 * width;
                    let rect = Rect::from_min_size(
                        pos2(left, row.top()),
                        vec2(width - 2.0 * PADDING, LINE_HEIGHT),
                    );
                    let found = effects.iter().find_map(|(link, name, moves)| {
                        let knob = moves.iter().find(|knob| knob.target == assignment.target)?;
                        let knob_name = knob_name(hand.params, layer, link, knob);
                        Some((format!("{name} {knob_name}"), knob.now))
                    });
                    let there = found.is_some();
                    let (knob, now) =
                        found.unwrap_or_else(|| ("an effect that is gone".to_owned(), None));
                    cut_text(
                        ui,
                        rect.min + vec2(4.0, 3.0),
                        rect.width() - AMOUNT_WIDTH - REMOVE_WIDTH - 12.0,
                        &format!("{}: {knob}", source_name(assignment.source)),
                        theme::dim_unless(there, theme::TEXT),
                    );
                    draw_amount(ui, hand, rect, layer, assignment, now);
                }
            }
        });
    });
}

/// At the right end of a row: how far a source moves a knob, and a cross to let the knob go. The
/// mark at the top shows where in its range the knob is right now.
fn draw_amount(
    ui: &Ui,
    hand: Hand,
    row: Rect,
    layer: usize,
    assignment: &Assignment,
    now: Option<f32>,
) {
    let Assignment { source, target, amount } = assignment;
    let (rest, remove) = row.split_left_right_at_x(row.right() - REMOVE_WIDTH);
    let (_, rect) = rest.split_left_right_at_x(rest.right() - AMOUNT_WIDTH);
    let rect = rect.shrink2(vec2(0.0, 1.0));
    let id = Id::unique(("assignment", *source as usize, target.to_string()));
    let response = ui.interact(rect, id, Sense::click_and_drag());
    hand.explain(&response, "How far it moves the knob, either way. Double-click for 0%.");
    let painter = ui.painter();
    let body = if response.hovered() || response.dragged() { theme::TRACK } else { theme::RAISED };
    painter.rect_filled(rect, 4.0, body);
    let (middle, end) = (rect.center().x, rect.center().x + 0.5 * amount * rect.width());
    let bar = Rect::from_x_y_ranges(
        middle.min(end)..=middle.max(end),
        rect.bottom() - 3.0..=rect.bottom(),
    );
    painter.rect_filled(bar, 1.0, theme::MOTION);
    if let Some(now) = now {
        let x = rect.left() + now * rect.width();
        let ends = [pos2(x, rect.top()), pos2(x, rect.top() + 4.0)];
        painter.line_segment(ends, Stroke::new(2.0, theme::TEXT));
    }
    let text = format!("{:+.0}%", 100.0 * amount);
    painter.text(rect.center(), Align2::CENTER_CENTER, text, theme::small(), theme::TEXT);

    let assign = |amount: f32| {
        hand.params.assign(layer, Assignment::new(*source, target.clone(), amount));
    };
    if response.dragged() && response.drag_delta().x != 0.0 {
        assign(amount + 2.0 * response.drag_delta().x / rect.width());
    }
    if response.double_clicked() {
        assign(0.0);
    }
    // A drag is one step to undo, however long it takes.
    if response.drag_stopped() || response.double_clicked() {
        hand.mark_edit();
    }

    let response = ui.interact(remove, id.with("remove"), Sense::click());
    hand.explain(&response, "Lets the knob go.");
    draw_cross(ui, remove.center(), response.hovered());
    if response.clicked() {
        hand.params.unassign(layer, *source, target);
        hand.mark_edit();
    }
}

/// As on the effect's card, or in the host's list for one the card doesn't show right now.
fn knob_name(params: &EightfoldParams, layer: usize, link: &Link, knob: &KnobMoves) -> String {
    let face = link.face(&params.layers[layer]);
    let mut controls = face.knobs.iter().chain(&face.chips);
    if let Some(control) = controls.find(|control| control.setting.is(knob.param)) {
        return control.label.to_owned();
    }
    // SAFETY: the knob belongs to `link`, or to `params`.
    let name = unsafe { knob.param.name() };
    let effect = stage_name(link.stage());
    name.split_once(effect).map_or(name, |(_, rest)| rest).trim().to_owned()
}
