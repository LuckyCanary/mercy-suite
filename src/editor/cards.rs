//! The card of one effect: its switch, chips, presets and knobs.

use egui::{Align2, Color32, Rect, Sense, Ui, Vec2, pos2, vec2};
use nice_plug::prelude::BoolParam;

use super::browser::{EffectMenus, Request};
use super::controls::{Hand, KNOB_SIZE, Kind, Panel, Setting, chip_width, cut_text};
use super::faces::{self, Face};
use super::files::file_button;
use super::help::{self, Help};
use super::meters::draw_reduction;
use super::{Group, theme};
use crate::modulation::KnobMoves;
use crate::params::{LimiterParams, Link};

const TITLE_HEIGHT: f32 = 34.0;
const ABOUT_HEIGHT: f32 = 20.0;
const PADDING: f32 = 10.0;
const FILE_WIDTH: f32 = 170.0;
/// Between two rows of knobs.
const ROW_GAP: f32 = 6.0;
/// Keeps the knobs of a sparse card from drifting apart.
const MAX_PLACE: f32 = 116.0;

pub const CARD_HEIGHT: f32 = height(1);

/// How high a card with so many rows of knobs is.
pub const fn height(rows: usize) -> f32 {
    TITLE_HEIGHT
        + ABOUT_HEIGHT
        + PADDING
        + rows as f32 * KNOB_SIZE.y
        + (rows - 1) as f32 * ROW_GAP
        + PADDING
}

pub struct Card<'a> {
    pub name: String,
    pub color: Color32,
    pub help: &'static Help,
    /// None for what is always on.
    pub power: Option<&'a BoolParam>,
    pub face: Face<'a>,
    /// What moves its knobs. Empty if they can't be moved.
    pub moves: Vec<KnobMoves>,
    pub reduction_db: Option<f32>,
    /// What its presets are for, if it has any.
    pub menu: Option<(&'a EffectMenus<'a>, Link)>,
}

impl<'a> Card<'a> {
    pub fn limiter(params: &'a LimiterParams, reduction_db: f32) -> Self {
        Self {
            name: "Limiter".to_owned(),
            color: Group::Dynamics.color(),
            help: &help::LIMITER,
            power: Some(&params.on),
            face: faces::limiter(params),
            moves: Vec::new(),
            reduction_db: Some(reduction_db),
            menu: None,
        }
    }

    /// How much of a row it needs beside others: a place for each knob, or for what is in its
    /// title.
    pub fn places(&self) -> usize {
        let title = 2 + self.face.chips.len() + usize::from(self.reduction_db.is_some());
        (self.face.knobs.len() + self.face.aside).max(title)
    }

    /// The space behind the knobs of a card drawn there, if its face keeps some free.
    pub fn aside(&self, rect: Rect) -> Rect {
        let top = rect.top() + TITLE_HEIGHT + ABOUT_HEIGHT + PADDING;
        let left = rect.right() - PADDING - self.aside_width(rect);
        Rect::from_min_max(pos2(left, top), rect.max - Vec2::splat(PADDING))
    }

    fn aside_width(&self, rect: Rect) -> f32 {
        self.face.aside as f32 * (rect.width() - 2.0 * PADDING) / self.places() as f32
    }

    fn moves(&self, setting: Setting) -> Option<&KnobMoves> {
        self.moves.iter().find(|moves| setting.is(moves.param))
    }

    /// Fills the rectangle, with the knobs in as many rows as asked for. Returns how much of the
    /// title is left between its name and its right side.
    pub fn draw(&self, ui: &Ui, hand: Hand, rect: Rect, rows: usize) -> Rect {
        hand.notes.help.set(Some(self.help));
        let painter = ui.painter();
        painter.rect_filled(rect, theme::CORNER, theme::CARD);
        let on = self.power.is_none_or(|power| power.value());
        let edge = Rect::from_min_size(rect.min + vec2(12.0, 0.0), vec2(28.0, 3.0));
        painter.rect_filled(edge, 1.5, theme::dim_unless(on, self.color));

        let panel = Panel { ui, hand, color: self.color, on };
        let name = ui.painter().layout_no_wrap(self.name.clone(), theme::heading(), theme::TEXT);
        let left = rect.left() + if self.power.is_some() { 32.0 } else { 14.0 };
        let title = Rect::from_min_max(
            rect.min + vec2(4.0, 4.0),
            pos2(left + name.size().x + 6.0, rect.top() + TITLE_HEIGHT),
        );
        let response = match self.power {
            Some(power) => {
                let response = panel.light(title.translate(vec2(6.0, 0.0)), power.into());
                if let Some(moves) = self.moves(power.into()) {
                    panel.switch_moves(&response, moves);
                }
                response
            }
            None => ui.interact(title, egui::Id::unique(&self.name), Sense::hover()),
        };
        hand.explain(&response, self.help.about);
        let lit = on || response.hovered();
        ui.painter().text(
            pos2(left, title.center().y),
            Align2::LEFT_CENTER,
            &self.name,
            theme::heading(),
            if lit { theme::TEXT } else { theme::TEXT_WEAK },
        );

        let mut right = rect.right() - PADDING;
        let mut extra = |size: Vec2| {
            let place =
                Rect::from_min_size(pos2(right - size.x, title.center().y - size.y / 2.0), size);
            right -= size.x + 6.0;
            place
        };
        if let Some((menus, link)) = &self.menu {
            menus.draw(ui, hand, extra(vec2(68.0, 20.0)), link);
        }
        for chip in &self.face.chips {
            let size = vec2(chip_width(ui, chip.label), 20.0);
            let hint = self.help.control(chip.label);
            panel.chip(extra(size), *chip, hint, self.moves(chip.setting));
        }
        if let Some(db) = self.reduction_db {
            draw_reduction(ui, extra(vec2(80.0, 18.0)), db);
        }
        let rest =
            Rect::from_min_max(pos2(title.right() + 8.0, title.top()), pos2(right, title.bottom()));

        let about = pos2(rect.left() + 14.0, rect.top() + TITLE_HEIGHT);
        let files = self.face.files.len() as f32 * (FILE_WIDTH + 6.0);
        cut_text(ui, about, rect.width() - 24.0 - files, self.help.about, theme::TEXT_WEAK);
        let mut left = rect.right() - PADDING + 6.0 - files;
        for (purpose, slot) in &self.face.files {
            let place = Rect::from_min_size(pos2(left, about.y - 1.0), vec2(FILE_WIDTH, 20.0));
            left = place.right() + 6.0;
            let response = file_button(ui, place, purpose, slot, on);
            hand.notes.point(&response, Kind::Button, purpose, self.help.control(purpose));
            if let Some((menus, _)) = self.menu.as_ref().filter(|_| response.clicked()) {
                let request = Request::PickFile((*slot).clone(), (*purpose).to_owned());
                menus.request.replace(Some(request));
            }
        }

        let columns = self.face.knobs.len().div_ceil(rows).max(1);
        let aside = self.aside_width(rect);
        let place = ((rect.width() - 2.0 * PADDING - aside) / columns as f32).min(MAX_PLACE);
        let first = pos2(
            rect.center().x - aside / 2.0 - columns as f32 * place / 2.0
                + (place - KNOB_SIZE.x) / 2.0,
            rect.top()
                + TITLE_HEIGHT
                + ABOUT_HEIGHT
                + PADDING
                + (rect.height() - height(rows)) / 2.0,
        );
        for (index, knob) in self.face.knobs.iter().enumerate() {
            let panel = Panel { on: on && !self.face.idle.contains(&knob.label), ..panel };
            let cell = vec2(
                (index % columns) as f32 * place,
                (index / columns) as f32 * (KNOB_SIZE.y + ROW_GAP),
            );
            panel.knob(
                Rect::from_min_size(first + cell, KNOB_SIZE),
                *knob,
                self.help.control(knob.label),
                self.moves(knob.setting),
            );
        }
        hand.notes.help.set(None);
        rest
    }
}
