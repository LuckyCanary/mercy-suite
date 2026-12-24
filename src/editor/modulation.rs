//! What moves which knob, and how far: in the menu of each knob, and all of a layer's in a list.

use egui::{
    Align2, Id, PointerButton, Pos2, Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, Vec2, pos2, vec2,
};

use nice_plug::prelude::ParamPtr;

use super::browser::line;
use super::chain::all_names;
use super::controls::{Hand, Kind, cut_text, draw_cross, text_button};
use super::{CARD_HEIGHT, ROW_WIDTH, theme};
use crate::dsp::modulation::{MACROS, Source};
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

const CONNECT_SIZE: Vec2 = vec2(62.0, 20.0);
const NUMBER_SIZE: Vec2 = vec2(24.0, 20.0);
const METER_WIDTH: f32 = 48.0;

pub fn amount_text(amount: f32) -> String {
    format!("{:+.0}%", 100.0 * amount)
}

/// What a knob or switch does while a source is being connected: a click connects it or lets it go,
/// and a drag sets how far it moves. `moved` is how far the pointer went, as a share of the range.
pub fn connect(
    ui: &Ui,
    hand: Hand,
    source: Source,
    moves: &KnobMoves,
    response: &Response,
    moved: f32,
) {
    let pull = moves.pull(source);
    let assign = |amount: f32| {
        hand.params.assign(moves.layer, Assignment::new(source, moves.target.clone(), amount));
    };
    if response.clicked() {
        match pull {
            Some(_) => hand.params.unassign(moves.layer, source, &moves.target),
            None => assign(first_amount(source, moves)),
        }
    } else if response.dragged_by(PointerButton::Primary) && moved != 0.0 {
        assign(pull.unwrap_or(0.0) + moved);
    }
    if response.clicked() || response.drag_stopped_by(PointerButton::Primary) {
        hand.mark_edit();
    }
    let strength = if pull.is_some() || response.hovered() { 1.0 } else { 0.35 };
    let stroke = Stroke::new(1.0, theme::MOTION.gamma_multiply(strength));
    ui.painter().rect_stroke(response.rect, 4.0, stroke, StrokeKind::Inside);
}

fn connect_button(ui: &Ui, hand: Hand, rect: Rect, source: Source, text: &str) {
    let response = text_button(ui, rect, Id::unique(("connect", source as usize)), text);
    let hint = "Shows the chain, where you click or drag every knob this should move.";
    hand.notes.point(&response, Kind::Button, "Connect", hint);
    if response.clicked() {
        hand.notes.connecting.set(Some(source));
    }
}

/// At the right of a free part of a title: where the source is now, and the button to connect it.
pub fn draw_source(ui: &Ui, hand: Hand, room: Rect, source: Source, now: f32) {
    let button = Rect::from_center_size(
        pos2(room.right() - CONNECT_SIZE.x / 2.0, room.center().y),
        CONNECT_SIZE,
    );
    connect_button(ui, hand, button, source, "Connect");
    let track = Rect::from_center_size(
        pos2(button.left() - 8.0 - METER_WIDTH / 2.0, room.center().y),
        vec2(METER_WIDTH, 4.0),
    );
    let at = |share: f32| track.left() + share.clamp(0.0, 1.0) * track.width();
    let (from, to) =
        if source.goes_both_ways() { (at(0.5), at(0.5 + 0.5 * now)) } else { (at(0.0), at(now)) };
    ui.painter().rect_filled(track, 2.0, theme::TRACK);
    let bar = Rect::from_x_y_ranges(from.min(to)..=from.max(to), track.y_range());
    ui.painter().rect_filled(bar, 2.0, theme::MOTION);
}

/// One button per macro, at the right of the free part of their title.
pub fn draw_macros(ui: &Ui, hand: Hand, room: Rect) {
    let macros = &Source::ALL[Source::Macro1 as usize..][..MACROS];
    let mut left = room.right() - MACROS as f32 * (NUMBER_SIZE.x + 4.0) + 4.0;
    let text = pos2(left - 8.0, room.center().y);
    ui.painter().text(text, Align2::RIGHT_CENTER, "Connect", theme::small(), theme::TEXT_WEAK);
    for (index, source) in macros.iter().enumerate() {
        let rect =
            Rect::from_min_size(pos2(left, room.center().y - NUMBER_SIZE.y / 2.0), NUMBER_SIZE);
        connect_button(ui, hand, rect, *source, &(index + 1).to_string());
        left = rect.right() + 4.0;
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

/// Everything that moves in a layer, from `top_left` down. The pitch has no settings and so no card,
/// so it is connected from here.
pub fn draw_list(ui: &mut Ui, hand: Hand, layer: usize, pitch: f32, top_left: Pos2) {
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
            "Nothing yet. Click Connect above, then the knobs to move. Or right-click any knob."
        } else {
            "Drag an amount to change it, double-click it for 0%."
        },
        theme::small(),
        theme::TEXT_WEAK,
    );

    let end = Rect::from_min_max(
        pos2(area.right() - 180.0, area.top() + 4.0),
        pos2(area.right() - PADDING, area.top() + HEAD_HEIGHT),
    );
    let label = pos2(end.right() - CONNECT_SIZE.x - METER_WIDTH - 16.0, end.center().y);
    ui.painter().text(label, Align2::RIGHT_CENTER, "Pitch", theme::small(), theme::TEXT);
    draw_source(ui, hand, end, Source::Pitch, pitch);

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
    let text = amount_text(*amount);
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
