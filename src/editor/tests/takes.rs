//! The window of the note editor.

use std::f32::consts::TAU;

use super::super::takes::{TakeEditor, WINDOW_SIZE};
use super::*;
use crate::dsp::Frame;
use crate::takes::{Grid, Note, TakeControl, TakeParams};

const RATE: f32 = 48_000.0;
const GRID: Grid = Grid { tempo: 100.0, beat: 0.0, count: 4, unit: 4 };

struct Roll {
    context: Context,
    params: Arc<TakeParams>,
    editor: TakeEditor,
    host: Arc<FakeHost>,
    time: f64,
    canvas: Canvas,
    folder: std::path::PathBuf,
}

impl Drop for Roll {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Plucked notes: when each starts, in seconds, and its pitch.
fn melody(notes: &[(f32, f32)], seconds: f32) -> Vec<Frame> {
    let mut phase = 0.0f64;
    (0..(seconds * RATE) as usize)
        .map(|i| {
            let t = i as f32 / RATE;
            let (start, pitch) = *notes.iter().rev().find(|(start, _)| *start <= t).unwrap();
            let vibrato = 0.25 * (TAU * 5.0 * t).sin() * (t - start).min(1.0);
            phase += f64::from(440.0 * ((pitch + vibrato - 69.0) / 12.0).exp2() / RATE);
            let wave = |h: f64| (std::f64::consts::TAU * (h * phase).fract()).sin() / h;
            let level = 0.3 * (-1.5 * (t - start)).exp() * ((t - start) / 0.003).min(1.0);
            [level * (1..=6).map(|h| wave(f64::from(h))).sum::<f64>() as f32; 2]
        })
        .collect()
}

const MELODY: [(f32, f32); 6] =
    [(0.0, 57.0), (0.6, 60.0), (1.2, 62.4), (1.8, 64.0), (2.6, 62.0), (3.2, 57.0)];

impl Roll {
    fn new(name: &str) -> Self {
        let name = format!("mercy notes window {name} {}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let control = TakeControl::saving_in(Some(folder.clone()));
        control.activate(RATE);
        let params = Arc::new(TakeParams::with(control));
        let host = Arc::new(FakeHost::default());
        host.applies.store(true, Ordering::Relaxed);
        let mut roll = Self {
            context: Context::default(),
            editor: TakeEditor::new(params.clone()),
            params,
            host,
            time: 0.0,
            canvas: Canvas::default(),
            folder,
        };
        roll.editor.folder = Some(roll.folder.clone());
        theme::apply(&roll.context);
        roll.frame(vec![]);
        roll
    }

    fn with_take(name: &str) -> Self {
        let mut roll = Self::new(name);
        let control = &roll.params.control;
        control.arm();
        let sound = melody(&MELODY, 4.4);
        let (left, right): (Vec<f32>, Vec<f32>) = sound.iter().map(|x| (x[0], x[1])).unzip();
        control.hear(Some(0), Some(GRID), &left, &right, RATE);
        assert!(control.hear(None, None, &[0.0], &[0.0], RATE));
        control.finish();
        roll.frame(vec![]);
        assert_eq!(roll.notes().len(), MELODY.len());
        roll
    }

    fn notes(&self) -> Vec<Note> {
        self.params.control.view().notes
    }

    fn frame_with(&mut self, mut events: Vec<Event>, modifiers: Modifiers) -> FullOutput {
        events.insert(0, Event::ModifiersChanged(modifiers));
        self.time += 0.1;
        let size = vec2(WINDOW_SIZE.width, WINDOW_SIZE.height);
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let host = GuiContext::new(self.host.clone());
        let mut output = self.context.run_ui(input, |ui| self.editor.draw(ui, &host));
        self.canvas.take(&mut output.textures_delta);
        output
    }

    fn frame(&mut self, events: Vec<Event>) -> FullOutput {
        self.frame_with(events, Modifiers::default())
    }

    fn texts(&mut self) -> Vec<(String, Rect)> {
        let output = self.frame(vec![]);
        let texts = output.shapes.iter().filter_map(|clipped| match &clipped.shape {
            Shape::Text(text) if !text.galley.text().is_empty() => {
                Some((text.galley.text().to_owned(), text.visual_bounding_rect()))
            }
            _ => None,
        });
        texts.collect()
    }

    fn centre_of(&mut self, text: &str) -> Pos2 {
        let texts = self.texts();
        texts.iter().find(|(found, _)| found == text).expect(text).1.center()
    }

    fn click_with(&mut self, at: Pos2, modifiers: Modifiers) {
        // Long after the last, or two would be a double click.
        self.time += 1.0;
        for pressed in [true, false] {
            let event = Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers,
            };
            self.frame_with(vec![Event::PointerMoved(at), event], modifiers);
        }
    }

    fn click(&mut self, at: Pos2) {
        self.click_with(at, Modifiers::default());
    }

    fn drag(&mut self, from: Pos2, by: egui::Vec2) {
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![button(from, true)]);
        self.frame(vec![Event::PointerMoved(from + 0.5 * by)]);
        self.frame(vec![Event::PointerMoved(from + by)]);
        self.frame(vec![button(from + by, false)]);
        self.frame(vec![]);
    }

    /// The middle of a note, and how high a semitone is, by the names beside the rows.
    fn place(&mut self, index: usize) -> (Pos2, f32) {
        let [c, a] = ["C4", "A3"].map(|name| self.centre_of_key(name).y);
        let semitone = (a - c) / 3.0;
        let note = self.notes()[index].clone();
        let seconds = 0.5 * (note.from + note.to) as f32 * crate::takes::STEP;
        let (left, right) = (56.0, WINDOW_SIZE.width - 12.0);
        let x = left + seconds / 4.4 * (right - left);
        (pos2(x, c - (note.target() - 60.0) * semitone), semitone)
    }

    fn centre_of_key(&mut self, name: &str) -> Pos2 {
        let texts = self.texts();
        let key = texts.iter().find(|(text, rect)| text == name && rect.right() < 56.0);
        key.expect(name).1.center()
    }
}

#[test]
fn every_text_of_the_note_editor_fits_and_touches_no_other() {
    let window = Rect::from_min_size(Pos2::ZERO, vec2(WINDOW_SIZE.width, WINDOW_SIZE.height));
    let check = |roll: &mut Roll, state: &str| {
        let texts = roll.texts();
        for (index, (text, rect)) in texts.iter().enumerate() {
            assert!(window.contains_rect(*rect), "{state}: {text} leaves the window");
            for (other, place) in &texts[..index] {
                let touches = rect.shrink(1.0).intersects(place.shrink(1.0));
                assert!(!touches, "{state}: {text} touches {other}");
            }
        }
    };
    let mut roll = Roll::new("texts");
    check(&mut roll, "empty");
    roll.params.control.arm();
    check(&mut roll, "armed");
    let mut roll = Roll::with_take("texts of a take");
    check(&mut roll, "take");
    let (note, _) = roll.place(2);
    roll.click(note);
    check(&mut roll, "one note");
}

#[test]
fn dragging_a_note_moves_it_alone_to_a_whole_semitone_as_one_change() {
    let mut roll = Roll::with_take("drag");
    let before = roll.notes();
    let (note, semitone) = roll.place(2);
    roll.host.requests.lock().unwrap().clear();
    roll.drag(note, vec2(3.0, -1.8 * semitone));
    let after = roll.notes();
    assert!((after[2].target() - 64.0).abs() < 0.001, "{:?}", after[2]);
    for index in [0, 1, 3, 4, 5] {
        assert_eq!(after[index], before[index]);
    }
    let requests = std::mem::take(&mut *roll.host.requests.lock().unwrap());
    let sets = requests.iter().filter(|(action, ..)| *action == "set").count();
    assert_eq!(sets, 1, "the host saves the state once");

    let undo = roll.centre_of("Undo");
    roll.click(undo);
    assert_eq!(roll.notes(), before);
    let redo = roll.centre_of("Redo");
    roll.click(redo);
    assert_eq!(roll.notes(), after);
}

#[test]
fn buttons_change_the_chosen_notes_or_all_of_them() {
    let mut roll = Roll::with_take("buttons");
    let before = roll.notes();
    assert!((before[2].pitch - 62.4).abs() < 0.1, "{:?}", before[2]);
    let tune = roll.centre_of("In tune");
    roll.click(tune);
    for note in roll.notes() {
        assert!((note.target() - note.target().round()).abs() < 0.001, "{note:?}");
    }
    let (first, second) = (roll.place(0).0, roll.place(3).0);
    roll.click(first);
    roll.click_with(second, Modifiers::COMMAND);
    let up = roll.centre_of("Up 1");
    let tuned = roll.notes();
    roll.click(up);
    for (index, (note, tuned)) in roll.notes().iter().zip(&tuned).enumerate() {
        let moved = if [0, 3].contains(&index) { 1.0 } else { 0.0 };
        assert!((note.shift - tuned.shift - moved).abs() < 0.001, "{index}: {note:?}");
    }
    // Beside the notes, a click chooses none, which is all of them.
    let empty = pos2(first.x, 80.0);
    roll.click(empty);
    let reset = roll.centre_of("As played");
    roll.click(reset);
    assert_eq!(roll.notes(), before);
}

#[test]
fn a_slider_sets_the_vibrato_of_the_chosen_note() {
    let mut roll = Roll::with_take("slider");
    let (note, _) = roll.place(3);
    roll.click(note);
    let slider = roll.centre_of("Vibrato");
    roll.drag(slider, vec2(-60.0, 0.0));
    let notes = roll.notes();
    assert_eq!(notes[3].vibrato, 0.0);
    assert!(notes.iter().enumerate().all(|(index, note)| index == 3 || note.vibrato == 1.0));
}

#[test]
fn a_take_is_exported_as_tab_and_as_midi() {
    let mut roll = Roll::with_take("export");
    for (entry, file) in [("Tab, Standard", "Tab 1.musicxml"), ("MIDI", "Tab 1.mid")] {
        let export = roll.centre_of("Export");
        roll.click(export);
        roll.frame(vec![]);
        let entry = roll.centre_of(entry);
        roll.click(entry);
        let written = std::fs::read(roll.folder.join(file)).unwrap();
        assert!(!written.is_empty());
        let texts = roll.texts();
        assert!(
            texts.iter().any(|(text, _)| text.starts_with(&format!("Saved {file}"))),
            "{texts:?}"
        );
    }
    let xml = std::fs::read_to_string(roll.folder.join("Tab 1.musicxml")).unwrap();
    // At 100 beats a minute 0.6 s are a quarter note, as the first three notes last.
    assert!(xml.matches("<type>quarter</type>").count() >= 3, "{xml}");
}

/// Draws the note editor into `target/window`, with the tab of what it shows beside it.
#[test]
#[ignore = "draws files"]
fn draw_takes() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/window");
    std::fs::create_dir_all(&folder).unwrap();
    let save = |roll: &mut Roll, name: &str| {
        let output = roll.frame(vec![]);
        let shapes = roll.context.tessellate(output.shapes, output.pixels_per_point);
        let size = [WINDOW_SIZE.width as usize, WINDOW_SIZE.height as usize];
        let image = roll.canvas.paint(size, &shapes);
        std::fs::write(folder.join(name).with_extension("ppm"), image).unwrap();
    };
    save(&mut Roll::new("drawn empty"), "notes-empty");
    let mut roll = Roll::with_take("drawn");
    let (note, semitone) = roll.place(2);
    roll.drag(note, vec2(0.0, 1.4 * semitone));
    roll.params.control.hear(Some(120_000), None, &[0.0], &[0.0], RATE);
    save(&mut roll, "notes");
    let strings = [40, 45, 50, 55, 59, 64];
    let (xml, _) = crate::takes::tab::music_xml(&roll.notes(), &GRID, &strings);
    std::fs::write(folder.join("notes.musicxml"), xml).unwrap();
}
