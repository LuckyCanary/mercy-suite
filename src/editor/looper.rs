//! The looper, in place of a page.

use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use egui::{Align2, Color32, Id, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use super::controls::{Control, KNOB_SIZE, Kind, Notes, Origin, Panel};
use super::files::Picker;
use super::{help, theme};
use crate::dsp::looper::{Command, LONGEST_SECONDS, LoopControl, State};
use crate::files::Status;
use crate::params::LooperParams;
use crate::pedal::Press;
use crate::wav;

fn color(state: State) -> Color32 {
    match state {
        State::Armed | State::Recording | State::Adding => theme::WARNING,
        State::Playing => theme::ACCENT,
        State::Empty | State::Stopped => theme::TEXT_WEAK,
    }
}

const PEDAL_HINT: &str = "For a pedal: right-click a button, then choose Param > Learn in Reaper and \
                          press the pedal. Set it to send only while you hold it.";

/// Saves loops as files, and says how that went.
#[derive(Default)]
pub struct Saver {
    is_waiting: bool,
    message: String,
}

impl Saver {
    fn ask(&mut self, control: &LoopControl) {
        control.ask_copy();
        self.is_waiting = true;
        self.message = "Saving...".to_owned();
    }

    /// Returns whether a loop was just saved.
    fn update(&mut self, params: &LooperParams) -> bool {
        if !self.is_waiting {
            return false;
        }
        let Some(copy) = params.control.take_copy() else { return false };
        self.is_waiting = false;
        let saved = copy.map_err(str::to_owned).and_then(|(sample_rate, frames)| {
            let folder = folder().ok_or("There is no folder for music")?;
            save(&folder, &wav::write(sample_rate as u32, &frames))
                .map_err(|error| format!("Can't save in {}: {error}", folder.display()))
        });
        match saved {
            Ok(path) => {
                self.message = format!("Saved as {}", path.display());
                params.file.adopt(path.to_str().unwrap_or_default());
                true
            }
            Err(why) => {
                self.message = why;
                params.control.mark_changed();
                false
            }
        }
    }
}

/// Where loops are saved.
fn folder() -> Option<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    Some(Path::new(&home).join("Music").join("Mercy Suite"))
}

/// Has a file chosen, from where loops are saved at first.
pub fn pick(picker: &mut Picker, params: &LooperParams) {
    if let Some(folder) = folder().filter(|folder| folder.is_dir()) {
        picker.start_in(folder);
    }
    picker.open(params.file.clone(), "Loop".to_owned());
}

/// Writes the first file whose name is free.
fn save(folder: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    let mut number = 1;
    loop {
        let path = folder.join(format!("Loop {number}.wav"));
        match std::fs::File::create_new(&path) {
            Ok(mut file) => return file.write_all(bytes).map(|()| path),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => number += 1,
            Err(error) => return Err(error),
        }
    }
}

/// The way in, in the header. It fills up as the loop goes around.
pub fn draw_button(ui: &Ui, rect: Rect, control: &LoopControl, is_open: bool) -> egui::Response {
    let response = ui.interact(rect, Id::unique("looper"), Sense::click());
    let sight = control.sight();
    let painter = ui.painter();
    if sight.length > 0.0 && !matches!(sight.state, State::Empty | State::Stopped) {
        let share = (sight.position / sight.length).clamp(0.0, 1.0);
        let done = Rect::from_min_size(rect.min, vec2(share * rect.width(), rect.height()));
        painter.rect_filled(done, 5.0, color(sight.state).gamma_multiply(0.35));
    }
    let edge =
        if is_open || sight.state != State::Empty { color(sight.state) } else { theme::TRACK };
    painter.rect_stroke(rect, 5.0, Stroke::new(1.0, edge), StrokeKind::Inside);
    let text = if is_open || response.hovered() { theme::TEXT } else { theme::TEXT_WEAK };
    painter.text(rect.center(), Align2::CENTER_CENTER, "Loop", theme::value(), text);
    response
}

#[derive(Clone, Copy)]
enum Action {
    Send(Command),
    Save,
    Open,
}

/// Returns whether to choose a file to open.
pub fn draw(panel: &Panel, rect: Rect, params: &LooperParams, saver: &mut Saver) -> bool {
    let Panel { ui, hand, .. } = *panel;
    let control = &*params.control;
    // The host saves which file it is.
    if saver.update(params) | params.forget_cleared() {
        hand.mark_edit();
    }
    control.tidy();
    let mut opens = false;
    let painter = ui.painter();
    painter.rect_filled(rect, theme::CORNER, theme::CARD);
    let sight = control.sight();
    let color = color(sight.state);
    let at = |share: f32| rect.top() + share * rect.height();

    let (title, advice) = match sight.state {
        State::Empty => {
            ("Ready", "Click Record and play. You need no pedal: it waits for your first note.")
        }
        State::Armed => ("Waiting for you", "Recording starts with the first note you play."),
        State::Recording => {
            ("Recording", "It starts to play by itself after its length, or when you click.")
        }
        State::Playing => ("Playing", "Click Add to play something on top."),
        State::Adding => {
            ("Adding", "All you play goes into the loop, around and around, until you click.")
        }
        State::Stopped => ("Stopped", "Play starts it over. Clear makes room for another."),
    };
    let middle = rect.center().x;
    painter.text(pos2(middle, at(0.08)), Align2::CENTER_CENTER, title, theme::title(), color);
    let place = pos2(middle, at(0.15));
    painter.text(place, Align2::CENTER_CENTER, advice, theme::value(), theme::TEXT_WEAK);

    let wave =
        Rect::from_min_max(pos2(rect.left() + 24.0, at(0.21)), pos2(rect.right() - 24.0, at(0.52)));
    draw_wave(ui, wave, control, color);

    let record = match sight.state {
        State::Empty => ("Record", help::LOOP_RECORD),
        State::Armed => ("Start now", help::LOOP_RECORD),
        State::Recording => ("Play", help::LOOP_RECORD),
        State::Playing => ("Add", help::LOOP_ADD),
        State::Adding => ("Done", help::LOOP_ADD),
        State::Stopped => ("Play", help::LOOP_STOP),
    };
    let has_loop = matches!(sight.state, State::Playing | State::Adding | State::Stopped);
    let can_save = !saver.is_waiting && matches!(sight.state, State::Playing | State::Stopped);
    let can_stop = has_loop && sight.state != State::Stopped;
    // Not while something is recorded, which would be gone.
    let can_open = matches!(sight.state, State::Empty | State::Playing | State::Stopped);
    let undo = if sight.undone { "Redo" } else { "Undo" };
    let buttons = [
        (Action::Send(Command::Record), record.0, record.1, true),
        (Action::Send(Command::Stop), "Stop", help::LOOP_STOP, can_stop),
        (Action::Send(Command::Undo), undo, help::LOOP_UNDO, sight.can_undo),
        (Action::Send(Command::Clear), "Clear", help::LOOP_CLEAR, sight.state != State::Empty),
        (Action::Save, "Save", help::LOOP_SAVE, can_save),
        (Action::Open, "Open", help::LOOP_OPEN, can_open),
    ];
    for (index, (action, name, hint, works)) in buttons.into_iter().enumerate() {
        let left = middle - 446.0 + 150.0 * index as f32;
        let place = Rect::from_min_size(pos2(left, at(0.57)), vec2(142.0, 40.0));
        let response = button(ui, hand.notes, place, name, hint, works, index == 0, color);
        if let Action::Send(command) = action {
            hand.offer_to_pedal(&response, Press::Loop(command));
        }
        if works && response.clicked() {
            match action {
                Action::Send(command) => {
                    control.send(command);
                    if !saver.is_waiting {
                        saver.message.clear();
                    }
                }
                Action::Save => saver.ask(control),
                Action::Open => {
                    saver.message.clear();
                    opens = true;
                }
            }
        }
    }
    let place = pos2(middle, at(0.57) + 54.0);
    let tell = |text: &str, color| {
        painter.text(place, Align2::CENTER_CENTER, text, theme::small(), color);
    };
    let name = || Path::new(&params.file.path()).display().to_string();
    match params.file.status() {
        _ if !saver.message.is_empty() => tell(&saver.message, theme::TEXT_WEAK),
        Status::Empty => tell(PEDAL_HINT, theme::TEXT_WEAK),
        Status::Loading => {
            ui.request_repaint();
            tell("Opening...", theme::TEXT_WEAK);
        }
        Status::Ready if control.is_changed() => {
            tell(
                "Changed since it was saved. Save it again to bring it back like this.",
                theme::WARNING,
            );
        }
        Status::Ready => {
            tell(&format!("Comes back with the project, from {}", name()), theme::TEXT_WEAK);
        }
        Status::Failed(why) => tell(&format!("Can't open {}: {why}", name()), theme::WARNING),
    }

    let knobs: [(Control, &str); 3] = [
        (
            Control { label: "Length", setting: (&params.length).into(), origin: Origin::Minimum },
            help::LOOP_LENGTH,
        ),
        (
            Control { label: "Waits", setting: (&params.waits).into(), origin: Origin::Minimum },
            help::LOOP_WAITS,
        ),
        (
            Control { label: "Level", setting: (&params.level).into(), origin: Origin::Minimum },
            help::LOOP_LEVEL,
        ),
    ];
    let knob = |index: f32| {
        Rect::from_min_size(pos2(middle + 110.0 * index - KNOB_SIZE.x / 2.0, at(0.74)), KNOB_SIZE)
    };
    let [length, waits, level] = knobs;
    panel.knob(knob(-1.0), length.0, length.1, None);
    let chip = Rect::from_center_size(knob(0.0).center() - vec2(0.0, 18.0), vec2(92.0, 24.0));
    panel.chip(chip, Control { label: "Wait for note", ..waits.0 }, waits.1, None);
    panel.knob(knob(1.0), level.0, level.1, None);
    opens
}

#[expect(clippy::too_many_arguments, reason = "the state of one frame")]
fn button(
    ui: &Ui,
    notes: &Notes,
    rect: Rect,
    name: &'static str,
    hint: &'static str,
    works: bool,
    is_main: bool,
    color: Color32,
) -> egui::Response {
    // Also while it does nothing it can be taught to a pedal.
    let id = Id::unique(("looper button", rect.left() as i32));
    let response = ui.interact(rect, id, Sense::click());
    notes.point(&response, Kind::Button, name, hint);
    let lit = works && response.hovered();
    let body = match (is_main, lit) {
        (true, _) => color.gamma_multiply(if lit { 0.45 } else { 0.3 }),
        (false, true) => theme::TRACK,
        (false, false) => theme::RAISED,
    };
    ui.painter().rect_filled(rect, 6.0, theme::dim_unless(works, body));
    if is_main {
        ui.painter().rect_stroke(rect, 6.0, Stroke::new(1.0, color), StrokeKind::Inside);
    }
    let text = theme::dim_unless(works, theme::TEXT);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, name, theme::heading(), text);
    response
}

/// The loop from its start to its end, and where it is.
fn draw_wave(ui: &Ui, rect: Rect, control: &LoopControl, color: Color32) {
    let painter = ui.painter();
    painter.rect_filled(rect, 6.0, theme::BACKGROUND);
    let sight = control.sight();
    if sight.state == State::Empty || sight.length <= 0.0 {
        return;
    }
    // Without an end yet, the picture grows with the recording.
    let is_open = sight.state == State::Recording && sight.length >= LONGEST_SECONDS - 0.01;
    let length = if is_open { sight.position.max(4.0) } else { sight.length };
    let step = 4.0;
    let count = (rect.width() / step) as usize;
    let has_wave = sight.state != State::Armed;
    for index in (0..count).filter(|_| has_wave) {
        let seconds = (index as f32 + 0.5) / count as f32 * length;
        if sight.state == State::Recording && seconds > sight.position {
            break;
        }
        // In dB, or soft playing would hardly show.
        let height = (1.0 + crate::dsp::gain_to_db(control.peak(seconds)) / 48.0).clamp(0.02, 1.0);
        let center = pos2(rect.left() + (index as f32 + 0.5) * step, rect.center().y);
        let bar = Rect::from_center_size(center, vec2(2.5, height * (rect.height() - 12.0)));
        let passed = seconds <= sight.position;
        painter.rect_filled(bar, 1.0, color.gamma_multiply(if passed { 0.95 } else { 0.4 }));
    }
    let x = rect.left() + (sight.position / length).clamp(0.0, 1.0) * rect.width();
    painter.vline(x, rect.y_range(), Stroke::new(2.0, theme::TEXT));
    let text =
        format!("{:.1} / {:.1} s", sight.position, if is_open { sight.position } else { length });
    let place = rect.right_bottom() - vec2(6.0, 4.0);
    painter.text(place, Align2::RIGHT_BOTTOM, text, theme::small(), theme::TEXT_WEAK);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_loop_never_replaces_another() {
        let folder = std::env::temp_dir().join(format!("eightfold loops {}", std::process::id()));
        let first = save(&folder, b"one").unwrap();
        let second = save(&folder, b"two").unwrap();
        assert_ne!(first, second);
        assert_eq!(std::fs::read(first).unwrap(), b"one");
        assert_eq!(std::fs::read(second).unwrap(), b"two");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
