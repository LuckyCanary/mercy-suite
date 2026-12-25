//! The first page of a plugin that is new on its track: from nothing to playing in three steps.

use std::path::PathBuf;

use egui::{Align2, Id, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use nice_plug::prelude::Param;

use super::controls::{Hand, Kind, cut_text, text_button};
use super::meters::Meters;
use super::{level, theme};
use crate::library;

const GAP: f32 = 12.0;
/// A word for what is wanted, and the sound it gets.
pub const CHOICES: [(&str, &str); 9] = [
    ("Clean", "American Clean"),
    ("Breakup", "Edge of Breakup"),
    ("Crunch", "Classic Rock"),
    ("Heavy", "Modern Metal"),
    ("Lead", "Singing Lead"),
    ("Clean to driven", "Dig In"),
    ("Ambient", "Dotted Echoes"),
    ("Acoustic", "Steel-String"),
    ("Bass", "Guitar to Bass"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wish {
    /// One of the built-in sounds, which ends the start.
    Sound(&'static str),
    Tune,
    Skip,
    /// Skips it on every new track from now on.
    Never,
}

/// What is kept for all projects on this computer.
pub struct StartPage {
    /// The input gain that was set last, as the next track most likely has the same guitar.
    gain: Option<f32>,
    pub is_wanted: bool,
    /// The gain as the window last saw it.
    seen: Option<f32>,
    /// Whether changes are written down, which starts once the file was read.
    remembers: bool,
}

impl Default for StartPage {
    fn default() -> Self {
        Self { gain: None, is_wanted: true, seen: None, remembers: false }
    }
}

fn file() -> Option<PathBuf> {
    Some(library::default_folder()?.with_file_name("start"))
}

impl StartPage {
    pub fn load(&mut self) {
        let saved = file().and_then(|file| std::fs::read_to_string(file).ok());
        self.read(&saved.unwrap_or_default());
        (self.seen, self.remembers) = (None, true);
    }

    /// Lines of a name and a value. Anything missing or wrong stays as it is.
    pub fn read(&mut self, text: &str) {
        for (name, value) in text.lines().filter_map(|line| line.split_once(' ')) {
            match name {
                "gain" => {
                    let gain = value.parse().ok().filter(|gain: &f32| gain.is_finite());
                    self.gain = gain.or(self.gain);
                }
                "show" => self.is_wanted = value != "no",
                _ => {}
            }
        }
    }

    pub fn written(&self) -> String {
        let gain = self.gain.map(|gain| format!("gain {gain}\n")).unwrap_or_default();
        format!("{gain}show {}\n", if self.is_wanted { "yes" } else { "no" })
    }

    /// A plugin that can't remember this still works, so errors don't matter.
    fn remember(&self) {
        if let Some(file) = file().filter(|_| self.remembers) {
            let _ = file.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(file, self.written());
        }
    }

    /// Takes over the gain of the last track on a new one, and keeps in mind what it is set to
    /// while the window is open.
    pub fn follow_gain(&mut self, ui: &Ui, hand: Hand, is_new: bool) {
        let gain = &hand.params.trim.gain;
        let now = gain.value();
        let Some(seen) = self.seen else {
            self.seen = Some(now);
            if let Some(known) = self.gain.filter(|_| is_new && now == gain.default_plain_value()) {
                hand.change(gain.into(), gain.preview_normalized(known));
                self.seen = Some(known);
            }
            return;
        };
        if now != seen && !ui.input(|input| input.pointer.any_down()) {
            (self.seen, self.gain) = (Some(now), Some(now));
            self.remember();
        }
    }

    pub fn never_again(&mut self) {
        self.is_wanted = false;
        self.remember();
    }

    pub fn draw(&self, ui: &Ui, hand: Hand, meters: &Meters, rect: Rect) -> Option<Wish> {
        let mut wish = None;
        let painter = ui.painter();
        painter.rect_filled(rect, theme::CORNER, theme::CARD);
        let top = rect.top() + 34.0;
        let title = "A new track. Three steps, and you can play.";
        let place = pos2(rect.center().x, top);
        painter.text(place, Align2::CENTER_CENTER, title, theme::title(), theme::TEXT);

        let body = Rect::from_min_max(
            pos2(rect.left() + 24.0, top + 34.0),
            pos2(rect.right() - 24.0, rect.bottom() - 56.0),
        );
        let narrow = 230.0;
        let columns = [
            Rect::from_min_size(body.min, vec2(narrow, body.height())),
            Rect::from_min_size(body.min + vec2(narrow + GAP, 0.0), vec2(narrow, body.height())),
            body.with_min_x(body.left() + 2.0 * (narrow + GAP)),
        ];
        let steps = [
            ("1  Gain", "So that drives and amps react as they should."),
            ("2  Tune", "The tuner mutes the sound while it is open."),
            ("3  Sound", "Click one and play. You can change everything later."),
        ];
        for (column, (name, about)) in columns.iter().zip(steps) {
            painter.rect_filled(*column, theme::CORNER, theme::BACKGROUND);
            let place = column.min + vec2(14.0, 20.0);
            painter.text(place, Align2::LEFT_CENTER, name, theme::heading(), theme::TEXT);
            let place = column.min + vec2(14.0, 36.0);
            let text = painter.layout(
                about.to_owned(),
                theme::small(),
                theme::TEXT_WEAK,
                column.width() - 28.0,
            );
            painter.galley(place, text, theme::TEXT_WEAK);
        }

        let [gain, tune, sounds] = columns.map(|column| {
            Rect::from_min_max(column.min + vec2(14.0, 84.0), column.max - vec2(14.0, 14.0))
        });
        let now = hand.params.trim.gain.value();
        let text = match self.gain {
            Some(known) if known == now => format!("{now:+.1} dB, as on your last track"),
            _ => format!("Now {now:+.1} dB"),
        };
        painter.text(gain.center_top(), Align2::CENTER_TOP, text, theme::value(), theme::TEXT);
        level::draw(ui, hand, gain.with_min_y(gain.top() + 34.0), meters, &hand.params.trim.gain);

        let place = Rect::from_center_size(tune.center_top() + vec2(0.0, 48.0), vec2(150.0, 32.0));
        let response = text_button(ui, place, Id::unique("start tuner"), "Open the tuner");
        let hint = "Click Tuner at the top to come back here.";
        hand.notes.point(&response, Kind::Button, "Open the tuner", hint);
        if response.clicked() {
            wish = Some(Wish::Tune);
        }

        let (across, down) = (3, CHOICES.len().div_ceil(3));
        let size = vec2(
            (sounds.width() - (across - 1) as f32 * GAP) / across as f32,
            (sounds.height() - (down - 1) as f32 * GAP) / down as f32,
        );
        for (index, (name, sound)) in CHOICES.into_iter().enumerate() {
            let at =
                vec2((index % across) as f32, (index / across) as f32) * (size + vec2(GAP, GAP));
            let place = Rect::from_min_size(sounds.min + at, size);
            let response = ui.interact(place, Id::unique(("start sound", index)), Sense::click());
            hand.notes.point(
                &response,
                Kind::Button,
                "Sound",
                "Loads this sound and opens the chain.",
            );
            let (body, edge) = match response.hovered() {
                true => (theme::TRACK, theme::ACCENT),
                false => (theme::RAISED, theme::TRACK),
            };
            painter.rect_filled(place, 6.0, body);
            painter.rect_stroke(place, 6.0, Stroke::new(1.0, edge), StrokeKind::Inside);
            let middle = place.center();
            let at = middle - vec2(0.0, 9.0);
            painter.text(at, Align2::CENTER_CENTER, name, theme::heading(), theme::TEXT);
            let at = middle + vec2(0.0, 11.0);
            painter.text(at, Align2::CENTER_CENTER, sound, theme::small(), theme::TEXT_WEAK);
            if response.clicked() {
                wish = Some(Wish::Sound(sound));
            }
        }

        let bottom = rect.bottom() - 42.0;
        let button = |right: f32, width: f32| {
            Rect::from_min_size(pos2(rect.right() - right, bottom), vec2(width, 28.0))
        };
        let advice = "Click Record in your DAW whenever you like. Catch at the bottom has the last two minutes anyway.";
        let place = pos2(rect.left() + 24.0, bottom + 7.0);
        cut_text(ui, place, rect.width() - 340.0, advice, theme::TEXT_WEAK);
        for (place, name, hint, own) in [
            (
                button(284.0, 150.0),
                "Never show this",
                "New tracks open with the chain.",
                Wish::Never,
            ),
            (button(124.0, 100.0), "Skip", "Goes to the chain as it is.", Wish::Skip),
        ] {
            let response = text_button(ui, place, Id::unique(("start", name)), name);
            hand.notes.point(&response, Kind::Button, name, hint);
            if response.clicked() {
                wish = Some(own);
            }
        }
        wish
    }
}
