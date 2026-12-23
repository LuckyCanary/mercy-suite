//! The page with a layer's effects in the order the sound runs through them.

use std::sync::Arc;

use egui::{
    Align2, Color32, Id, Key, LayerId, Order, Painter, Pos2, Rect, Response, ScrollArea, Sense,
    Shape, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2, pos2, vec2,
};

use nice_plug::prelude::Param;

use super::browser::EffectMenus;
use super::cards::{self, Card};
use super::controls::{
    Hand, Panel, Setting, chip_width, cut_text, draw_cross, draw_light, menu_entry, text_button,
};
use super::meters::Bars;
use super::{GAP, PAGE_HEIGHT, Page, ROW_WIDTH, help, theme};
use crate::cost;
use crate::dsp::{LAYERS, Stage};
use crate::params::{CopyParams, EightfoldParams, Link, stage_name};

const LIST_WIDTH: f32 = 236.0;
const FIELD_HEIGHT: f32 = 26.0;
const LINE_HEIGHT: f32 = 22.0;
const GROUP_HEIGHT: f32 = 18.0;
/// Rows of knobs on the selected effect's card.
const KNOB_ROWS: usize = 2;
const HEAD_HEIGHT: f32 = 30.0;
const COLUMNS: usize = 7;
/// Between tiles, where the arrows are.
const TILE_GAP: Vec2 = vec2(16.0, 10.0);
const TILE_HEIGHT: f32 = 58.0;
const PADDING: f32 = 10.0;
/// How long the host may take to switch an effect off.
const LEAVING_SECONDS: f64 = 1.0;

/// How long the page says why it didn't add an effect.
const REFUSED_SECONDS: f64 = 6.0;
const FULL: &str = "There is no room for another copy. Remove one first.";
/// Shown while the pointer is on what would add it.
pub const TOO_HEAVY: &str =
    "Adding it is probably too much for this computer, going by the load now.";

const DETAIL_HEIGHT: f32 = cards::height(KNOB_ROWS);
const CHAIN_WIDTH: f32 = ROW_WIDTH - LIST_WIDTH - GAP;
const TILE: Vec2 = vec2(
    (CHAIN_WIDTH - 2.0 * PADDING - (COLUMNS - 1) as f32 * TILE_GAP.x) / COLUMNS as f32,
    TILE_HEIGHT,
);

#[derive(Clone, PartialEq)]
enum Selected {
    Link(Link),
    Limiter,
}

/// What can be dragged to a place in the chain.
#[derive(Clone)]
enum Held {
    Link(Link),
    /// One from the list, which isn't in the chain yet.
    New(Stage),
}

#[derive(Default)]
pub struct Chain {
    selected: [Option<Selected>; LAYERS],
    search: String,
    /// Effects that were just switched off to leave the chain, and when. The host takes a
    /// moment to do so, and until then they must not come back for being on.
    leaving: [Vec<(Stage, f64)>; LAYERS],
    /// Since when the page says that there was no room for a copy.
    refused: Option<f64>,
    /// In seconds, as of this frame.
    now: f64,
}

enum Action {
    Select(Selected),
    Switch(Link),
    Duplicate(Link),
    Remove(Link),
    /// To a place among the effects shown.
    Move(Link, usize),
    Add(Stage, usize),
}

impl Chain {
    /// Every effect found switched on belongs to the chain until it is removed, also once it is
    /// switched off.
    pub fn track(&mut self, params: &EightfoldParams, now: f64) {
        self.now = now;
        for (index, layer) in params.layers.iter().enumerate() {
            let leaving = &mut self.leaving[index];
            // Automation may hold one on, and what is heard must be seen.
            leaving.retain(|(stage, since)| {
                now - since < LEAVING_SECONDS && layer.switch(*stage).value()
            });
            for stage in Stage::ALL {
                if layer.switch(stage).value() && leaving.iter().all(|(other, _)| *other != stage) {
                    params.show(index, stage, true);
                }
            }
        }
    }

    /// Takes the first effects out of the chain that a new sound for the layer doesn't use.
    pub fn keep_only(&mut self, params: &EightfoldParams, layer: usize, used: &[Stage]) {
        self.leaving[layer].clear();
        for stage in Stage::ALL.into_iter().filter(|stage| !used.contains(stage)) {
            params.show(layer, stage, false);
            self.leaving[layer].push((stage, self.now));
        }
    }

    /// The effects in use, in playing order.
    fn shown(params: &EightfoldParams, layer: usize) -> Vec<Link> {
        let mut links = params.links(layer);
        links.retain(|link| match link {
            Link::First(stage) => params.is_shown(layer, *stage),
            Link::Copy(_) => true,
        });
        links
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui,
        hand: Hand,
        layer: usize,
        menus: &EffectMenus,
        bars: &Bars,
        top_left: Pos2,
    ) {
        let params = hand.params;
        let links = Self::shown(params, layer);
        let selected = match self.selected[layer].take() {
            Some(Selected::Link(link)) if !links.contains(&link) => None,
            before => before,
        }
        .or_else(|| links.first().cloned().map(Selected::Link));

        let mut action = None;
        let mut held = None;
        let list = Rect::from_min_size(top_left, vec2(LIST_WIDTH, PAGE_HEIGHT));
        let area = Rect::from_min_size(
            top_left + vec2(LIST_WIDTH + GAP, 0.0),
            vec2(CHAIN_WIDTH, PAGE_HEIGHT - DETAIL_HEIGHT - GAP),
        );
        // New effects go behind the selected one, where the eye already is.
        let next = match &selected {
            Some(Selected::Link(link)) => {
                links.iter().position(|other| other == link).map_or(0, |index| index + 1)
            }
            _ => links.len(),
        };
        // Why adding one more would fail or be too much, or what the effect does.
        let hint = |stage: Stage| {
            if links.contains(&Link::First(stage)) && !params.has_room(layer) {
                FULL
            } else if !bars.has_room_for(params, cost::of_stage(stage)) {
                TOO_HEAVY
            } else {
                help::of(stage).about
            }
        };
        self.draw_list(ui, hand, list, next, &hint, &mut held, &mut action);
        self.draw_tiles(ui, hand, area, layer, &links, selected.as_ref(), bars, held, &mut action);

        let detail = Rect::from_min_max(
            area.left_bottom() + vec2(0.0, GAP),
            list.right_bottom() + vec2(CHAIN_WIDTH + GAP, 0.0),
        );
        draw_detail(ui, hand, detail, layer, &links, selected.as_ref(), menus, bars, &mut action);
        self.selected[layer] = selected;
        if let Some(action) = action {
            self.act(hand, layer, &links, action);
        }
    }

    /// Every effect there is, by the page that has it.
    #[expect(clippy::too_many_arguments, reason = "the state of one frame")]
    fn draw_list(
        &mut self,
        ui: &mut Ui,
        hand: Hand,
        rect: Rect,
        next: usize,
        hint: &dyn Fn(Stage) -> &'static str,
        held: &mut Option<(Held, Pos2, bool)>,
        action: &mut Option<Action>,
    ) {
        ui.painter().rect_filled(rect, theme::CORNER, theme::CARD);
        let inner = rect.shrink(8.0);
        let field = Rect::from_min_size(inner.min, vec2(inner.width(), FIELD_HEIGHT));
        let search = ui.put(field, TextEdit::singleline(&mut self.search).hint_text("Add effect"));
        let words = self.search.to_lowercase();
        let matches = |stage: &Stage| stage_name(*stage).to_lowercase().contains(words.trim());
        if search.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
            let first = Page::ALL.iter().flat_map(|page| page.stages()).find(matches);
            if let Some(stage) = first.filter(|_| !words.trim().is_empty()) {
                *action = Some(Action::Add(stage, next));
                self.search.clear();
            }
        }

        let below = Rect::from_min_max(inner.min + vec2(0.0, FIELD_HEIGHT + 6.0), inner.max);
        ui.scope_builder(UiBuilder::new().max_rect(below), |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ScrollArea::vertical().id_salt("effects").auto_shrink(false).show(ui, |ui| {
                for page in Page::ALL {
                    let stages: Vec<Stage> = page.stages().filter(&matches).collect();
                    if stages.is_empty() {
                        continue;
                    }
                    let (group, _) =
                        ui.allocate_exact_size(vec2(below.width(), GROUP_HEIGHT), Sense::hover());
                    ui.painter().text(
                        group.left_center() + vec2(2.0, 1.0),
                        Align2::LEFT_CENTER,
                        page.name(),
                        theme::small(),
                        page.color(),
                    );
                    for pair in stages.chunks(2) {
                        let (line, _) = ui
                            .allocate_exact_size(vec2(below.width(), LINE_HEIGHT), Sense::hover());
                        for (column, stage) in pair.iter().enumerate() {
                            let width = line.width() / 2.0;
                            let entry = Rect::from_min_size(
                                line.min + vec2(column as f32 * width, 0.0),
                                vec2(width - 3.0, LINE_HEIGHT - 3.0),
                            );
                            let response =
                                draw_entry(ui, entry, *stage, page.color(), next, held, action);
                            if response.hovered() || response.dragged() {
                                hand.explain(&response, hint(*stage));
                            }
                        }
                    }
                }
            });
        });
    }

    #[expect(clippy::too_many_arguments, reason = "the state of one frame")]
    fn draw_tiles(
        &self,
        ui: &mut Ui,
        hand: Hand,
        rect: Rect,
        layer: usize,
        links: &[Link],
        selected: Option<&Selected>,
        bars: &Bars,
        mut held: Option<(Held, Pos2, bool)>,
        action: &mut Option<Action>,
    ) {
        ui.painter().rect_filled(rect, theme::CORNER, theme::CARD);
        let head = pos2(rect.left() + 14.0, rect.top() + HEAD_HEIGHT / 2.0 + 2.0);
        let title = format!("Layer {}", layer + 1);
        let title =
            ui.painter().text(head, Align2::LEFT_CENTER, title, theme::heading(), theme::TEXT);
        let left_out = |link: &Link| hand.params.is_left_out(layer, link);
        let refused = self.refused.is_some_and(|since| self.now - since < REFUSED_SECONDS);
        let (hint, color) = if refused {
            (FULL, theme::WARNING)
        } else if links.iter().any(left_out) {
            (
                "There are more copies than can play. The red ones are silent until others are removed.",
                theme::WARNING,
            )
        } else if hand.params.layers[layer].mix.on.value() {
            (
                "Click an effect to turn its knobs, drag it to move it, right-click for more.",
                theme::TEXT_WEAK,
            )
        } else {
            ("This layer is switched off. Click its light above to hear it.", theme::WARNING)
        };
        ui.painter().text(
            pos2(title.right() + 14.0, head.y),
            Align2::LEFT_CENTER,
            hint,
            theme::small(),
            color,
        );

        let inner = Rect::from_min_max(
            rect.min + vec2(PADDING, HEAD_HEIGHT + 4.0),
            rect.max - vec2(0.0, PADDING),
        );
        ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
            ScrollArea::vertical().id_salt("chain").auto_shrink(false).show(ui, |ui| {
                let origin = ui.max_rect().min;
                let count = links.len() + usize::from(held.is_some());
                // The limiter has a place of its own at the end.
                let lines = (count + 1).div_ceil(COLUMNS) as f32;
                let height = lines * (TILE.y + TILE_GAP.y) - TILE_GAP.y;
                ui.allocate_exact_size(vec2(inner.width(), height), Sense::hover());

                for (index, link) in links.iter().enumerate() {
                    let place = tile(origin, index);
                    let response = ui.interact(place, link_id(link), Sense::click_and_drag());
                    hand.explain(&response, help::of(link.stage()).about);
                    if response.clicked() {
                        *action = Some(Action::Select(Selected::Link(link.clone())));
                    }
                    if let Some(pointer) = response.interact_pointer_pos()
                        && (response.dragged() || response.drag_stopped())
                    {
                        held = Some((Held::Link(link.clone()), pointer, response.drag_stopped()));
                    }
                    response.context_menu(|ui| {
                        let on = link.switch(&hand.params.layers[layer]).value();
                        if menu_entry(ui, if on { "Switch off" } else { "Switch on" }) {
                            *action = Some(Action::Switch(link.clone()));
                        }
                        if menu_entry(ui, "Duplicate") {
                            *action = Some(Action::Duplicate(link.clone()));
                        }
                        if menu_entry(ui, "Remove") {
                            *action = Some(Action::Remove(link.clone()));
                        }
                    });
                }

                let names = names(links);
                // While one is held, the others make room for it.
                let mut order: Vec<Option<usize>> = (0..links.len()).map(Some).collect();
                if let Some((what, pointer, dropped)) = &held
                    && (rect.contains(*pointer) || matches!(what, Held::Link(_)))
                {
                    let from = match what {
                        Held::Link(link) => links.iter().position(|other| other == link),
                        Held::New(_) => None,
                    };
                    if let Some(from) = from {
                        order.remove(from);
                    }
                    let to = nearest(origin, *pointer, order.len() + 1);
                    if *dropped {
                        *action = Some(match what {
                            Held::Link(link) => Action::Move(link.clone(), to),
                            Held::New(stage) => Action::Add(*stage, to),
                        });
                    }
                    order.insert(to, None);
                }

                for (index, of) in order.iter().enumerate() {
                    let place = tile(origin, index);
                    draw_arrow(ui, origin, index);
                    let Some(of) = of else {
                        let outline = Stroke::new(1.5, theme::ACCENT);
                        ui.painter().rect_stroke(place, 6.0, outline, StrokeKind::Inside);
                        continue;
                    };
                    let link = &links[*of];
                    let settings = &hand.params.layers[layer];
                    let look = Look {
                        name: &names[*of],
                        color: if left_out(link) { theme::WARNING } else { color_of(link.stage()) },
                        on: link.switch(settings).value(),
                        selected: matches!(selected, Some(Selected::Link(other)) if other == link),
                        hovered: held.is_none() && ui.rect_contains_pointer(place),
                    };
                    look.draw(ui.painter(), place);
                    if let Some(db) = bars.reduction(layer, link).filter(|_| look.on) {
                        let bar = Rect::from_min_max(
                            pos2(place.left() + 10.0, place.bottom() - 7.0),
                            pos2(place.right() - 10.0, place.bottom() - 4.0),
                        );
                        super::meters::fill_reduction(ui, bar, db);
                    }
                    if held.is_some() {
                        continue;
                    }

                    let corner = |left: f32| {
                        Rect::from_min_size(place.min + vec2(left, 2.0), Vec2::splat(22.0))
                    };
                    let light = ui.interact(corner(2.0), link_id(link).with("on"), Sense::click());
                    hand.explain(&light, "Switches the effect on or off. It keeps its place.");
                    draw_light(ui, corner(2.0).center(), look.color, look.on, light.hovered());
                    if light.clicked() {
                        *action = Some(Action::Switch(link.clone()));
                    }
                    if look.hovered {
                        let cross = corner(TILE.x - 24.0);
                        let response =
                            ui.interact(cross, link_id(link).with("remove"), Sense::click());
                        hand.explain(&response, "Takes the effect out of the chain.");
                        draw_cross(ui, cross.center(), response.hovered());
                        if response.clicked() {
                            *action = Some(Action::Remove(link.clone()));
                        }
                    }
                }

                let limiter = tile(origin, order.len());
                draw_arrow(ui, origin, order.len());
                let response = ui.interact(limiter, Id::unique("limiter tile"), Sense::click());
                hand.explain(
                    &response,
                    "The limiter comes after all layers, so it can't be moved.",
                );
                if response.clicked() {
                    *action = Some(Action::Select(Selected::Limiter));
                }
                let on = &hand.params.limiter.on;
                let look = Look {
                    name: "Limiter",
                    color: Page::Dynamics.color(),
                    on: on.value(),
                    selected: selected == Some(&Selected::Limiter),
                    hovered: response.hovered(),
                };
                look.draw(ui.painter(), limiter);
                let light = Rect::from_min_size(limiter.min + Vec2::splat(2.0), Vec2::splat(22.0));
                let panel = Panel { ui, hand, color: look.color, on: true };
                panel.light(light.translate(vec2(2.0, 0.0)), Setting::from(on));

                if let Some((what, pointer, dropped)) = &held
                    && !dropped
                {
                    // Above everything, also outside the chain.
                    let name = match what {
                        Held::Link(link) => links
                            .iter()
                            .position(|other| other == link)
                            .map(|of| names[of].as_str()),
                        Held::New(stage) => Some(stage_name(*stage)),
                    };
                    let stage = match what {
                        Held::Link(link) => link.stage(),
                        Held::New(stage) => *stage,
                    };
                    let top = LayerId::new(Order::Tooltip, Id::unique("held effect"));
                    let look = Look {
                        name: name.unwrap_or_default(),
                        color: color_of(stage),
                        on: true,
                        selected: true,
                        hovered: true,
                    };
                    look.draw(&ui.ctx().layer_painter(top), Rect::from_center_size(*pointer, TILE));
                }
            });
        });
    }

    fn act(&mut self, hand: Hand, layer: usize, shown: &[Link], action: Action) {
        let params = hand.params;
        let adds_copy = match &action {
            Action::Duplicate(_) => true,
            Action::Add(stage, _) => shown.contains(&Link::First(*stage)),
            _ => false,
        };
        self.refused = None;
        if adds_copy && !params.has_room(layer) {
            self.refused = Some(self.now);
            return;
        }
        match action {
            Action::Select(selected) => self.selected[layer] = Some(selected),
            Action::Switch(link) => {
                let switch = link.switch(&params.layers[layer]);
                let hand = Hand { for_copy: link.is_copy(), ..hand };
                hand.change(switch.into(), if switch.value() { 0.0 } else { 1.0 });
            }
            Action::Duplicate(link) => {
                let copy = link.duplicate(&params.layers[layer]);
                let at = shown.iter().position(|other| *other == link).map_or(0, |at| at + 1);
                place(hand, layer, shown, &copy, at, Some(&link));
                self.selected[layer] = Some(Selected::Link(copy));
            }
            Action::Remove(link) => {
                let at = shown.iter().position(|other| *other == link).unwrap_or(0);
                let neighbour = shown.get(at + 1).or_else(|| shown.get(at.checked_sub(1)?));
                if self.selected[layer] == Some(Selected::Link(link.clone())) {
                    self.selected[layer] = neighbour.cloned().map(Selected::Link);
                }
                if let Link::First(stage) = &link {
                    params.show(layer, *stage, false);
                    let switch = params.layers[layer].switch(*stage);
                    if switch.value() {
                        self.leaving[layer].push((*stage, self.now));
                        hand.change(switch.into(), 0.0);
                    }
                }
                params.remove(layer, &link);
                hand.mark_edit();
            }
            Action::Move(link, to) => place(hand, layer, shown, &link, to, None),
            Action::Add(stage, to) => {
                let first = Link::First(stage);
                let link = if shown.contains(&first) { Link::new_copy(stage) } else { first };
                place(hand, layer, shown, &link, to, None);
                if !link.is_copy() {
                    self.leaving[layer].retain(|(other, _)| *other != stage);
                    params.show(layer, stage, true);
                    hand.change(params.layers[layer].switch(stage).into(), 1.0);
                }
                self.selected[layer] = Some(Selected::Link(link));
            }
        }
    }
}

/// Puts an effect at a place among those shown, whether it was in the chain before or not. All
/// others, also those not in use, stay in the order they were in. Whatever moves the one it is a
/// `twin` of moves it too.
fn place(hand: Hand, layer: usize, shown: &[Link], link: &Link, to: usize, twin: Option<&Link>) {
    let params = hand.params;
    let mut links = params.links(layer);
    links.retain(|other| other != link);
    let others: Vec<&Link> = shown.iter().filter(|other| *other != link).collect();
    let find = |other: &Link| links.iter().position(|found| found == other);
    let at = match to.checked_sub(1).and_then(|before| others.get(before)) {
        Some(before) => find(before).map(|at| at + 1),
        None => others.first().and_then(|first| find(first)),
    };
    links.insert(at.unwrap_or(links.len()), link.clone());

    let before = params.copies(layer);
    let mut copies = Vec::new();
    let mut after = None;
    let mut index = 0;
    for link in links {
        match link {
            Link::First(stage) => {
                let place = params.layers[layer].places.of(stage);
                if place.value() != index {
                    hand.change(place.into(), place.preview_normalized(index));
                }
                after = Some(stage);
                index += 1;
            }
            Link::Copy(knobs) => {
                let known = before.iter().find(|copy| Arc::ptr_eq(&copy.knobs, &knobs)).cloned();
                let mut copy = known.unwrap_or_else(|| CopyParams::new(knobs, after));
                copy.after = after;
                copies.push(copy);
            }
        }
    }
    let same =
        |(a, b): (&CopyParams, &CopyParams)| Arc::ptr_eq(&a.knobs, &b.knobs) && a.after == b.after;
    if before.len() != copies.len() || !before.iter().zip(&copies).all(same) {
        params.set_copies_with_twin(layer, copies, twin.map(|twin| (twin, link)));
        hand.mark_edit();
    }
}

fn color_of(stage: Stage) -> Color32 {
    let page = Page::ALL.into_iter().find(|page| page.stages().any(|other| other == stage));
    page.map_or(theme::ACCENT, Page::color)
}

/// Every effect of a layer by the name it has in the chain.
pub fn all_names(params: &EightfoldParams, layer: usize) -> Vec<(Link, String)> {
    let shown = Chain::shown(params, layer);
    let names = names(&shown);
    let name = |link: &Link| match shown.iter().position(|other| other == link) {
        Some(index) => names[index].clone(),
        None => stage_name(link.stage()).to_owned(),
    };
    params.links(layer).into_iter().map(|link| (link.clone(), name(&link))).collect()
}

fn link_id(link: &Link) -> Id {
    match link {
        Link::First(stage) => Id::unique(("link", stage_name(*stage))),
        Link::Copy(knobs) => Id::unique(("copy", Arc::as_ptr(knobs) as usize)),
    }
}

/// Numbered where there are several of the same effect.
fn names(links: &[Link]) -> Vec<String> {
    let same = |links: &[Link], stage| links.iter().filter(|link| link.stage() == stage).count();
    links
        .iter()
        .enumerate()
        .map(|(index, link)| {
            let name = stage_name(link.stage());
            if same(links, link.stage()) == 1 {
                name.to_owned()
            } else {
                format!("{name} {}", same(&links[..=index], link.stage()))
            }
        })
        .collect()
}

/// Where the tile at `index` goes, row by row.
fn tile(origin: Pos2, index: usize) -> Rect {
    let cell = vec2((index % COLUMNS) as f32, (index / COLUMNS) as f32);
    Rect::from_min_size(origin + cell * (TILE + TILE_GAP), TILE)
}

/// The one of so many places whose tile is closest to the pointer.
fn nearest(origin: Pos2, pointer: Pos2, count: usize) -> usize {
    let distance = |index: &usize| tile(origin, *index).center().distance_sq(pointer);
    (0..count).min_by(|a, b| distance(a).total_cmp(&distance(b))).unwrap_or(0)
}

/// From the tile before to the one at `index`, unless that starts a row.
fn draw_arrow(ui: &Ui, origin: Pos2, index: usize) {
    if index.is_multiple_of(COLUMNS) {
        return;
    }
    let tip = tile(origin, index).left_center() - vec2(5.0, 0.0);
    let points = vec![tip - vec2(5.0, 5.0), tip, tip - vec2(5.0, -5.0)];
    ui.painter().add(Shape::line(points, Stroke::new(2.0, theme::TRACK)));
}

struct Look<'a> {
    name: &'a str,
    color: Color32,
    on: bool,
    selected: bool,
    hovered: bool,
}

impl Look<'_> {
    fn draw(&self, painter: &Painter, rect: Rect) {
        let body = if self.hovered { theme::TRACK } else { theme::RAISED };
        painter.rect_filled(rect, 6.0, theme::dim_unless(self.on || self.hovered, body));
        let edge = Rect::from_min_size(rect.min + vec2(28.0, 0.0), vec2(rect.width() - 56.0, 3.0));
        painter.rect_filled(edge, 1.5, theme::dim_unless(self.on, self.color));
        if self.selected {
            let outline = Stroke::new(1.5, self.color);
            painter.rect_stroke(rect, 6.0, outline, StrokeKind::Inside);
        }
        painter.text(
            rect.center() + vec2(0.0, 9.0),
            Align2::CENTER_CENTER,
            self.name,
            theme::heading(),
            if self.on { theme::TEXT } else { theme::TEXT_WEAK },
        );
    }
}

/// An effect in the list. A click adds it, and dragging it into the chain puts it there.
fn draw_entry(
    ui: &Ui,
    rect: Rect,
    stage: Stage,
    color: Color32,
    next: usize,
    held: &mut Option<(Held, Pos2, bool)>,
    action: &mut Option<Action>,
) -> Response {
    let id = Id::unique(("add effect", stage_name(stage)));
    let response = ui.interact(rect, id, Sense::click_and_drag());
    if response.clicked() {
        *action = Some(Action::Add(stage, next));
    }
    if let Some(pointer) = response.interact_pointer_pos()
        && (response.dragged() || response.drag_stopped())
    {
        *held = Some((Held::New(stage), pointer, response.drag_stopped()));
    }
    let body = if response.hovered() { theme::TRACK } else { theme::RAISED };
    ui.painter().rect_filled(rect, 4.0, body);
    let edge = Rect::from_min_size(rect.min, vec2(3.0, rect.height()));
    ui.painter().rect_filled(edge, 1.5, color);
    let text = if response.hovered() { theme::TEXT } else { theme::TEXT_WEAK };
    cut_text(ui, rect.min + vec2(10.0, 2.0), rect.width() - 12.0, stage_name(stage), text);
    response
}

/// The card of the selected effect, with room for all its knobs.
#[expect(clippy::too_many_arguments, reason = "the state of one frame")]
fn draw_detail(
    ui: &Ui,
    hand: Hand,
    rect: Rect,
    layer: usize,
    links: &[Link],
    selected: Option<&Selected>,
    menus: &EffectMenus,
    bars: &Bars,
    action: &mut Option<Action>,
) {
    let params = hand.params;
    let link = match selected {
        Some(Selected::Link(link)) => link,
        Some(Selected::Limiter) => {
            Card::limiter(&params.limiter, bars.limiter_db).draw(ui, hand, rect, 1);
            return;
        }
        None => {
            ui.painter().rect_filled(rect, theme::CORNER, theme::CARD);
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Nothing here yet. Click an effect on the left to add it.",
                theme::heading(),
                theme::TEXT_WEAK,
            );
            return;
        }
    };

    let settings = &params.layers[layer];
    let name = links.iter().position(|other| other == link).map(|index| names(links).remove(index));
    let card = Card {
        name: name.unwrap_or_default(),
        color: color_of(link.stage()),
        help: help::of(link.stage()),
        power: Some(link.switch(settings)),
        face: link.face(settings),
        moves: params.moves(layer, link),
        reduction_db: bars.reduction(layer, link),
        menu: Some((menus, link.clone())),
    };
    let rows = if card.face.knobs.len() > COLUMNS { KNOB_ROWS } else { 1 };
    let rest = card.draw(ui, Hand { for_copy: link.is_copy(), ..hand }, rect, rows);

    let mut left = rest.left() + 8.0;
    let duplicate = if !params.has_room(layer) {
        FULL
    } else if !bars.has_room_for(params, cost::of(link, settings)) {
        TOO_HEAVY
    } else {
        "Adds a copy with the same settings behind it."
    };
    for (text, hint, wanted) in [
        ("Duplicate", duplicate, Action::Duplicate(link.clone())),
        ("Remove", "Takes the effect out of the chain.", Action::Remove(link.clone())),
    ] {
        let size = vec2(chip_width(ui, text), 20.0);
        let button = Rect::from_min_size(pos2(left, rest.center().y - size.y / 2.0), size);
        left = button.right() + 6.0;
        let response = text_button(ui, button, Id::unique(("detail", text)), text);
        hand.explain(&response, hint);
        if response.clicked() {
            *action = Some(wanted);
        }
    }
    if link.is_copy() {
        ui.painter().text(
            pos2(left + 8.0, rest.center().y),
            Align2::LEFT_CENTER,
            "A copy: the host can't automate it yet",
            theme::small(),
            theme::TEXT_WEAK,
        );
    }
}
