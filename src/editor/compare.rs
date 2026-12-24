//! Two versions of a layer's sound to switch between, in the header.

use egui::{Id, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};

use super::controls::{Kind, Notes, text_button};
use super::theme;
use crate::dsp::{LAYERS, Stage};
use crate::library::Sound;
use crate::params::EightfoldParams;

const START: &str = "Keeps this sound as A and lets you change a copy of it, B. You can go back and \
                     forth, at the same loudness.";
const SIDE: &str = "Plays this version of the layer's sound. Play a little on both, and the louder \
                    one comes down to the other.";
const SIDE_MATCHED: &str = "Plays this version of the layer's sound. Both are equally loud now.";
const COPY: &str = "Makes the other version the same as the one you hear.";
const KEEP: &str = "Keeps the version you hear and forgets the other. Its own loudness comes back.";

/// A sound as it was left, with the tiles there were in the chain.
pub struct Version {
    pub sound: Sound,
    pub shown: Vec<Stage>,
}

impl Version {
    fn of(params: &EightfoldParams, layer: usize) -> Self {
        let shown = Stage::ALL.into_iter().filter(|stage| params.is_shown(layer, *stage));
        Self { sound: Sound::of_layer(params, layer), shown: shown.collect() }
    }
}

#[derive(Default)]
struct Pair {
    /// The version that isn't heard, while two are compared.
    other: Option<Version>,
    /// Which one is heard: 0 for A or 1 for B.
    side: usize,
}

/// Lasts as long as the plugin is loaded, and is not saved.
#[derive(Default)]
pub struct Compare([Pair; LAYERS]);

impl Compare {
    /// The layer and the side of it that is heard, while it has two.
    pub fn playing(&self, layer: usize) -> Option<(usize, usize)> {
        let pair = &self.0[layer];
        pair.other.is_some().then_some((layer, pair.side))
    }

    /// Returns the version to play from now on, if that changes.
    pub fn draw(
        &mut self,
        ui: &Ui,
        notes: &Notes,
        rect: Rect,
        params: &EightfoldParams,
        layer: usize,
        is_matched: bool,
    ) -> Option<Version> {
        let pair = &mut self.0[layer];
        let button = |left: f32, width: f32| {
            Rect::from_min_size(rect.min + vec2(left, 0.0), vec2(width, rect.height()))
        };
        let Some(other) = &mut pair.other else {
            let response = text_button(ui, button(0.0, 40.0), Id::unique("compare"), "A / B");
            notes.point(&response, Kind::Button, "A / B", START);
            if response.clicked() {
                // What is there stays A, and is heard on as B.
                *pair = Pair { other: Some(Version::of(params, layer)), side: 1 };
            }
            return None;
        };
        let mut wanted = None;
        for (side, name) in ["A", "B"].into_iter().enumerate() {
            let place = button(side as f32 * 26.0, 24.0);
            let response = side_button(ui, place, name, side == pair.side, is_matched);
            let hint = if is_matched { SIDE_MATCHED } else { SIDE };
            notes.point(&response, Kind::Button, name, hint);
            if response.clicked() && side != pair.side {
                wanted = Some(side);
            }
        }
        let copy = text_button(ui, button(56.0, 44.0), Id::unique("compare copy"), "Copy");
        notes.point(&copy, Kind::Button, "Copy", COPY);
        let keep = text_button(ui, button(104.0, 44.0), Id::unique("compare keep"), "Keep");
        notes.point(&keep, Kind::Button, "Keep", KEEP);
        if keep.clicked() {
            *pair = Pair::default();
        } else if copy.clicked() {
            *other = Version::of(params, layer);
        } else if let Some(side) = wanted {
            pair.side = side;
            return Some(std::mem::replace(other, Version::of(params, layer)));
        }
        None
    }
}

/// Lit while its version is heard, with a line below both once they are equally loud.
fn side_button(ui: &Ui, rect: Rect, name: &str, is_on: bool, is_matched: bool) -> Response {
    let response = ui.interact(rect, Id::unique(("compare side", name)), Sense::click());
    let body = match (is_on, response.hovered()) {
        (true, _) => theme::ACCENT.gamma_multiply(0.35),
        (_, true) => theme::TRACK,
        _ => theme::RAISED,
    };
    ui.painter().rect_filled(rect, 5.0, body);
    if is_on {
        let edge = Stroke::new(1.0, theme::ACCENT);
        ui.painter().rect_stroke(rect, 5.0, edge, StrokeKind::Inside);
    }
    if is_matched {
        let line = pos2(rect.left() + 5.0, rect.bottom() + 3.0);
        let line = Rect::from_min_size(line, Vec2::new(rect.width() - 10.0, 2.0));
        ui.painter().rect_filled(line, 1.0, theme::ACCENT);
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        name,
        theme::heading(),
        if is_on || response.hovered() { theme::TEXT } else { theme::TEXT_WEAK },
    );
    response
}
