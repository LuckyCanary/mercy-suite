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
    self, Control, Hand, Kind, Origin, Panel, Setting, chip_width, cut_text, draw_cross,
    draw_light, menu_entry, text_button,
};
use super::meters::Bars;
use super::{
    GAP, Group, PAGE_HEIGHT, ROW_WIDTH, curve, echoes, help, keys, squeeze, steps, theme, threshold,
};
use crate::cost;
use crate::dsp::{LAYERS, Stage};
use crate::params::{
    CompressorParams, CopyParams, EffectParams, EightfoldParams, GateParams, LayerParams, Link,
    RestartBy, Subchain, TremoloParams, TremoloType, stage_name,
};

const LIST_WIDTH: f32 = 236.0;
const FIELD_HEIGHT: f32 = 26.0;
const LINE_HEIGHT: f32 = 20.0;
const GROUP_HEIGHT: f32 = 16.0;
/// Rows of knobs on the selected effect's card.
const KNOB_ROWS: usize = 2;
const HEAD_HEIGHT: f32 = 30.0;
const COLUMNS: usize = 7;
/// Between tiles, where the arrows are.
const TILE_GAP: Vec2 = vec2(16.0, 10.0);
const TILE_HEIGHT: f32 = 48.0;
/// For each path that runs below a row of tiles.
const LANE_HEIGHT: f32 = 22.0;
const CHIP_HEIGHT: f32 = 18.0;
const CHIP_GAP: f32 = 10.0;
const PADDING: f32 = 10.0;
/// How long the host may take to switch an effect off.
const LEAVING_SECONDS: f64 = 1.0;

/// How long the page says why it didn't add an effect.
const REFUSED_SECONDS: f64 = 6.0;
const SUBCHAIN: &str =
    "Opens a chain of its own for this effect, which works on nothing but its sound.";
const PATH: &str =
    "Opens the other path. What you add there works beside the chain, up to the next Return.";
const MIX: &str = "How much of the effect and its subchain is blended with the sound before them.";
const FULL: &str = "There is no room for another copy. Remove one first.";
/// Shown while the pointer is on what would add it.
pub const TOO_HEAVY: &str =
    "It may crackle with this one more, going by the load now. You can still add it.";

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
    /// The effect whose subchain is shown instead of the layer's chain.
    inside: [Option<Link>; LAYERS],
    search: String,
    /// Effects that were just switched off to leave the chain, and when. The host takes a
    /// moment to do so, and until then they must not come back for being on.
    leaving: [Vec<(Stage, f64)>; LAYERS],
    /// Since when the page says that there was no room for a copy.
    refused: Option<f64>,
    /// Whether the selected effect was just put somewhere, which may be out of sight.
    reveals: bool,
    /// In seconds, as of this frame.
    now: f64,
}

enum Action {
    Select(Selected),
    Switch(Link),
    Duplicate(Link),
    Remove(Link),
    /// Shows the subchain of an effect, or the whole layer again.
    Open(Option<Link>),
    /// Shows the subchain of the first, with the second selected.
    OpenAt(Link, Link),
    /// Out of its subchain, behind the effect that holds it.
    MoveOut(Link),
    /// To a place among the effects shown.
    Move(Link, usize),
    Add(Stage, usize),
    /// To a place among the effects on the path of a split.
    PutOnPath(Held, Link, usize),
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

    /// Shows the whole chain of a layer again.
    pub fn leave_subchain(&mut self, layer: usize) {
        self.inside[layer] = None;
    }

    /// The effects of one kind in the layer, in playing order.
    fn all_of(params: &EightfoldParams, layer: usize, stage: Stage) -> Vec<Link> {
        let mut links = Self::shown(params, layer);
        links.retain(|link| link.stage() == stage);
        links
    }

    /// The one that is selected, or else the first.
    pub fn next_of(&self, params: &EightfoldParams, layer: usize, stage: Stage) -> Option<Link> {
        let links = Self::all_of(params, layer, stage);
        let is_selected = |link: &&Link| self.is_selected(layer, link);
        links.iter().find(is_selected).or(links.first()).cloned()
    }

    fn is_selected(&self, layer: usize, link: &Link) -> bool {
        matches!(&self.selected[layer], Some(Selected::Link(selected)) if selected == link)
    }

    pub fn shows(&self, layer: usize, stage: Stage) -> bool {
        matches!(&self.selected[layer], Some(Selected::Link(link)) if link.stage() == stage)
    }

    pub fn shows_limiter(&self, layer: usize) -> bool {
        self.selected[layer] == Some(Selected::Limiter)
    }

    pub fn go_to_limiter(&mut self, layer: usize) {
        self.selected[layer] = Some(Selected::Limiter);
    }

    /// Selects an effect wherever it is in the layer. If it shows already, `goes_on` to the next of
    /// its kind. One that is missing is added where it is by default.
    pub fn go_to(&mut self, hand: Hand, layer: usize, stage: Stage, goes_on: bool) {
        let params = hand.params;
        let links = Self::all_of(params, layer, stage);
        if links.is_empty() {
            let rank = |stage: Stage| Stage::ALL.iter().position(|other| *other == stage);
            let shown = level(params, layer, &Self::shown(params, layer), None);
            let behind = shown.iter().position(|link| rank(link.stage()) > rank(stage));
            let to = behind.unwrap_or(shown.len());
            self.inside[layer] = None;
            self.act(hand, layer, &shown, Action::Add(stage, to));
            return;
        }
        let place = links.iter().position(|link| self.is_selected(layer, link));
        let next = place.map_or(0, |place| (place + usize::from(goes_on)) % links.len());
        self.select(params, layer, links[next].clone());
    }

    /// Shows an effect wherever it is in the layer.
    pub fn select(&mut self, params: &EightfoldParams, layer: usize, link: Link) {
        // Those on the path of a split show with the whole layer.
        let holder = params.subchain_with(layer, &link).map(|subchain| subchain.holder);
        self.inside[layer] = holder.filter(|holder| holder.stage() != Stage::Split);
        self.selected[layer] = Some(Selected::Link(link));
        self.reveals = true;
    }

    /// Takes the first effects out of the chain that a new sound for the layer doesn't use.
    pub fn keep_only(&mut self, params: &EightfoldParams, layer: usize, used: &[Stage]) {
        self.leaving[layer].clear();
        for stage in Stage::ALL.into_iter().filter(|stage| !used.contains(stage)) {
            params.show(layer, stage, false);
            self.leaving[layer].push((stage, self.now));
        }
    }

    /// The effects in use, in playing order, each with its subchain behind it.
    fn shown(params: &EightfoldParams, layer: usize) -> Vec<Link> {
        let mut links = params.links(layer);
        links.retain(|link| match link {
            Link::First(stage) => {
                params.is_shown(layer, *stage) || !params.members(layer, link).is_empty()
            }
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
        let all = Self::shown(params, layer);
        let inside = self.inside[layer]
            .take()
            .filter(|holder| all.contains(holder) && params.subchain_with(layer, holder).is_none());
        let links = level(params, layer, &all, inside.as_ref());
        let names = names(&all);
        let name = |link: &Link| {
            all.iter().position(|other| other == link).map_or("", |index| names[index].as_str())
        };
        // The effects on a path can be selected where its split is shown.
        let path_of = |link: &Link| {
            let holder = params.subchain_with(layer, link)?.holder;
            (holder.stage() == Stage::Split && links.contains(&holder)).then_some(holder)
        };
        let selected = match self.selected[layer].take() {
            Some(Selected::Link(link)) if !links.contains(&link) && path_of(&link).is_none() => {
                None
            }
            before => before,
        }
        .or_else(|| links.first().cloned().map(Selected::Link));

        // Tiles that need more room get what the card has to spare.
        let settings = &params.layers[layer];
        let turns: Vec<Turn> = match inside {
            Some(_) => Vec::new(),
            None => links.iter().map(|link| Turn::of(link, settings)).collect(),
        };
        let grid = Grid::new(top_left, links.len() + 1, links.len(), &routes(&turns));
        let needed = HEAD_HEIGHT + 4.0 + grid.height() + PADDING;
        let most = PAGE_HEIGHT - cards::height(KNOB_ROWS) - GAP;
        let rows = match &selected {
            Some(Selected::Link(link)) => knob_rows(link.face(settings).knobs.len()),
            _ => 1,
        };
        let height = needed.clamp(most, PAGE_HEIGHT - cards::height(rows) - GAP);

        let mut action = None;
        let mut held = None;
        let list = Rect::from_min_size(top_left, vec2(LIST_WIDTH, PAGE_HEIGHT));
        let area =
            Rect::from_min_size(top_left + vec2(LIST_WIDTH + GAP, 0.0), vec2(CHAIN_WIDTH, height));
        // New effects go behind the selected one, where the eye already is.
        let on_path = match &selected {
            Some(Selected::Link(link)) if inside.is_none() => path_of(link).map(|holder| {
                let members = params.members(layer, &holder);
                let place = members.iter().position(|copy| Link::Copy(copy.knobs.clone()) == *link);
                (holder, place.map_or(0, |place| place + 1))
            }),
            _ => None,
        };
        let next = match &selected {
            Some(Selected::Link(link)) => {
                let link = on_path.as_ref().map_or(link, |(holder, _)| holder);
                links.iter().position(|other| other == link).map_or(0, |index| index + 1)
            }
            _ => links.len(),
        };
        // Why adding one more would fail or be too much, or what the effect does.
        let hint = |stage: Stage| {
            let adds_copy =
                inside.is_some() || on_path.is_some() || links.contains(&Link::First(stage));
            if adds_copy && !params.has_room(layer, 1) {
                FULL
            } else if !bars.has_room_for(params, cost::of_stage(stage)) {
                TOO_HEAVY
            } else {
                help::of(stage).about
            }
        };
        self.draw_list(ui, hand, list, inside.is_some(), next, &hint, &mut held, &mut action);
        if let (Some(Action::Add(stage, _)), Some((holder, place))) = (&action, on_path)
            && goes_on_paths(*stage)
        {
            action = Some(Action::PutOnPath(Held::New(*stage), holder, place));
        }
        let shown = Shown { links: &links, name: &name, inside: inside.as_ref() };
        self.draw_tiles(ui, hand, area, layer, &shown, selected.as_ref(), bars, held, &mut action);

        let detail = Rect::from_min_max(
            area.left_bottom() + vec2(0.0, GAP),
            list.right_bottom() + vec2(CHAIN_WIDTH + GAP, 0.0),
        );
        draw_detail(ui, hand, detail, layer, &shown, selected.as_ref(), menus, bars, &mut action);
        self.reveals = false;
        self.selected[layer] = selected;
        self.inside[layer] = inside;
        if let Some(action) = action {
            self.act(hand, layer, &links, action);
        }
    }

    /// Every effect there is, by group.
    #[expect(clippy::too_many_arguments, reason = "the state of one frame")]
    fn draw_list(
        &mut self,
        ui: &mut Ui,
        hand: Hand,
        rect: Rect,
        is_inside: bool,
        next: usize,
        hint: &dyn Fn(Stage) -> &'static str,
        held: &mut Option<(Held, Pos2, bool)>,
        action: &mut Option<Action>,
    ) {
        hand.notes.mark(rect, "Effects");
        ui.painter().rect_filled(rect, theme::CORNER, theme::CARD);
        let inner = rect.shrink(8.0);
        let field = Rect::from_min_size(inner.min, vec2(inner.width(), FIELD_HEIGHT));
        let search = ui.put(
            field,
            TextEdit::singleline(&mut self.search)
                .hint_text("Add effect")
                .align(Align2::LEFT_CENTER),
        );
        let words = self.search.to_lowercase();
        // A path holds no paths of its own. Another split in the chain gives one more.
        let matches = |stage: &Stage| {
            (!is_inside || goes_on_paths(*stage))
                && (stage_name(*stage).to_lowercase().contains(words.trim())
                    || also_called(*stage).contains(words.trim()))
        };
        if search.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
            let first = Group::ALL.iter().flat_map(|group| group.stages()).copied().find(matches);
            if let Some(stage) = first.filter(|_| !words.trim().is_empty()) {
                *action = Some(Action::Add(stage, next));
                self.search.clear();
            }
        }

        let below = Rect::from_min_max(inner.min + vec2(0.0, FIELD_HEIGHT + 6.0), inner.max);
        ui.scope_builder(UiBuilder::new().max_rect(below), |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ScrollArea::vertical().id_salt("effects").auto_shrink(false).show(ui, |ui| {
                for group in Group::ALL {
                    let stages: Vec<Stage> =
                        group.stages().iter().copied().filter(&matches).collect();
                    if stages.is_empty() {
                        continue;
                    }
                    let (heading, _) =
                        ui.allocate_exact_size(vec2(below.width(), GROUP_HEIGHT), Sense::hover());
                    ui.painter().text(
                        heading.left_center() + vec2(2.0, 1.0),
                        Align2::LEFT_CENTER,
                        group.name(),
                        theme::small(),
                        group.color(),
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
                                draw_entry(ui, entry, *stage, group.color(), next, held, action);
                            let is_on = response.hovered() || response.dragged();
                            let text = if is_on { hint(*stage) } else { help::of(*stage).about };
                            let name = stage_name(*stage);
                            hand.notes.help.set(Some(help::of(*stage)));
                            hand.notes.point(&response, Kind::Entry, name, text);
                            hand.notes.help.set(None);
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
        shown: &Shown,
        selected: Option<&Selected>,
        bars: &Bars,
        mut held: Option<(Held, Pos2, bool)>,
        action: &mut Option<Action>,
    ) {
        let Shown { links, name, inside } = *shown;
        hand.notes.mark(rect, "Tiles");
        ui.painter().rect_filled(rect, theme::CORNER, theme::CARD);
        let mut head = pos2(rect.left() + 14.0, rect.top() + HEAD_HEIGHT / 2.0 + 2.0);
        let mut title = format!("Layer {}", layer + 1);
        if let Some(holder) = inside {
            let text = format!("Back to layer {}", layer + 1);
            let size = vec2(chip_width(ui, &text), 20.0);
            let button = Rect::from_min_size(pos2(rect.left() + PADDING, head.y - 10.0), size);
            let response = text_button(ui, button, Id::unique("leave subchain"), &text);
            hand.explain(&response, "Shows the whole chain again. The subchain plays on.");
            if response.clicked() {
                *action = Some(Action::Open(None));
            }
            head.x = button.right() + 14.0;
            title = match holder.stage() {
                Stage::Split => format!("Other path of {}", name(holder)),
                _ => format!("Inside {}", name(holder)),
            };
            draw_mix(ui, hand, rect, layer, holder);
        }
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
        } else if inside.is_some() && links.len() == 1 {
            ("Click an effect on the left to add it here.", theme::TEXT_WEAK)
        } else if inside.is_some_and(|holder| holder.stage() == Stage::Split) {
            ("These run beside the chain, up to the next Return.", theme::TEXT_WEAK)
        } else if inside.is_some() {
            ("These only work on the sound that comes from the first.", theme::TEXT_WEAK)
        } else if hand.params.layers[layer].mix.on.value() {
            (
                "Click an effect to turn its knobs, drag it to move it, double-click it for its subchain.",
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
                let settings = &hand.params.layers[layer];
                let turn = |link: &Link| match inside {
                    None => Turn::of(link, settings),
                    Some(_) => Turn::None,
                };
                // Where the pointer is goes by the tiles at rest, which stay put during a drag.
                let resting = routes(&links.iter().map(turn).collect::<Vec<_>>());
                let slots = links.len() + usize::from(held.is_some()) + 1;
                let grid = Grid::new(origin, slots, links.len(), &resting);
                // Inside a subchain its holder stays in front.
                let fixed = usize::from(inside.is_some());
                ui.allocate_exact_size(vec2(inner.width(), grid.height()), Sense::hover());

                for (index, link) in links.iter().enumerate() {
                    let place = grid.tile(index);
                    let response = ui.interact(place, link_id(link), Sense::click_and_drag());
                    let about = help::of(link.stage());
                    hand.notes.help.set(Some(about));
                    hand.notes.point(&response, Kind::Tile, stage_name(link.stage()), about.about);
                    hand.notes.help.set(None);
                    if response.clicked() {
                        *action = Some(Action::Select(Selected::Link(link.clone())));
                    }
                    if response.double_clicked()
                        && inside.is_none()
                        && link.stage() != Stage::Return
                    {
                        *action = Some(Action::Open(Some(link.clone())));
                    }
                    if let Some(pointer) = response.interact_pointer_pos()
                        && (response.dragged() || response.drag_stopped())
                        && index >= fixed
                    {
                        held = Some((Held::Link(link.clone()), pointer, response.drag_stopped()));
                    }
                    let on = link.switch(settings).value();
                    let place = match (inside, index < fixed) {
                        (None, _) => Place::Layer,
                        (_, true) => Place::Holder,
                        _ => Place::Subchain,
                    };
                    response.context_menu(|ui| draw_menu(ui, link, on, place, action));
                }

                // The paths at rest, with the effects on them.
                let mut lanes = Vec::new();
                for route in &resting {
                    let holder = &links[route.from];
                    let spans = grid.spans(route, links.len());
                    let chips = path_chips(ui, hand, layer, name, holder, &spans, None);
                    for chip in &chips {
                        let Some(link) = &chip.link else {
                            let id = link_id(holder).with("path");
                            let response = ui.interact(chip.place, id, Sense::click());
                            hand.explain(&response, PATH);
                            if response.clicked() {
                                *action = Some(Action::Open(Some(holder.clone())));
                            }
                            continue;
                        };
                        let sense = Sense::click_and_drag();
                        let response = ui.interact(chip.place, link_id(link), sense);
                        let about = help::of(link.stage());
                        hand.notes.help.set(Some(about));
                        let stage = stage_name(link.stage());
                        hand.notes.point(&response, Kind::Tile, stage, about.about);
                        hand.notes.help.set(None);
                        if response.clicked() {
                            *action = Some(Action::Select(Selected::Link(link.clone())));
                        }
                        if response.double_clicked() {
                            *action = Some(Action::OpenAt(holder.clone(), link.clone()));
                        }
                        if let Some(pointer) = response.interact_pointer_pos()
                            && (response.dragged() || response.drag_stopped())
                        {
                            let dropped = response.drag_stopped();
                            held = Some((Held::Link(link.clone()), pointer, dropped));
                        }
                        response.context_menu(|ui| {
                            draw_menu(ui, link, chip.on, Place::Path(holder), action);
                        });
                    }
                    lanes.push((holder, spans, chips));
                }
                if self.reveals
                    && let Some(Selected::Link(link)) = selected
                {
                    let mut chips = lanes.iter().flat_map(|(.., chips)| chips);
                    let chip = chips.find(|chip| chip.link.as_ref() == Some(link));
                    let tile = links.iter().position(|other| other == link);
                    let place = chip.map(|chip| chip.place);
                    if let Some(place) = place.or_else(|| Some(grid.tile(tile?))) {
                        ui.scroll_to_rect(place.expand(6.0), None);
                    }
                }

                // The path the pointer is on with something for it, and the place there.
                let target = held.as_ref().and_then(|(what, pointer, _)| {
                    let goes = match what {
                        Held::New(stage) => goes_on_paths(*stage),
                        Held::Link(link) => {
                            goes_on_paths(link.stage())
                                && hand.params.members(layer, link).is_empty()
                        }
                    };
                    let is_on = |span: &&Span| span.area().contains(*pointer);
                    let (holder, spans, chips) = lanes
                        .iter()
                        .filter(|_| goes && rect.contains(*pointer))
                        .find(|(_, spans, _)| spans.iter().any(|span| is_on(&span)))?;
                    let y = spans.iter().find(is_on)?.y;
                    let is_before = |chip: &&Chip| {
                        let at = chip.place.center();
                        at.y < y - 1.0 || (at.y < y + 1.0 && at.x < pointer.x)
                    };
                    let is_other = |chip: &&Chip| match (what, &chip.link) {
                        (Held::Link(link), Some(other)) => link != other,
                        (_, other) => other.is_some(),
                    };
                    let place = if chips.iter().all(|chip| chip.link.is_none()) {
                        // Behind those that one chip stands for.
                        hand.params.members(layer, holder).len()
                    } else {
                        chips.iter().filter(is_other).filter(is_before).count()
                    };
                    Some((*holder, place))
                });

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
                    if let Some((holder, place)) = target {
                        if *dropped {
                            *action = Some(Action::PutOnPath(what.clone(), holder.clone(), place));
                        }
                    } else {
                        let to = grid.nearest(*pointer, order.len() + 1).max(fixed);
                        if *dropped {
                            *action = Some(match what {
                                Held::Link(link) => Action::Move(link.clone(), to),
                                Held::New(stage) => Action::Add(*stage, to),
                            });
                        }
                        order.insert(to, None);
                    }
                }

                // The one held is drawn as if it was dropped already, with its path.
                let turns: Vec<Turn> = order
                    .iter()
                    .map(|of| match (of, &held) {
                        (Some(of), _) => turn(&links[*of]),
                        (None, Some((Held::Link(link), ..))) => turn(link),
                        (None, Some((Held::New(stage), ..))) if inside.is_none() => {
                            Turn::of_new(*stage)
                        }
                        _ => Turn::None,
                    })
                    .collect();
                let routes = routes(&turns);
                let grid = Grid::new(origin, order.len() + 1, order.len(), &routes);
                for route in &routes {
                    let holder = match (order[route.from], &held) {
                        (Some(of), _) => Some(&links[of]),
                        (None, Some((Held::Link(link), ..))) => Some(link),
                        _ => None,
                    };
                    let place = target.filter(|(on, _)| Some(*on) == holder).map(|(_, at)| at);
                    let is_picked = place.is_some()
                        || matches!(selected, Some(Selected::Link(link)) if Some(link) == holder);
                    let spans = grid.spans(route, order.len());
                    draw_route(ui, &grid, route, &spans, order.len(), is_picked);
                    let Some(holder) = holder else { continue };
                    let moving = held.as_ref().map(|(what, ..)| (what, place));
                    for chip in path_chips(ui, hand, layer, name, holder, &spans, moving) {
                        let is_selected = matches!(
                            selected,
                            Some(Selected::Link(link)) if Some(link) == chip.link.as_ref()
                        );
                        let is_hovered = held.is_none() && ui.rect_contains_pointer(chip.place);
                        chip.draw(ui, is_selected, is_hovered);
                    }
                }
                for (index, of) in order.iter().enumerate() {
                    let place = grid.tile(index);
                    draw_cable(ui, &grid, index);
                    let Some(of) = of else {
                        let outline = Stroke::new(1.5, theme::ACCENT);
                        ui.painter().rect_stroke(place, 6.0, outline, StrokeKind::Inside);
                        continue;
                    };
                    let link = &links[*of];
                    let look = Look {
                        name: name(link),
                        color: if left_out(link) { theme::WARNING } else { color_of(link.stage()) },
                        on: link.switch(settings).value(),
                        selected: matches!(selected, Some(Selected::Link(other)) if other == link),
                        hovered: held.is_none() && ui.rect_contains_pointer(place),
                    };
                    let members = hand.params.members(layer, link);
                    let holds = !members.is_empty() && inside.is_none();
                    // The effects of a path are on its lane.
                    let has_lane = routes.iter().any(|route| route.from == index);
                    if holds && !has_lane {
                        // Another tile that looks out from under it.
                        let under = place.shrink2(vec2(6.0, 0.0)).translate(vec2(0.0, 3.0));
                        ui.painter().rect_filled(
                            under,
                            6.0,
                            theme::dim_unless(look.on, look.color).gamma_multiply(0.6),
                        );
                    }
                    look.draw(ui.painter(), place);
                    if holds && !has_lane && !look.hovered {
                        let members: Vec<&str> = members
                            .iter()
                            .map(|copy| name(&Link::Copy(copy.knobs.clone())))
                            .collect();
                        cut_text(
                            ui,
                            place.min + vec2(28.0, 6.0),
                            TILE.x - 34.0,
                            &format!("+ {}", members.join(", ")),
                            theme::dim_unless(look.on, look.color),
                        );
                    }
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
                    if look.hovered && *of >= fixed {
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

                if let Some((what, pointer, false)) = &held {
                    // Above everything, also outside the chain.
                    let (name, stage) = match what {
                        Held::Link(link) => (name(link), link.stage()),
                        Held::New(stage) => (stage_name(*stage), *stage),
                    };
                    let top = LayerId::new(Order::Tooltip, Id::unique("held effect"));
                    let look = Look {
                        name,
                        color: color_of(stage),
                        on: true,
                        selected: true,
                        hovered: true,
                    };
                    look.draw(&ui.ctx().layer_painter(top), Rect::from_center_size(*pointer, TILE));
                }
                if inside.is_some() {
                    return;
                }
                let limiter = grid.tile(order.len());
                draw_cable(ui, &grid, order.len());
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
                    color: Group::Dynamics.color(),
                    on: on.value(),
                    selected: selected == Some(&Selected::Limiter),
                    hovered: response.hovered(),
                };
                look.draw(ui.painter(), limiter);
                let light = Rect::from_min_size(limiter.min + Vec2::splat(2.0), Vec2::splat(22.0));
                let panel = Panel { ui, hand, color: look.color, on: true };
                panel.light(light.translate(vec2(2.0, 0.0)), Setting::from(on), None);
            });
        });
    }

    fn act(&mut self, hand: Hand, layer: usize, shown: &[Link], action: Action) {
        let params = hand.params;
        let inside = self.inside[layer].clone();
        // An effect on a path is looked after there, also where the whole layer is shown.
        let around = match &action {
            Action::Duplicate(link) | Action::Remove(link) => params.subchain_with(layer, link),
            _ => None,
        };
        let around = around.map(|subchain| subchain.holder).or_else(|| inside.clone());
        let shown = &match around {
            Some(_) => level(params, layer, &Self::shown(params, layer), around.as_ref()),
            None => shown.to_vec(),
        };
        let more = match &action {
            Action::Duplicate(link) => 1 + params.members(layer, link).len(),
            Action::Add(stage, _) => {
                usize::from(inside.is_some() || shown.contains(&Link::First(*stage)))
            }
            Action::PutOnPath(Held::New(_) | Held::Link(Link::First(_)), ..) => 1,
            _ => 0,
        };
        self.refused = None;
        if more > 0 && !params.has_room(layer, more) {
            self.refused = Some(self.now);
            return;
        }
        let spot = Spot { layer, shown, inside: around.as_ref() };
        self.reveals = !matches!(action, Action::Select(_) | Action::Switch(_));
        match action {
            Action::Select(selected) => self.selected[layer] = Some(selected),
            Action::Open(holder) => {
                if let Some(link) = holder.clone().or(inside) {
                    self.selected[layer] = Some(Selected::Link(link));
                }
                self.inside[layer] = holder;
            }
            Action::OpenAt(holder, member) => {
                self.selected[layer] = Some(Selected::Link(member));
                self.inside[layer] = Some(holder);
            }
            Action::Switch(link) => {
                let switch = link.switch(&params.layers[layer]);
                let hand = Hand { for_copy: link.is_copy(), ..hand };
                hand.change(switch.into(), if switch.value() { 0.0 } else { 1.0 });
            }
            Action::Duplicate(link) => {
                let copy = link.duplicate(&params.layers[layer]);
                let at = shown.iter().position(|other| *other == link).map_or(0, |at| at + 1);
                let mut twins = vec![(link.clone(), copy.clone())];
                let mut members = Vec::new();
                let mut subchain = None;
                for member in params.members(layer, &link) {
                    let from = Link::Copy(member.knobs.clone());
                    let twin = from.duplicate(&params.layers[layer]);
                    let blend = member.within.map_or(1.0, |within| within.blend.value());
                    let own = subchain.get_or_insert_with(|| Subchain::new(copy.clone(), blend));
                    if let Link::Copy(knobs) = &twin {
                        members.push(CopyParams::new_within(knobs.clone(), own.clone()));
                    }
                    twins.push((from, twin));
                }
                spot.place(hand, &copy, at, members, &twins);
                self.selected[layer] = Some(Selected::Link(copy));
            }
            Action::Remove(link) => {
                let at = shown.iter().position(|other| *other == link).unwrap_or(0);
                let neighbour = shown.get(at + 1).or_else(|| shown.get(at.checked_sub(1)?));
                if self.selected[layer] == Some(Selected::Link(link.clone())) {
                    self.selected[layer] = neighbour.cloned().map(Selected::Link);
                }
                self.take_out(hand, layer, &link);
            }
            Action::Move(link, to) => spot.place(hand, &link, to, Vec::new(), &[]),
            Action::MoveOut(link) => {
                let shown = level(params, layer, &Self::shown(params, layer), None);
                let holder = params.subchain_with(layer, &link).map(|subchain| subchain.holder);
                let holder = shown.iter().position(|other| Some(other) == holder.as_ref());
                let spot = Spot { layer, shown: &shown, inside: None };
                spot.place(hand, &link, holder.map_or(0, |at| at + 1), Vec::new(), &[]);
                self.inside[layer] = None;
                self.selected[layer] = Some(Selected::Link(link));
            }
            Action::Add(stage, to) => {
                let first = Link::First(stage);
                let is_copy = inside.is_some() || shown.contains(&first);
                let link = if is_copy { Link::new_copy(stage) } else { first };
                spot.place(hand, &link, to, Vec::new(), &[]);
                if !link.is_copy() {
                    self.leaving[layer].retain(|(other, _)| *other != stage);
                    params.show(layer, stage, true);
                    hand.change(params.layers[layer].switch(stage).into(), 1.0);
                }
                self.selected[layer] = Some(Selected::Link(link));
            }
            Action::PutOnPath(what, holder, place) => {
                let first = match &what {
                    Held::Link(link) if !link.is_copy() => Some(link),
                    _ => None,
                };
                let link = match &what {
                    Held::New(stage) => Link::new_copy(*stage),
                    // Paths hold nothing but copies, so one takes the place of the first.
                    Held::Link(link) if first.is_some() => link.duplicate(&params.layers[layer]),
                    Held::Link(link) => link.clone(),
                };
                let twins: Vec<(Link, Link)> =
                    first.map(|first| (first.clone(), link.clone())).into_iter().collect();
                let spot = Spot { layer, shown, inside: Some(&holder) };
                spot.place(hand, &link, place + 1, Vec::new(), &twins);
                if let Some(first) = first {
                    self.take_out(hand, layer, first);
                }
                self.selected[layer] = Some(Selected::Link(link));
            }
        }
    }

    /// Takes an effect out of the layer, along with its subchain.
    fn take_out(&mut self, hand: Hand, layer: usize, link: &Link) {
        let params = hand.params;
        if let Link::First(stage) = link {
            params.show(layer, *stage, false);
            let switch = params.layers[layer].switch(*stage);
            if switch.value() {
                self.leaving[layer].push((*stage, self.now));
                hand.change(switch.into(), 0.0);
            }
        }
        params.remove(layer, link);
        hand.mark_edit();
    }
}

/// Whether an effect can be on a path, which has no paths of its own.
fn goes_on_paths(stage: Stage) -> bool {
    !matches!(stage, Stage::Split | Stage::Return)
}

/// Where an effect is shown.
#[derive(Clone, Copy)]
enum Place<'a> {
    Layer,
    /// In front of its own subchain.
    Holder,
    Subchain,
    /// On the cable of this split.
    Path(&'a Link),
}

fn draw_menu(ui: &mut Ui, link: &Link, on: bool, place: Place, action: &mut Option<Action>) {
    if menu_entry(ui, if on { "Switch off" } else { "Switch on" }) {
        *action = Some(Action::Switch(link.clone()));
    }
    let open = match place {
        Place::Layer if link.stage() == Stage::Split => {
            Some(("Open other path", Action::Open(Some(link.clone()))))
        }
        Place::Layer if link.stage() != Stage::Return => {
            Some(("Open subchain", Action::Open(Some(link.clone()))))
        }
        Place::Path(holder) => {
            Some(("Open this path", Action::OpenAt(holder.clone(), link.clone())))
        }
        _ => None,
    };
    if let Some((text, open)) = open
        && menu_entry(ui, text)
    {
        *action = Some(open);
    }
    let out = match place {
        Place::Holder => return,
        Place::Layer => None,
        Place::Subchain => Some("Move out of the subchain"),
        Place::Path(_) => Some("Move to the chain"),
    };
    if out.is_some_and(|text| menu_entry(ui, text)) {
        *action = Some(Action::MoveOut(link.clone()));
    }
    if menu_entry(ui, "Duplicate") {
        *action = Some(Action::Duplicate(link.clone()));
    }
    if menu_entry(ui, "Remove") {
        *action = Some(Action::Remove(link.clone()));
    }
}

/// What the page shows of a layer.
#[derive(Clone, Copy)]
struct Shown<'a> {
    links: &'a [Link],
    name: &'a dyn Fn(&Link) -> &'a str,
    inside: Option<&'a Link>,
}

/// The effects beside each other: those of the layer itself, or a holder and its subchain.
fn level(params: &EightfoldParams, layer: usize, all: &[Link], inside: Option<&Link>) -> Vec<Link> {
    let is_here = |link: &&Link| {
        let subchain = params.subchain_with(layer, link);
        match inside {
            Some(holder) => {
                *link == holder || subchain.is_some_and(|within| within.holder == *holder)
            }
            None => subchain.is_none(),
        }
    };
    all.iter().filter(is_here).cloned().collect()
}

/// Where effects are put: in a layer, or in the subchain of the first of those shown.
struct Spot<'a> {
    layer: usize,
    shown: &'a [Link],
    inside: Option<&'a Link>,
}

impl Spot<'_> {
    /// Puts an effect at a place among those shown, whether it was in the chain before or not. All
    /// others, also those not in use, stay in the order they were in. `members` come along in its
    /// subchain, and whatever moves the first of two `twins` moves the second too.
    fn place(
        &self,
        hand: Hand,
        link: &Link,
        to: usize,
        members: Vec<CopyParams>,
        twins: &[(Link, Link)],
    ) {
        let params = hand.params;
        let before = params.copies(self.layer);
        let mut copies = match self.inside {
            Some(holder) => place_inside(&before, holder, link, to),
            None => self.place_in_layer(hand, &before, link, to),
        };
        copies.extend(members);
        let same = |(a, b): (&CopyParams, &CopyParams)| {
            let holder = |copy: &CopyParams| copy.within.as_ref().map(|own| own.holder.clone());
            Arc::ptr_eq(&a.knobs, &b.knobs) && a.after == b.after && holder(a) == holder(b)
        };
        if before.len() != copies.len() || !before.iter().zip(&copies).all(same) {
            params.set_copies_with_twins(self.layer, copies, twins);
            hand.mark_edit();
        }
    }

    fn place_in_layer(
        &self,
        hand: Hand,
        before: &[CopyParams],
        link: &Link,
        to: usize,
    ) -> Vec<CopyParams> {
        let params = hand.params;
        let mut links = level(params, self.layer, &params.links(self.layer), None);
        links.retain(|other| other != link);
        let others: Vec<&Link> = self.shown.iter().filter(|other| *other != link).collect();
        let find = |other: &Link| links.iter().position(|found| found == other);
        let at = match to.checked_sub(1).and_then(|before| others.get(before)) {
            Some(before) => find(before).map(|at| at + 1),
            None => others.first().and_then(|first| find(first)),
        };
        links.insert(at.unwrap_or(links.len()), link.clone());

        let mut copies = Vec::new();
        let mut after = None;
        let mut index = 0;
        for link in links {
            match link {
                Link::First(stage) => {
                    let place = params.layers[self.layer].places.of(stage);
                    if place.value() != index {
                        hand.change(place.into(), place.preview_normalized(index));
                    }
                    after = Some(stage);
                    index += 1;
                }
                Link::Copy(knobs) => {
                    let known = before.iter().find(|copy| Arc::ptr_eq(&copy.knobs, &knobs));
                    let known = known.cloned();
                    let mut copy = known.unwrap_or_else(|| CopyParams::new(knobs, after));
                    (copy.after, copy.within) = (after, None);
                    copies.push(copy);
                }
            }
        }
        let stays =
            |copy: &&CopyParams| copy.within.is_some() && Link::Copy(copy.knobs.clone()) != *link;
        copies.extend(before.iter().filter(stays).cloned());
        copies
    }
}

/// The copies of a layer with one of them at a place in the subchain of a holder, which is itself
/// at the first place.
fn place_inside(before: &[CopyParams], holder: &Link, link: &Link, to: usize) -> Vec<CopyParams> {
    let Link::Copy(knobs) = link else { return before.to_vec() };
    let is_it = |copy: &CopyParams| Arc::ptr_eq(&copy.knobs, knobs);
    let known = before.iter().find(|copy| copy.is_within(holder));
    let subchain = known.and_then(|copy| copy.within.clone());
    let subchain = subchain.unwrap_or_else(|| Subchain::new(holder.clone(), 1.0));
    let copy = before.iter().find(|copy| is_it(copy)).cloned();
    let copy = match copy {
        // It may come from the layer or another subchain.
        Some(mut copy) => {
            (copy.after, copy.within) = (None, Some(subchain));
            copy
        }
        None => CopyParams::new_within(knobs.clone(), subchain),
    };
    let others = before.iter().filter(|copy| !is_it(copy)).cloned();
    let (mut members, mut copies): (Vec<_>, Vec<_>) =
        others.partition(|copy| copy.is_within(holder));
    members.insert(to.saturating_sub(1).min(members.len()), copy);
    copies.extend(members);
    copies
}

/// How much of a holder and its subchain is heard: the holder's own mix, or the subchain's.
fn draw_mix(ui: &Ui, hand: Hand, area: Rect, layer: usize, holder: &Link) {
    let settings = &hand.params.layers[layer];
    let face = holder.face(settings);
    let members = hand.params.members(layer, holder);
    let subchain = members.first().and_then(|copy| copy.within.as_ref());
    let own = face.knobs.iter().find(|knob| knob.label == "Mix");
    let (setting, for_copy) = match (own, subchain) {
        (Some(mix), _) => (mix.setting, holder.is_copy()),
        (None, Some(subchain)) => (Setting::from(&*subchain.blend), true),
        // Nothing to blend yet.
        (None, None) => return,
    };
    let place = Rect::from_min_size(
        pos2(area.right() - PADDING - 130.0, area.top() + 6.0),
        vec2(130.0, 22.0),
    );
    let panel = Panel {
        ui,
        hand: Hand { for_copy, ..hand },
        color: color_of(holder.stage()),
        on: holder.switch(settings).value(),
    };
    let control = Control { label: "Mix", setting, origin: Origin::Minimum };
    panel.slider(setting.id().with("subchain"), place, control, MIX);
}

pub fn color_of(stage: Stage) -> Color32 {
    let group = Group::ALL.into_iter().find(|group| group.stages().contains(&stage));
    group.map_or(theme::ACCENT, Group::color)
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

/// What an effect does to the paths beside the chain.
#[derive(Clone, Copy)]
enum Turn {
    None,
    Split,
    Return { last_only: bool },
}

impl Turn {
    fn of(link: &Link, layer: &LayerParams) -> Self {
        if !link.switch(layer).value() {
            return Self::None;
        }
        match (link.stage(), link) {
            (Stage::Split, _) => Self::Split,
            (Stage::Return, Link::First(_)) => {
                Self::Return { last_only: layer.rejoin.last_only.value() }
            }
            (Stage::Return, Link::Copy(knobs)) => match &**knobs {
                EffectParams::Return(knobs) => Self::Return { last_only: knobs.last_only.value() },
                _ => Self::None,
            },
            _ => Self::None,
        }
    }

    fn of_new(stage: Stage) -> Self {
        match stage {
            Stage::Split => Self::Split,
            Stage::Return => Self::Return { last_only: false },
            _ => Self::None,
        }
    }
}

/// A path beside the chain, by the places of the tiles where it leaves and comes back.
#[derive(Debug, PartialEq)]
struct Route {
    from: usize,
    /// None for the end of the layer.
    to: Option<usize>,
    /// How many lanes are between it and the tiles: those of the paths that start and end within.
    lane: usize,
}

/// The paths as `route` in `layer.rs` leads them: those split off later come back first.
fn routes(turns: &[Turn]) -> Vec<Route> {
    let mut routes: Vec<Route> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let close = |routes: &mut Vec<Route>, open: &mut Vec<usize>, to, most| {
        for _ in 0..most {
            let Some(route) = open.pop() else { break };
            routes[route].to = to;
            if let Some(around) = open.last() {
                routes[*around].lane = routes[*around].lane.max(routes[route].lane + 1);
            }
        }
    };
    for (index, turn) in turns.iter().enumerate() {
        match turn {
            Turn::None => {}
            Turn::Split => {
                open.push(routes.len());
                routes.push(Route { from: index, to: None, lane: 0 });
            }
            Turn::Return { last_only } => {
                let most = if *last_only { 1 } else { usize::MAX };
                close(&mut routes, &mut open, Some(index), most);
            }
        }
    }
    close(&mut routes, &mut open, None, usize::MAX);
    routes
}

/// The part of a path below one row of tiles.
struct Span {
    left: f32,
    right: f32,
    y: f32,
}

impl Span {
    /// Where something can be dropped onto the path.
    fn area(&self) -> Rect {
        let half = LANE_HEIGHT / 2.0;
        Rect::from_min_max(pos2(self.left, self.y - half), pos2(self.right, self.y + half))
    }
}

/// Where the tiles go, row by row, with lanes below each row for the paths that pass it.
struct Grid {
    origin: Pos2,
    /// The top of each row, from the origin, and where the next one would be.
    tops: Vec<f32>,
    /// Those of the paths that pass each row, from the tiles down.
    lanes: Vec<Vec<usize>>,
}

impl Grid {
    /// For so many tiles, of which the first `effects` are the layer's.
    fn new(origin: Pos2, tiles: usize, effects: usize, routes: &[Route]) -> Self {
        let mut tops = vec![0.0];
        let mut lanes = Vec::new();
        for row in 0..tiles.div_ceil(COLUMNS) {
            let passes = |route: &&Route| {
                (route.from / COLUMNS..=route.last(effects) / COLUMNS).contains(&row)
            };
            let mut passing: Vec<usize> =
                routes.iter().filter(passes).map(|route| route.lane).collect();
            passing.sort_unstable();
            passing.dedup();
            let below = match passing.len() {
                0 => 0.0,
                count => count as f32 * LANE_HEIGHT + 4.0,
            };
            tops.push(tops[row] + TILE.y + below + TILE_GAP.y);
            lanes.push(passing);
        }
        Self { origin, tops, lanes }
    }

    fn height(&self) -> f32 {
        self.tops.last().map_or(0.0, |end| end - TILE_GAP.y)
    }

    fn tile(&self, index: usize) -> Rect {
        let row = index / COLUMNS;
        let top = self.tops.get(row).or(self.tops.last()).copied().unwrap_or(0.0);
        let left = (index % COLUMNS) as f32 * (TILE.x + TILE_GAP.x);
        Rect::from_min_size(self.origin + vec2(left, top), TILE)
    }

    /// The one of so many places whose tile is closest to the pointer.
    fn nearest(&self, pointer: Pos2, count: usize) -> usize {
        let distance = |index: &usize| self.tile(*index).center().distance_sq(pointer);
        (0..count).min_by(|a, b| distance(a).total_cmp(&distance(b))).unwrap_or(0)
    }

    fn spans(&self, route: &Route, effects: usize) -> Vec<Span> {
        let last = route.last(effects);
        let (first_row, last_row) = (route.from / COLUMNS, last / COLUMNS);
        (first_row..=last_row)
            .map(|row| {
                let start = self.tile(row * COLUMNS);
                let end = self.tile(row * COLUMNS + COLUMNS - 1);
                let left = if row == first_row {
                    self.tile(route.from).center().x
                } else {
                    start.left() - 4.0
                };
                let right = match route.to {
                    _ if row < last_row => end.right() + 3.0,
                    // Beside each other where several come back at once.
                    Some(to) => self.tile(to).center().x + 9.0 * route.lane as f32,
                    None => self.tile(last).right() + 5.0,
                };
                // Rows leave out the lanes that nothing passes on.
                let lane = self.lanes[row].iter().position(|lane| *lane == route.lane);
                let y = start.bottom() + 4.0 + (lane.unwrap_or(0) as f32 + 0.5) * LANE_HEIGHT;
                Span { left, right, y }
            })
            .collect()
    }
}

impl Route {
    /// The last tile it passes, in a layer of so many effects.
    fn last(&self, effects: usize) -> usize {
        self.to.unwrap_or(effects.saturating_sub(1))
    }
}

/// The chain's own cable from the tile before to the one at `index`, also around to a new row.
fn draw_cable(ui: &Ui, grid: &Grid, index: usize) {
    let Some(before) = index.checked_sub(1).map(|before| grid.tile(before)) else { return };
    let place = grid.tile(index);
    let stroke = Stroke::new(2.0, theme::TRACK);
    let from = before.right_center();
    let tip = place.left_center() - vec2(2.0, 0.0);
    let mut points = vec![from];
    if index.is_multiple_of(COLUMNS) {
        let (right, left) = (from.x + 8.0, place.left() - 7.0);
        let between = place.top() - TILE_GAP.y / 2.0;
        points.extend([
            pos2(right, from.y),
            pos2(right, between),
            pos2(left, between),
            pos2(left, tip.y),
        ]);
    }
    points.push(tip);
    ui.painter().add(Shape::line(points, stroke));
    let head = vec![tip - vec2(4.0, 4.0), tip, tip - vec2(4.0, -4.0)];
    ui.painter().add(Shape::line(head, stroke));
}

/// The cable of a path: down from its split, along below the tiles and up to where it comes back.
fn draw_route(
    ui: &Ui,
    grid: &Grid,
    route: &Route,
    spans: &[Span],
    effects: usize,
    is_picked: bool,
) {
    const BEND: f32 = 6.0;
    let color = color_of(Stage::Split);
    let stroke = Stroke::new(if is_picked { 3.0 } else { 2.0 }, color);
    for (index, Span { left, right, y }) in spans.iter().enumerate() {
        let mut points = Vec::new();
        if index == 0 {
            let top = grid.tile(route.from).bottom();
            points.extend([pos2(*left, top), pos2(*left, y - BEND), pos2(left + BEND, *y)]);
        } else {
            points.push(pos2(*left, *y));
        }
        if index + 1 == spans.len() {
            let last = grid.tile(route.last(effects));
            let top = if route.to.is_some() { last.bottom() } else { last.center().y };
            points.extend([pos2(right - BEND, *y), pos2(*right, y - BEND), pos2(*right, top)]);
            match route.to {
                Some(_) => {
                    controls::draw_arrow(ui, pos2(*right, top + 5.0), vec2(0.0, -1.0), color);
                }
                None => {
                    ui.painter().circle_filled(pos2(*right, top), 3.5, color);
                }
            }
        } else {
            points.push(pos2(*right, *y));
        }
        ui.painter().add(Shape::line(points, stroke));
    }
}

/// An effect on the cable of its path, or what stands for all of them.
struct Chip {
    place: Rect,
    text: String,
    color: Color32,
    on: bool,
    /// Whether it shows where the effect held would go.
    is_new: bool,
    /// None for one that opens the path.
    link: Option<Link>,
}

impl Chip {
    fn draw(&self, ui: &Ui, is_selected: bool, is_hovered: bool) {
        let round = CHIP_HEIGHT / 2.0;
        let body = if is_hovered || is_selected { theme::TRACK } else { theme::RAISED };
        ui.painter().rect_filled(self.place, round, body);
        let width = if is_selected { 2.5 } else { 1.5 };
        let color = if self.is_new { theme::ACCENT } else { self.color };
        let edge = Stroke::new(width, theme::dim_unless(self.on, color));
        ui.painter().rect_stroke(self.place, round, edge, StrokeKind::Inside);
        ui.painter().text(
            self.place.center(),
            Align2::CENTER_CENTER,
            &self.text,
            theme::small(),
            if self.on { theme::TEXT } else { theme::TEXT_WEAK },
        );
    }
}

/// The effects on a path, on its cable. What is held is only there if it has a place among them.
fn path_chips<'a>(
    ui: &Ui,
    hand: Hand,
    layer: usize,
    name: &dyn Fn(&Link) -> &'a str,
    holder: &Link,
    spans: &[Span],
    held: Option<(&Held, Option<usize>)>,
) -> Vec<Chip> {
    let settings = &hand.params.layers[layer];
    let chip = |text: String, link: Option<Link>| Chip {
        place: Rect::NOTHING,
        text,
        color: match &link {
            Some(link) if hand.params.is_left_out(layer, link) => theme::WARNING,
            _ => color_of(link.as_ref().map_or(Stage::Split, Link::stage)),
        },
        on: link.as_ref().is_none_or(|link| link.switch(settings).value()),
        is_new: false,
        link,
    };
    let members = hand.params.members(layer, holder);
    let links = members.iter().map(|copy| Link::Copy(copy.knobs.clone()));
    let is_held = |link: &Link| matches!(held, Some((Held::Link(held), _)) if held == link);
    let mut chips: Vec<Chip> = links
        .filter(|link| !is_held(link))
        .map(|link| chip(name(&link).to_owned(), Some(link)))
        .collect();
    let mut is_target = false;
    if let Some((what, Some(place))) = held {
        let text = match what {
            Held::Link(link) => name(link),
            Held::New(stage) => stage_name(*stage),
        };
        is_target = true;
        let new = Chip { is_new: true, ..chip(text.to_owned(), None) };
        chips.insert(place.min(chips.len()), new);
    }
    let count = chips.len();
    if count == 0 {
        chips.push(chip("+ Add".to_owned(), None));
    }
    // Where there is no room for all, one stands for them.
    let short = [format!("{count} effects"), format!("+{count}")];
    let short = short.map(|text| vec![Chip { is_new: is_target, ..chip(text, None) }]);
    for mut chips in std::iter::once(chips).chain(short) {
        let widths: Vec<f32> = chips.iter().map(|chip| chip_width(ui, &chip.text)).collect();
        if let Some(places) = fit_chips(spans, &widths) {
            for (chip, place) in chips.iter_mut().zip(places) {
                chip.place = place;
            }
            return chips;
        }
    }
    Vec::new()
}

/// Places for chips of these widths along a path, or None if they need more room.
fn fit_chips(spans: &[Span], widths: &[f32]) -> Option<Vec<Rect>> {
    const END: f32 = 9.0;
    let mut spans = spans.iter();
    let mut span = spans.next()?;
    let mut left = span.left + END;
    let mut places = Vec::new();
    for width in widths {
        while left + width > span.right - END {
            span = spans.next()?;
            left = span.left + END;
        }
        let min = pos2(left, span.y - CHIP_HEIGHT / 2.0);
        places.push(Rect::from_min_size(min, vec2(*width, CHIP_HEIGHT)));
        left += width + CHIP_GAP;
    }
    Some(places)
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

fn knob_rows(knobs: usize) -> usize {
    if knobs > COLUMNS { KNOB_ROWS } else { 1 }
}

/// The card of the selected effect, with room for all its knobs.
#[expect(clippy::too_many_arguments, reason = "the state of one frame")]
fn draw_detail(
    ui: &Ui,
    hand: Hand,
    rect: Rect,
    layer: usize,
    shown: &Shown,
    selected: Option<&Selected>,
    menus: &EffectMenus,
    bars: &Bars,
    action: &mut Option<Action>,
) {
    hand.notes.mark(rect, "Card");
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
    let card = Card {
        name: (shown.name)(link).to_owned(),
        color: color_of(link.stage()),
        help: help::of(link.stage()),
        power: Some(link.switch(settings)),
        face: link.face(settings),
        moves: params.moves(layer, link),
        reduction_db: bars.reduction(layer, link),
        menu: Some((menus, link.clone())),
    };
    let rows = knob_rows(card.face.knobs.len());
    let own = Hand { for_copy: link.is_copy(), ..hand };
    let rest = card.draw(ui, own, rect, rows);
    let on = link.switch(settings).value();
    let panel = Panel { ui, hand: own, color: card.color, on };
    let aside = card.aside(rect);
    let compressor = |own: &CompressorParams| {
        squeeze::draw(&panel, aside, own, bars.reduction(layer, link).unwrap_or(0.0));
    };
    let gate = |own: &GateParams| {
        let reduction_db = bars.reduction(layer, link).unwrap_or(0.0);
        threshold::draw(&panel, aside, own, bars.gate_heard(layer, link), reduction_db);
    };
    let tremolo = |own: &TremoloParams| {
        if own.kind.value() == TremoloType::Pattern {
            steps::tremolo(&panel, aside, own);
        }
    };
    match link {
        Link::First(Stage::Eq) => curve::draw(&panel, aside, &settings.eq, &bars.spectrum),
        Link::First(Stage::Compressor) => compressor(&settings.compressor),
        Link::First(Stage::Tremolo) => tremolo(&settings.tremolo),
        Link::First(Stage::Autotune) => keys::draw(&panel, aside, &settings.autotune),
        Link::First(Stage::Delay) => echoes::draw(&panel, aside, &settings.delay),
        Link::First(Stage::Gate) => gate(&settings.gate),
        Link::First(Stage::Sequencer) => steps::sequencer(&panel, aside, &settings.sequencer),
        Link::First(_) => {}
        Link::Copy(knobs) => match &**knobs {
            EffectParams::Eq(own) => curve::draw(&panel, aside, own, &bars.spectrum),
            EffectParams::Compressor(own) => compressor(own),
            EffectParams::Tremolo(own) => tremolo(own),
            EffectParams::Autotune(own) => keys::draw(&panel, aside, own),
            EffectParams::Delay(own) => echoes::draw(&panel, aside, own),
            EffectParams::Gate(own) => gate(own),
            EffectParams::Sequencer(own) => steps::sequencer(&panel, aside, own),
            _ => {}
        },
    }

    let mut left = rest.left() + 8.0;
    let members = params.members(layer, link);
    let duplicate = if !params.has_room(layer, 1 + members.len()) {
        FULL
    } else if !bars.has_room_for(params, cost::of(link, settings)) {
        TOO_HEAVY
    } else {
        "Adds a copy with the same settings behind it."
    };
    let mut buttons = Vec::new();
    if shown.inside.is_none() && params.subchain_with(layer, link).is_none() {
        let (what, hint) = match link.stage() {
            Stage::Split => ("Other path", PATH),
            _ => ("Subchain", SUBCHAIN),
        };
        let text = match members.len() {
            0 => what.to_owned(),
            count => format!("{what} +{count}"),
        };
        // Nothing sounds inside a return.
        if link.stage() != Stage::Return {
            buttons.push((what, text, hint, Action::Open(Some(link.clone()))));
        }
    }
    // The holder is looked after where it is one of the chain.
    if shown.inside != Some(link) {
        buttons.push((
            "Duplicate",
            "Duplicate".to_owned(),
            duplicate,
            Action::Duplicate(link.clone()),
        ));
        let hint = "Takes the effect out of the chain.";
        buttons.push(("Remove", "Remove".to_owned(), hint, Action::Remove(link.clone())));
    }
    for (index, (name, text, hint, wanted)) in buttons.into_iter().enumerate() {
        let text = text.as_str();
        let size = vec2(chip_width(ui, text), 20.0);
        let button = Rect::from_min_size(pos2(left, rest.center().y - size.y / 2.0), size);
        left = button.right() + 6.0;
        let response =
            text_button(ui, button, Id::unique(("detail", index, shown.inside.is_some())), text);
        hand.notes.point(&response, Kind::Button, name, hint);
        if response.clicked() {
            *action = Some(wanted);
        }
    }
    let note = if on && waits_for_sidechain(link, settings) && !bars.hears_sidechain() {
        Some(("No sound on the sidechain", theme::WARNING))
    } else {
        link.is_copy().then_some(("A copy: the host can't automate it yet", theme::TEXT_WEAK))
    };
    if let Some((text, color)) = note {
        let place = pos2(left + 8.0, rest.center().y);
        ui.painter().text(place, Align2::LEFT_CENTER, text, theme::small(), color);
    }
}

/// Whether the effect goes by the sound on the sidechain, as it is set.
fn waits_for_sidechain(link: &Link, settings: &LayerParams) -> bool {
    let compressor = |own: &CompressorParams| own.by_sidechain.value();
    let tremolo = |own: &TremoloParams| own.restart.value() == RestartBy::Sidechain;
    match link {
        Link::First(Stage::Vocoder) => true,
        Link::First(Stage::Compressor) => compressor(&settings.compressor),
        Link::First(Stage::Tremolo) => tremolo(&settings.tremolo),
        Link::First(_) => false,
        Link::Copy(knobs) => match &**knobs {
            EffectParams::Vocoder(_) => true,
            EffectParams::Compressor(own) => compressor(own),
            EffectParams::Tremolo(own) => tremolo(own),
            _ => false,
        },
    }
}

/// What people may look for an effect by that is one of its types.
fn also_called(stage: Stage) -> &'static str {
    match stage {
        Stage::Modulator => "chorus vintage ensemble flanger phaser vibe rotary leslie",
        Stage::Tremolo => "auto-pan trance gate pump",
        Stage::Wah => "synth filter",
        Stage::Eq => "filter",
        Stage::Drive => "overdrive distortion fuzz saturation tape tube",
        Stage::Pitch => "octaver harmonizer",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_come_back_at_their_return_with_inner_ones_closer_to_the_tiles() {
        use Turn::{None as Other, Return, Split};
        let route = |from, to, lane| Route { from, to, lane };
        let all = Return { last_only: false };
        let last = Return { last_only: true };
        assert_eq!(
            routes(&[Split, Other, Split, Other, last, Other, all, Split]),
            [route(0, Some(6), 1), route(2, Some(4), 0), route(7, None, 0)]
        );
        assert_eq!(routes(&[Split, Split, all]), [route(0, Some(2), 1), route(1, Some(2), 0)]);
        assert_eq!(routes(&[all, Other]), []);
    }

    #[test]
    fn chips_go_on_in_the_next_row_or_not_at_all() {
        let span = |y| Span { left: 0.0, right: 118.0, y };
        let places = fit_chips(&[span(10.0), span(50.0)], &[60.0, 60.0]).unwrap();
        assert_eq!(places.iter().map(|place| place.center().y).collect::<Vec<_>>(), [10.0, 50.0]);
        assert!(fit_chips(&[span(10.0)], &[60.0, 60.0]).is_none());
    }
}
