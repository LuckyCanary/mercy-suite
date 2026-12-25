//! The strip below the layers that leads to the core settings from everywhere.

use std::sync::atomic::Ordering;

use egui::{Align2, Id, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use nice_plug::context::gui::GuiContext;

use super::controls::{Hand, Kind, draw_light};
use super::{EightfoldEditor, GAP, Group, Page, ROW_WIDTH, color_of, theme};
use crate::dsp::Stage;

pub const HEIGHT: f32 = 26.0;
const SPACE: f32 = 6.0;

#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// The input gain and everything else about levels.
    Gain,
    Effect(Stage),
    Limiter,
    /// The mix between the tracks of the project.
    Tracks,
    /// Recording tab.
    Tab,
}

const PLACES: [(&str, Place, &str); 13] = [
    ("Gain", Place::Gain, "Goes to the input gain, the output level and Auto level."),
    ("Gate", Place::Effect(Stage::Gate), "Goes to the gate, which quiets noise between notes."),
    ("EQ", Place::Effect(Stage::Eq), "Goes to the EQ, for lows, mids and highs."),
    ("Comp", Place::Effect(Stage::Compressor), "Goes to the compressor, which evens out playing."),
    ("Drive", Place::Effect(Stage::Drive), "Goes to the drive, for overdrive to fuzz."),
    ("Amp", Place::Effect(Stage::Amp), "Goes to the amp with its gain and tone knobs."),
    (
        "Cab",
        Place::Effect(Stage::Cabinet),
        "Goes to the cabinet with its speakers and microphones.",
    ),
    ("Mod", Place::Effect(Stage::Modulator), "Goes to chorus, flanger, phaser and rotary."),
    ("Delay", Place::Effect(Stage::Delay), "Goes to the delay."),
    ("Reverb", Place::Effect(Stage::Reverb), "Goes to the reverb."),
    ("Limiter", Place::Limiter, "Goes to the limiter, which keeps peaks from clipping."),
    ("Tab", Place::Tab, "Records a riff and shows it as tab, for Guitar Pro."),
    ("Tracks", Place::Tracks, "The levels of all tracks that have a Mercy plugin, to mix them."),
];

const MISSING: &str = "Not in this layer's chain yet. A click adds it where it usually goes.";

impl EightfoldEditor {
    pub(super) fn draw_shortcuts(&mut self, ui: &Ui, host: &GuiContext, top_left: egui::Pos2) {
        let params = self.params.clone();
        let count = PLACES.len() as f32;
        let width = (ROW_WIDTH - (count - 1.0) * SPACE) / count;
        self.notes.mark(Rect::from_min_size(top_left, vec2(ROW_WIDTH, HEIGHT)), "Shortcuts");
        let shows_chain = self.page == Page::Chain && !self.is_covered() && !self.is_starting();
        let mut wish = None;
        for (index, (name, place, hint)) in PLACES.into_iter().enumerate() {
            let left = top_left.x + index as f32 * (width + SPACE);
            let rect = Rect::from_min_size(pos2(left, top_left.y), vec2(width, HEIGHT));
            let hand = Hand { host, params: &params, notes: &self.notes, for_copy: false };
            let response = ui.interact(rect, Id::unique(("shortcut", index)), Sense::click());
            let link = match place {
                Place::Effect(stage) => self.chain.next_of(&params, self.layer, stage),
                _ => None,
            };
            let is_missing = matches!(place, Place::Effect(_)) && link.is_none();
            let is_here = match place {
                Place::Gain => self.page == Page::Levels && !self.is_covered(),
                Place::Effect(stage) => shows_chain && self.chain.shows(self.layer, stage),
                Place::Limiter => shows_chain && self.chain.shows_limiter(self.layer),
                Place::Tracks => self.shows_tracks,
                Place::Tab => self.tab.is_open,
            };
            let hint = if is_missing { MISSING } else { hint };
            self.notes.point(&response, Kind::Button, name, hint);
            if response.clicked() {
                wish = Some(place);
            }
            let color = match place {
                Place::Effect(stage) => color_of(stage),
                _ => Group::Dynamics.color(),
            };
            let painter = ui.painter();
            painter.rect_filled(rect, 5.0, if is_here { theme::RAISED } else { theme::CARD });
            if is_here {
                painter.rect_stroke(rect, 5.0, Stroke::new(1.0, color), StrokeKind::Inside);
            }
            let switch = match (&link, place) {
                (Some(link), _) => Some((link.switch(&params.layers[self.layer]), link.is_copy())),
                (None, Place::Limiter) => Some((&params.limiter.on, false)),
                _ => None,
            };
            let is_bright = is_here || response.hovered();
            let text = if is_bright { theme::TEXT } else { theme::TEXT_WEAK };
            let label = if is_missing { format!("+ {name}") } else { name.to_owned() };
            let shift = if switch.is_some() { 9.0 } else { 0.0 };
            let middle = rect.center() + vec2(shift, 0.0);
            let text = if is_missing && !is_bright { text.gamma_multiply(0.7) } else { text };
            painter.text(middle, Align2::CENTER_CENTER, label, theme::small(), text);
            if let Some((switch, for_copy)) = switch {
                let hand = Hand { for_copy, ..hand };
                let spot = Rect::from_min_size(rect.min + vec2(4.0, 1.0), vec2(20.0, HEIGHT - 2.0));
                // Not a panel's light, which would share its id with the one on the card.
                let light =
                    ui.interact(spot, Id::unique(("shortcut light", index)), Sense::click());
                let centre = pos2(spot.left() + 9.0, spot.center().y);
                draw_light(ui, centre, color, switch.value(), light.hovered());
                if light.clicked() {
                    hand.change(switch.into(), if switch.value() { 0.0 } else { 1.0 });
                }
                hand.explain(&light, "Switches it on or off, and stays on this page.");
            }
        }
        if let Some(place) = wish {
            self.go_to_place(place, host);
        }
    }

    fn go_to_place(&mut self, place: Place, host: &GuiContext) {
        if self.is_starting() {
            // Whoever goes somewhere is done with the first page.
            self.meters.listen(false);
            self.params.is_new.store(false, Ordering::Relaxed);
        }
        self.guide.is_open = false;
        // A second click goes to the next one of the same kind.
        let was_here = self.page == Page::Chain && !self.is_covered();
        self.go_to(if place == Place::Gain { Page::Levels } else { Page::Chain });
        let params = self.params.clone();
        let hand = Hand { host, params: &params, notes: &self.notes, for_copy: false };
        match place {
            Place::Gain => {}
            Place::Effect(stage) => {
                self.chain.go_to(hand, self.layer, stage, was_here);
            }
            Place::Limiter => self.chain.go_to_limiter(self.layer),
            Place::Tracks => self.shows_tracks = true,
            Place::Tab => self.tab.is_open = true,
        }
    }

    /// The table of Mercy Mix in place of a page.
    pub(super) fn draw_tracks(&mut self, ui: &mut Ui, host: &GuiContext, page: Rect) {
        ui.painter().rect_filled(page, theme::CORNER, theme::CARD.gamma_multiply(0.5));
        let width = super::mix::TABLE_WIDTH;
        let inner = Rect::from_center_size(page.center(), vec2(width, page.height() - 2.0 * GAP));
        if self.tracks.draw(ui, inner, "Tracks") {
            let params = &self.params;
            Hand { host, params, notes: &self.notes, for_copy: false }.mark_edit();
        }
    }
}
