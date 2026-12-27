use std::path::PathBuf;
use std::sync::atomic::Ordering;

use egui::{
    Align2, Color32, FontId, Id, Popup, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};

use super::controls::{Kind, Notes, arrow, menu_entry, text_button};
use super::meters::Meters;
use super::theme;
use crate::library;

const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
/// How long the needle takes to settle, so the wobble of a string does not shake it.
const SETTLE_SECONDS: f32 = 0.08;
/// How long the last note stays up once the sound stops being one.
const HOLD_SECONDS: f32 = 0.5;
/// Close enough to call in tune.
const IN_TUNE_CENTS: f32 = 3.0;

/// The nearest note's name and octave, and how many cents the pitch is off it.
pub fn note(semitones: f32) -> (&'static str, i32, f32) {
    let nearest = semitones.round();
    let index = nearest as i32;
    (NAMES[index.rem_euclid(12) as usize], index.div_euclid(12) - 1, 100.0 * (semitones - nearest))
}

/// How far the strings are off, in cents, in words.
pub fn off_by(cents: f32) -> String {
    format!("{:.0} cents {}", cents.abs(), if cents < 0.0 { "flat" } else { "sharp" })
}

/// What shows in the tuner's place until a click starts it: its name, or how far the strings are off
/// in cents, unless that is zero.
pub fn draw_button(ui: &Ui, rect: Rect, drift: f32) {
    let is_off = drift != 0.0;
    let button =
        Rect::from_center_size(rect.center(), vec2(if is_off { 86.0 } else { 60.0 }, 24.0));
    let color = match (is_off, ui.rect_contains_pointer(rect)) {
        (true, _) => theme::WARNING,
        (false, true) => theme::TEXT,
        (false, false) => theme::TEXT_WEAK,
    };
    let text = if is_off { off_by(drift) } else { "Tuner".to_owned() };
    ui.painter().rect_stroke(button, 4.0, Stroke::new(1.0, color), StrokeKind::Inside);
    ui.painter().text(button.center(), Align2::CENTER_CENTER, text, theme::small(), color);
}

/// The pitch as drawn, in semitones on the MIDI scale (A4 is 69).
#[derive(Default)]
pub struct Needle {
    semitones: Option<f32>,
    since_note: f32,
}

impl Needle {
    /// With A above middle C at `reference` hertz.
    pub fn update(&mut self, meters: &Meters, seconds: f32, reference: f32) {
        let hz = meters.pitch.swap(0.0, Ordering::Relaxed);
        if hz <= 0.0 {
            self.since_note += seconds;
            if self.since_note > HOLD_SECONDS {
                self.semitones = None;
            }
            return;
        }
        self.since_note = 0.0;
        let heard = 69.0 + 12.0 * (hz / reference).log2();
        self.semitones = Some(match self.semitones {
            // A new note jumps straight there.
            Some(shown) if (heard - shown).abs() < 0.5 => {
                shown + (heard - shown) * (1.0 - (-seconds / SETTLE_SECONDS).exp())
            }
            _ => heard,
        });
    }

    pub fn is_showing(&self) -> bool {
        self.semitones.is_some()
    }

    /// The note's name, and a needle that sits in the middle when it is in tune.
    pub fn draw(&self, ui: &Ui, rect: Rect) {
        let scale = Rect::from_min_max(
            pos2(rect.left() + 36.0, rect.center().y - 6.0),
            pos2(rect.right(), rect.center().y + 2.0),
        );
        ui.painter().rect_filled(scale, 1.0, theme::TRACK);
        let middle = Rect::from_center_size(scale.center(), vec2(1.0, scale.height() + 4.0));
        ui.painter().rect_filled(middle, 0.0, theme::TEXT_WEAK);

        let Some(semitones) = self.semitones else {
            ui.painter().text(
                rect.left_center(),
                Align2::LEFT_CENTER,
                "Tuner",
                theme::small(),
                theme::TEXT_WEAK,
            );
            return;
        };
        let (name, octave, cents) = note(semitones);
        let color = if cents.abs() <= IN_TUNE_CENTS { theme::ACCENT } else { theme::TEXT };
        ui.painter().text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            format!("{name}{octave}"),
            theme::heading(),
            color,
        );
        let x = scale.center().x + cents / 50.0 * scale.width() / 2.0;
        let needle = Rect::from_center_size(pos2(x, scale.center().y), vec2(3.0, 14.0));
        ui.painter().rect_filled(needle, 1.0, color);
        ui.painter().text(
            pos2(scale.center().x, rect.center().y + 10.0),
            Align2::CENTER_CENTER,
            format!("{cents:+.0} cents"),
            theme::small(),
            theme::TEXT_WEAK,
        );
    }
}

/// The strings of an instrument, as MIDI notes from the lowest. Without any, the tuner goes by the
/// nearest of all twelve notes.
struct Tuning {
    name: &'static str,
    strings: &'static [i32],
}

const TUNINGS: [Tuning; 14] = [
    Tuning { name: "Any note", strings: &[] },
    Tuning { name: "Standard", strings: &[40, 45, 50, 55, 59, 64] },
    Tuning { name: "Half a step down", strings: &[39, 44, 49, 54, 58, 63] },
    Tuning { name: "A step down", strings: &[38, 43, 48, 53, 57, 62] },
    Tuning { name: "Drop D", strings: &[38, 45, 50, 55, 59, 64] },
    Tuning { name: "Drop C#", strings: &[37, 44, 49, 54, 58, 63] },
    Tuning { name: "Drop C", strings: &[36, 43, 48, 53, 57, 62] },
    Tuning { name: "Drop B", strings: &[35, 42, 47, 52, 56, 61] },
    Tuning { name: "DADGAD", strings: &[38, 45, 50, 55, 57, 62] },
    Tuning { name: "Open G", strings: &[38, 43, 50, 55, 59, 62] },
    Tuning { name: "Seven strings", strings: &[35, 40, 45, 50, 55, 59, 64] },
    Tuning { name: "Bass", strings: &[28, 33, 38, 43] },
    Tuning { name: "Bass, drop D", strings: &[26, 33, 38, 43] },
    Tuning { name: "Bass, five strings", strings: &[23, 28, 33, 38, 43] },
];

/// The tunings of instruments, each with its open strings from the lowest up.
pub fn tunings() -> impl Iterator<Item = (&'static str, &'static [i32])> {
    let known = TUNINGS.iter().filter(|tuning| !tuning.strings.is_empty());
    known.map(|tuning| (tuning.name, tuning.strings))
}

/// A pitch in words, and in the colour that says how close it is.
struct Reading {
    /// The note it should be, and how many cents it is off that.
    heard: Option<(i32, f32)>,
    name: String,
    advice: String,
    color: Color32,
}

const LOWEST_REFERENCE: i32 = 430;
const HIGHEST_REFERENCE: i32 = 450;

/// The large tuner in place of a page, and how it is set. That is remembered on this computer, as
/// it belongs to the guitar and not to a project.
pub struct TunerPage {
    pub is_open: bool,
    /// Whether the timing shows instead.
    pub shows_timing: bool,
    /// What A4 is tuned to, in hertz.
    pub reference: i32,
    pub tuning: usize,
    /// Whether nothing is heard while it is open.
    pub mutes: bool,
    /// Whether changes are written down, which starts once the file was read.
    remembers: bool,
}

impl Default for TunerPage {
    fn default() -> Self {
        Self {
            is_open: false,
            shows_timing: false,
            reference: 440,
            tuning: 1,
            mutes: true,
            remembers: false,
        }
    }
}

fn file() -> Option<PathBuf> {
    Some(library::default_folder()?.with_file_name("tuner"))
}

impl TunerPage {
    pub fn load(&mut self) {
        let saved = file().and_then(|file| std::fs::read_to_string(file).ok());
        self.read(&saved.unwrap_or_default());
        self.remembers = true;
    }

    /// Lines of a name and a value. Anything missing or out of range stays as it is.
    pub fn read(&mut self, text: &str) {
        for (name, value) in text.lines().filter_map(|line| line.split_once(' ')) {
            match name {
                "reference" => {
                    let range = LOWEST_REFERENCE..=HIGHEST_REFERENCE;
                    let hz = value.parse().ok().filter(|hz| range.contains(hz));
                    self.reference = hz.unwrap_or(self.reference);
                }
                "tuning" => {
                    let known = TUNINGS.iter().position(|tuning| tuning.name == value);
                    self.tuning = known.unwrap_or(self.tuning);
                }
                "mute" => self.mutes = value == "on",
                _ => {}
            }
        }
    }

    pub fn written(&self) -> String {
        let mute = if self.mutes { "on" } else { "off" };
        let tuning = TUNINGS[self.tuning].name;
        format!("reference {}\ntuning {tuning}\nmute {mute}\n", self.reference)
    }

    /// A tuner that can't remember its settings still works, so errors don't matter.
    fn remember(&self) {
        if let Some(file) = file().filter(|_| self.remembers) {
            let _ = file.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(file, self.written());
        }
    }

    /// Whether it wants silence. Timing needs something to play to.
    pub fn is_muting(&self) -> bool {
        self.is_open && self.mutes && !self.shows_timing
    }

    /// Opens or closes it, always with the tuner first.
    pub fn show(&mut self, is_open: bool) {
        (self.is_open, self.shows_timing) = (is_open, false);
    }

    /// The name and the strings that a tab is written for, by their place in [`tunings`].
    pub fn instrument(&self) -> (usize, &'static str, &'static [i32]) {
        let index = self.tuning.max(1);
        (index - 1, TUNINGS[index].name, TUNINGS[index].strings)
    }

    pub fn choose_instrument(&mut self, index: usize) {
        self.tuning = (index + 1).min(TUNINGS.len() - 1);
        self.remember();
    }

    /// The button in the corner that leads to the timing, or back.
    pub fn draw_turn(&mut self, ui: &Ui, notes: &Notes, page: Rect) {
        let place = Rect::from_min_size(page.right_top() + vec2(-102.0, 12.0), vec2(90.0, 26.0));
        let (name, hint) = if self.shows_timing {
            ("Tuning", "Goes back to the tuner.")
        } else {
            ("Timing", "Shows how early or late each of your picks is while the song plays.")
        };
        let response = text_button(ui, place, Id::unique("timing"), name);
        notes.point(&response, Kind::Button, name, hint);
        if response.clicked() {
            self.shows_timing = !self.shows_timing;
        }
    }

    #[cfg(test)]
    pub fn strings(&self) -> &'static [i32] {
        self.instrument().2
    }

    /// The string nearest to the pitch, or the note without strings.
    pub fn target(&self, semitones: f32) -> i32 {
        let distance = |note: &i32| (semitones - *note as f32).abs();
        let strings = TUNINGS[self.tuning].strings.iter().copied();
        let nearest = strings.min_by(|a, b| distance(a).total_cmp(&distance(b)));
        nearest.unwrap_or(semitones.round() as i32)
    }

    /// What there is to say about the pitch.
    fn read_needle(&self, needle: &Needle) -> Reading {
        let heard = needle.semitones.map(|semitones| {
            let target = self.target(semitones);
            (target, 100.0 * (semitones - target as f32))
        });
        let color = match heard {
            Some((_, cents)) if cents.abs() <= IN_TUNE_CENTS => theme::ACCENT,
            Some(_) => theme::TEXT,
            None => theme::TRACK,
        };
        let (name, advice) = match heard {
            Some((target, cents)) => {
                let advice = if cents.abs() <= IN_TUNE_CENTS {
                    "In tune".to_owned()
                } else {
                    let turn = if cents < 0.0 { "tune up" } else { "tune down" };
                    format!("{cents:+.0} cents, {turn}")
                };
                (note_name(target), advice)
            }
            None => ("-".to_owned(), "Play a single string.".to_owned()),
        };
        Reading { heard, name, advice, color }
    }

    /// The same without the strings and settings, for the page for playing.
    pub fn draw_small(&self, ui: &Ui, needle: &Needle, rect: Rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, theme::CORNER, theme::CARD);
        let Reading { heard, name, advice, color } = self.read_needle(needle);
        let place = pos2(rect.left() + 80.0, rect.center().y);
        painter.text(place, Align2::CENTER_CENTER, name, FontId::proportional(54.0), color);
        let scale = Rect::from_min_max(
            pos2(rect.left() + 170.0, rect.top() + 34.0),
            pos2(rect.right() - 30.0, rect.top() + 74.0),
        );
        self.draw_scale(ui, scale, heard.map(|(_, cents)| cents), color);
        let place = pos2(scale.center().x, rect.bottom() - 38.0);
        painter.text(place, Align2::CENTER_CENTER, advice, theme::title(), color);
    }

    pub fn draw(&mut self, ui: &Ui, notes: &Notes, needle: &Needle, rect: Rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, theme::CORNER, theme::CARD);
        let Reading { heard, name, advice, color } = self.read_needle(needle);
        let at = |share: f32| rect.top() + share * rect.height();
        let large = FontId::proportional(84.0);
        painter.text(pos2(rect.center().x, at(0.2)), Align2::CENTER_CENTER, name, large, color);
        let place = pos2(rect.center().x, at(0.38));
        painter.text(place, Align2::CENTER_CENTER, advice, theme::title(), color);
        self.draw_scale(
            ui,
            Rect::from_center_size(pos2(rect.center().x, at(0.52)), vec2(0.7 * rect.width(), 44.0)),
            heard.map(|(_, cents)| cents),
            color,
        );

        let strings = TUNINGS[self.tuning].strings;
        for (index, string) in strings.iter().enumerate() {
            let offset = index as f32 - 0.5 * (strings.len() - 1) as f32;
            let place = pos2(rect.center().x + 74.0 * offset, at(0.69));
            let is_target = heard.is_some_and(|(target, _)| target == *string);
            let (fill, text) = match is_target {
                true if color == theme::ACCENT => (theme::ACCENT, theme::BACKGROUND),
                true => (theme::TRACK, theme::TEXT),
                false => (theme::RAISED, theme::TEXT_WEAK),
            };
            painter.circle_filled(place, 25.0, fill);
            painter.text(place, Align2::CENTER_CENTER, note_name(*string), theme::heading(), text);
        }
        self.draw_settings(ui, notes, pos2(rect.center().x, at(0.88)));
    }

    /// Half a semitone either way, with a mark every ten cents.
    fn draw_scale(&self, ui: &Ui, rect: Rect, cents: Option<f32>, color: Color32) {
        let painter = ui.painter();
        let x = |cents: f32| rect.center().x + cents / 50.0 * rect.width() / 2.0;
        let tuned = Rect::from_x_y_ranges(x(-IN_TUNE_CENTS)..=x(IN_TUNE_CENTS), rect.y_range());
        painter.rect_filled(tuned, 2.0, theme::ACCENT.gamma_multiply(0.2));
        for mark in -5..=5 {
            let height = if mark == 0 { rect.height() } else { 0.4 * rect.height() };
            let place = pos2(x(10.0 * mark as f32), rect.center().y);
            let line = Rect::from_center_size(place, vec2(1.0, height));
            painter.rect_filled(line, 0.0, theme::TEXT_WEAK.gamma_multiply(0.6));
        }
        if let Some(cents) = cents {
            let place = pos2(x(cents.clamp(-50.0, 50.0)), rect.center().y);
            painter.rect_filled(
                Rect::from_center_size(place, vec2(5.0, rect.height())),
                2.0,
                color,
            );
        }
    }

    fn draw_settings(&mut self, ui: &Ui, notes: &Notes, middle: Pos2) {
        let at = |left: f32, width: f32| {
            Rect::from_min_size(middle + vec2(left, -13.0), vec2(width, 26.0))
        };
        let before = (self.reference, self.tuning, self.mutes);
        let response =
            text_button(ui, at(-270.0, 170.0), Id::unique("tuning"), TUNINGS[self.tuning].name);
        let hint = "The strings to tune. Any note goes by the nearest of all twelve.";
        notes.point(&response, Kind::Button, "Tuning", hint);
        Popup::menu(&response).show(|ui| {
            for (index, tuning) in TUNINGS.iter().enumerate() {
                if menu_entry(ui, tuning.name) {
                    self.tuning = index;
                }
            }
        });

        let hint = "What the A above middle C is tuned to. Nearly everyone uses 440 Hz.";
        for (left, direction, step) in [(-70.0, Vec2::LEFT, -1), (70.0, Vec2::RIGHT, 1)] {
            let response = arrow(ui, at(left, 22.0), Id::unique(("reference", step)), direction);
            notes.point(&response, Kind::Button, "Reference", hint);
            if response.clicked() {
                let moved = self.reference + step;
                self.reference = moved.clamp(LOWEST_REFERENCE, HIGHEST_REFERENCE);
            }
        }
        let text = format!("A = {} Hz", self.reference);
        let place = at(-48.0, 118.0);
        ui.painter().text(
            place.center(),
            Align2::CENTER_CENTER,
            text,
            theme::heading(),
            theme::TEXT,
        );
        let response = ui.interact(place, Id::unique("reference"), Sense::click());
        notes.point(&response, Kind::Button, "Reference", hint);
        if response.double_clicked() {
            self.reference = 440;
        }

        let text = if self.mutes { "Muted while tuning" } else { "Heard while tuning" };
        let response = text_button(ui, at(120.0, 150.0), Id::unique("tuner mute"), text);
        let hint = "Whether the plugin is silent while this page is open.";
        notes.point(&response, Kind::Button, "Mute", hint);
        if response.clicked() {
            self.mutes = !self.mutes;
        }
        if before != (self.reference, self.tuning, self.mutes) {
            self.remember();
        }
    }
}

pub fn note_name(note: i32) -> String {
    let (name, octave, _) = self::note(note as f32);
    format!("{name}{octave}")
}
