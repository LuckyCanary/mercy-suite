//! The window of Mercy Mix.

use super::super::mix::{MixEditor, WINDOW_SIZE};
use super::*;
use crate::mix::{Channel, MixParams, Role, Track, Tracks};

const RATE: f32 = 48_000.0;

struct Table {
    context: Context,
    editor: MixEditor,
    host: Arc<FakeHost>,
    tracks: Vec<Arc<Track>>,
    time: f64,
    canvas: Canvas,
}

/// A song with four tracks that are far from balanced.
const SONG: [(&str, f32); 4] =
    [("Drums", 0.9), ("Guitar as bass", 0.03), ("Rhythm guitar", 0.8), ("Lead", 0.02)];

impl Table {
    fn new() -> Self {
        let params = Arc::new(MixParams::default());
        // The window keeps it for good, as it does the plugin's own.
        let list: &'static Tracks = Box::leak(Box::default());
        list.join(&params.track);
        params.track.tell_name("Master");
        let mut tracks = vec![params.track.clone()];
        for (index, (name, gain)) in SONG.into_iter().enumerate() {
            let track = Arc::new(Track::default());
            track.tell_name(name);
            list.join(&track);
            let hz = 110.0 * (index + 1) as f32;
            let sound: Vec<f32> = (0..5 * RATE as usize)
                .map(|i| gain * (std::f32::consts::TAU * hz * i as f32 / RATE).sin())
                .collect();
            Channel::new(RATE).process(&track, true, &mut sound.clone(), &mut sound.clone());
            tracks.push(track);
        }
        let host = Arc::new(FakeHost::default());
        host.applies.store(true, Ordering::Relaxed);
        let mut table = Self {
            context: Context::default(),
            editor: MixEditor::new(params, list),
            host,
            tracks,
            time: 0.0,
            canvas: Canvas::default(),
        };
        theme::apply(&table.context);
        table.frame(vec![]);
        table
    }

    fn frame(&mut self, events: Vec<Event>) -> FullOutput {
        self.time += 0.4;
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

    fn click_on(&mut self, text: &str) {
        let texts = self.texts();
        let at = texts.iter().find(|(found, _)| found == text).expect(text).1.center();
        for pressed in [true, false] {
            self.frame(vec![Event::PointerMoved(at), super::button(at, pressed)]);
        }
        self.frame(vec![]);
    }

    fn levels(&self) -> Vec<f32> {
        self.tracks.iter().map(|track| track.level_db()).collect()
    }
}

#[test]
fn every_text_of_the_mix_fits_and_touches_no_other() {
    let mut table = Table::new();
    table.click_on("Balance");
    let window = Rect::from_min_size(Pos2::ZERO, vec2(WINDOW_SIZE.width, WINDOW_SIZE.height));
    let texts = table.texts();
    for (index, (text, rect)) in texts.iter().enumerate() {
        assert!(window.contains_rect(*rect), "{text} leaves the window");
        for (other, place) in &texts[..index] {
            assert!(!rect.shrink(1.0).intersects(place.shrink(1.0)), "{text} touches {other}");
        }
    }
}

#[test]
fn one_click_balances_all_tracks_and_another_takes_it_back() {
    let mut table = Table::new();
    let before = table.levels();
    table.host.requests.lock().unwrap().clear();
    table.click_on("Balance");
    let after = table.levels();
    assert_eq!(after[0], 0.0, "the master stays");
    assert!(after[1] < -10.0 && after[3] < -10.0, "the loud ones go down: {after:?}");
    assert!(after[2] > after[1] && after[4] > after[3], "{after:?}");
    let sets = table.host.requests.lock().unwrap();
    assert!(sets.iter().any(|(action, name, _)| *action == "set" && name == "Mix Edits"));
    drop(sets);
    table.click_on("Undo balance");
    assert_eq!(table.levels(), before);
    table.click_on("Undo balance");
    assert_eq!(table.levels(), after);
}

#[test]
fn a_role_and_a_name_can_be_changed() {
    let mut table = Table::new();
    assert_eq!(table.tracks[4].role(), Role::Melody);
    table.click_on("Melody");
    table.click_on("Harmony");
    assert_eq!(table.tracks[4].role(), Role::Harmony);
    table.click_on("Lead");
    table.frame(vec![Event::Text(" two".to_owned())]);
    let modifiers = Modifiers::default();
    let enter =
        Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers };
    table.frame(vec![enter]);
    assert_eq!(table.tracks[4].name(), "Lead two");
}

/// Draws the mix into `target/window`.
#[test]
#[ignore = "draws files"]
fn draw_mix() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/window");
    std::fs::create_dir_all(&folder).unwrap();
    let mut table = Table::new();
    table.click_on("Balance");
    let output = table.frame(vec![Event::PointerMoved(Pos2::ZERO)]);
    let shapes = table.context.tessellate(output.shapes, output.pixels_per_point);
    let size = [WINDOW_SIZE.width as usize, WINDOW_SIZE.height as usize];
    std::fs::write(folder.join("mix.ppm"), table.canvas.paint(size, &shapes)).unwrap();
}
