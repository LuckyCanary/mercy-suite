//! Which source moves which knob, and how far.

use egui::{Align2, Id, Pos2, Rect, ScrollArea, Sense, Stroke, Ui, UiBuilder, Vec2, pos2, vec2};

use super::browser::line;
use super::{CARD_HEIGHT, GAP, ROW_WIDTH, ROWS, theme};
use crate::dsp::Stage;
use crate::dsp::modulation::Source;
use crate::modulation::{Assignment, Target, source_name};
use crate::params::{CopyParams, EightfoldParams, stage_name};

const LINE_HEIGHT: f32 = 22.0;
const HEADING_HEIGHT: f32 = 20.0;
const SOURCES_WIDTH: f32 = 100.0;
const EFFECTS_WIDTH: f32 = 312.0;
const EFFECT_COLUMNS: usize = 3;
const KNOBS_WIDTH: f32 = 224.0;
const KNOB_COLUMNS: usize = 2;
const REMOVE_WIDTH: f32 = 24.0;
const AMOUNT_WIDTH: f32 = 150.0;
/// What a new assignment starts with: enough to hear.
const FIRST_AMOUNT: f32 = 0.5;

/// What is picked in the lists that make a new assignment.
pub struct Panel {
    source: Source,
    copy: Option<u32>,
    stage: Stage,
}

impl Default for Panel {
    fn default() -> Self {
        Self { source: Source::Envelope, copy: None, stage: Stage::Drive }
    }
}

impl Panel {
    /// Fills the page from `top_left` down.
    pub fn draw(&mut self, ui: &mut Ui, params: &EightfoldParams, layer: usize, top_left: Pos2) {
        // Below the two rows with the sources' knobs.
        let height = (ROWS - 2) as f32 * (CARD_HEIGHT + GAP) - GAP;
        let mut left = top_left.x;
        let mut column = |title: &str, width: f32| {
            let top = pos2(left, top_left.y);
            ui.painter().text(top, Align2::LEFT_TOP, title, theme::small(), theme::TEXT_WEAK);
            left += width + 2.0 * GAP;
            Rect::from_min_size(
                top + vec2(0.0, HEADING_HEIGHT),
                vec2(width, height - HEADING_HEIGHT),
            )
        };
        let sources = column("1. Pick a source", SOURCES_WIDTH);
        let effects = column("2. Pick an effect", EFFECTS_WIDTH);
        let knobs = column("3. Click a knob to move it, or to let it go", KNOBS_WIDTH);
        let rest = ROW_WIDTH - (knobs.right() - top_left.x) - 2.0 * GAP;
        let list = column("Drag an amount to change it, double-click it for 0%", rest);

        let copies = params.copies(layer);
        if self.copy.is_some_and(|number| !copies.iter().any(|copy| copy.number() == number)) {
            self.copy = None;
        }
        self.draw_sources(ui, sources);
        self.draw_effects(ui, &copies, effects);
        self.draw_knobs(ui, params, layer, knobs);
        draw_assignments(ui, params, layer, &copies, list);
    }

    fn draw_sources(&mut self, ui: &mut Ui, area: Rect) {
        grid(ui, area, 1, Source::ALL.len(), |ui, rect, index| {
            let source = Source::ALL[index];
            let response = ui.interact(rect, Id::unique(("source", index)), Sense::click());
            line(ui, rect, source_name(source), self.source == source, response.hovered());
            if response.clicked() {
                self.source = source;
            }
        });
    }

    fn draw_effects(&mut self, ui: &mut Ui, copies: &[CopyParams], area: Rect) {
        let firsts = Stage::ALL.map(|stage| (None, stage));
        let copied = copies.iter().map(|copy| (Some(copy.number()), copy.stage()));
        let effects: Vec<_> = firsts.into_iter().chain(copied).collect();
        grid(ui, area, EFFECT_COLUMNS, effects.len(), |ui, rect, index| {
            let (copy, stage) = effects[index];
            let response = ui.interact(rect, Id::unique(("moved effect", index)), Sense::click());
            let selected = (self.copy, self.stage) == (copy, stage);
            line(ui, rect, &effect_name(copies, copy, stage), selected, response.hovered());
            if response.clicked() {
                (self.copy, self.stage) = (copy, stage);
            }
        });
    }

    fn draw_knobs(&self, ui: &mut Ui, params: &EightfoldParams, layer: usize, area: Rect) {
        // The names of the first layer leave out which layer it is.
        let map = params.layers[0].effect(self.stage).param_map();
        grid(ui, area, KNOB_COLUMNS, map.len(), |ui, rect, index| {
            let (id, ..) = &map[index];
            let target = Target { copy: self.copy, id: id.clone() };
            let assigned = params.assignments_of(layer, &target);
            let own = assigned.iter().any(|assignment| assignment.source == self.source);
            let response = ui.interact(rect, Id::unique(("moved knob", index)), Sense::click());
            line(ui, rect, &knob_name(params, &target), own, response.hovered());
            if !assigned.is_empty() {
                let dot = pos2(rect.right() - 8.0, rect.center().y);
                ui.painter().circle_filled(dot, 2.5, theme::ACCENT);
            }
            if response.clicked() {
                if own {
                    params.unassign(layer, self.source, &target);
                } else {
                    params.assign(layer, Assignment::new(self.source, target, FIRST_AMOUNT));
                }
            }
        });
    }
}

/// Lines in columns, row by row, that scroll once they need more room than there is.
fn grid(
    ui: &mut Ui,
    area: Rect,
    columns: usize,
    count: usize,
    mut draw: impl FnMut(&mut Ui, Rect, usize),
) {
    ui.scope_builder(UiBuilder::new().max_rect(area).id_salt(area.left() as i32), |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let size = vec2(area.width(), count.div_ceil(columns) as f32 * LINE_HEIGHT);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let width = area.width() / columns as f32;
            for index in 0..count {
                let cell = vec2((index % columns) as f32, (index / columns) as f32);
                let line = Rect::from_min_size(
                    rect.min + cell * vec2(width, LINE_HEIGHT),
                    vec2(width - 4.0, LINE_HEIGHT - 2.0),
                );
                if ui.is_rect_visible(line) {
                    draw(ui, line, index);
                }
            }
        });
    });
}

fn draw_assignments(
    ui: &mut Ui,
    params: &EightfoldParams,
    layer: usize,
    copies: &[CopyParams],
    area: Rect,
) {
    let assignments = params.assignments(layer);
    if assignments.is_empty() {
        let text = "Nothing moves by itself in this layer yet.";
        let color = theme::TEXT_WEAK;
        ui.painter().text(area.min, Align2::LEFT_TOP, text, theme::small(), color);
    }
    grid(ui, area, 1, assignments.len(), |ui, rect, index| {
        let Assignment { source, target, amount } = &assignments[index];
        let id = Id::unique(("assignment", *source as usize, target.to_string()));
        let (rest, remove) = rect.split_left_right_at_x(rect.right() - REMOVE_WIDTH);
        let (name, bar) = rest.split_left_right_at_x(rest.right() - AMOUNT_WIDTH);

        let there = target.stage().filter(|_| {
            target.copy.is_none_or(|number| copies.iter().any(|copy| copy.number() == number))
        });
        let knob = there.map_or_else(
            || "an effect that is gone".to_owned(),
            |stage| {
                let effect = effect_name(copies, target.copy, stage);
                format!("{effect} {}", knob_name(params, target))
            },
        );
        ui.painter().with_clip_rect(name.intersect(ui.clip_rect())).text(
            name.left_center() + vec2(4.0, 0.0),
            Align2::LEFT_CENTER,
            format!("{}: {knob}", source_name(*source)),
            theme::small(),
            theme::dim_unless(there.is_some(), theme::TEXT),
        );
        let now = params.moved_value(layer, target);
        if let Some(amount) = draw_amount(ui, bar, id, *amount, now) {
            params.assign(layer, Assignment::new(*source, target.clone(), amount));
        }

        let response = ui.interact(remove, id.with("remove"), Sense::click());
        let color = if response.hovered() { theme::WARNING } else { theme::TEXT_WEAK };
        let stroke = Stroke::new(1.5, color);
        for corner in [vec2(4.0, 4.0), vec2(4.0, -4.0)] {
            let middle = remove.center();
            ui.painter().line_segment([middle - corner, middle + corner], stroke);
        }
        if response.clicked() {
            params.unassign(layer, *source, target);
        }
    });
}

/// Returns a new amount while it is dragged. The mark below shows where in its range the knob is
/// right now.
fn draw_amount(ui: &Ui, rect: Rect, id: Id, amount: f32, now: Option<f32>) -> Option<f32> {
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let painter = ui.painter();
    let body = if response.hovered() || response.dragged() { theme::TRACK } else { theme::KNOB };
    painter.rect_filled(rect, 4.0, body);
    let (middle, end) = (rect.center().x, rect.center().x + 0.5 * amount * rect.width());
    let line = Rect::from_x_y_ranges(
        middle.min(end)..=middle.max(end),
        rect.bottom() - 3.0..=rect.bottom(),
    );
    painter.rect_filled(line, 1.0, theme::ACCENT);
    if let Some(now) = now {
        let x = rect.left() + now * rect.width();
        let ends = [pos2(x, rect.top()), pos2(x, rect.top() + 4.0)];
        painter.line_segment(ends, Stroke::new(2.0, theme::TEXT));
    }
    let text = format!("{:+.0}%", 100.0 * amount);
    painter.text(rect.center(), Align2::CENTER_CENTER, text, theme::small(), theme::TEXT);

    if response.double_clicked() {
        return Some(0.0);
    }
    let moved = 2.0 * response.drag_delta().x / rect.width();
    (response.dragged() && moved != 0.0).then_some(amount + moved)
}

/// Copies count on from the first of their effect.
fn effect_name(copies: &[CopyParams], copy: Option<u32>, stage: Stage) -> String {
    let name = stage_name(stage);
    let alike = copies.iter().filter(|copy| copy.stage() == stage);
    match alike.map(CopyParams::number).position(|number| Some(number) == copy) {
        Some(index) => format!("{name} {}", index + 2),
        None => name.to_owned(),
    }
}

/// Without the name of the effect in front.
fn knob_name(params: &EightfoldParams, target: &Target) -> String {
    let Some(stage) = target.stage() else { return target.id.clone() };
    let map = params.layers[0].effect(stage).param_map();
    let Some((_, param, _)) = map.iter().find(|(id, ..)| *id == target.id) else {
        return target.id.clone();
    };
    // SAFETY: `params` is borrowed for the whole call.
    let name = unsafe { param.name() };
    name.strip_prefix(stage_name(stage)).unwrap_or(name).trim().to_owned()
}
