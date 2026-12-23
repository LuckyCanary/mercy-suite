use std::sync::atomic::Ordering;

use egui::{Align2, Rect, Stroke, StrokeKind, Ui, pos2, vec2};

use super::meters::Meters;
use super::theme;

const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
/// Concert pitch, for A above middle C.
const A4_HZ: f32 = 440.0;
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

/// What shows in the tuner's place until a click starts it.
pub fn draw_button(ui: &Ui, rect: Rect) {
    let button = Rect::from_center_size(rect.center(), vec2(60.0, 24.0));
    let color = if ui.rect_contains_pointer(rect) { theme::TEXT } else { theme::TEXT_WEAK };
    ui.painter().rect_stroke(button, 4.0, Stroke::new(1.0, color), StrokeKind::Inside);
    ui.painter().text(button.center(), Align2::CENTER_CENTER, "Tuner", theme::small(), color);
}

/// The pitch as drawn, in semitones on the MIDI scale (A4 is 69).
#[derive(Default)]
pub struct Needle {
    semitones: Option<f32>,
    since_note: f32,
}

impl Needle {
    pub fn update(&mut self, meters: &Meters, seconds: f32) {
        let hz = meters.pitch.swap(0.0, Ordering::Relaxed);
        if hz <= 0.0 {
            self.since_note += seconds;
            if self.since_note > HOLD_SECONDS {
                self.semitones = None;
            }
            return;
        }
        self.since_note = 0.0;
        let heard = 69.0 + 12.0 * (hz / A4_HZ).log2();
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
