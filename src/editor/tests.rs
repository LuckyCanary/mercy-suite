//! Runs the window without a display.

mod canvas;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use egui::{
    Context, Event, FullOutput, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton,
    Pos2, RawInput, Shape, TouchPhase,
};
use nice_plug::context::gui::GuiContextInner;
use nice_plug::prelude::*;

use super::*;
use crate::params::{CopyParams, EffectParams};
use canvas::Canvas;

/// Records what the window asks of the host, and applies it only if told to.
#[derive(Default)]
struct FakeHost {
    requests: Mutex<Vec<(&'static str, String, f32)>>,
    applies: AtomicBool,
}

impl FakeHost {
    fn record(&self, action: &'static str, param: ParamPtr, value: f32) {
        // SAFETY: the test keeps the parameters alive.
        let name = unsafe { param.name() }.to_owned();
        self.requests.lock().unwrap().push((action, name, value));
    }
}

impl GuiContextInner for FakeHost {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Vst3
    }

    unsafe fn raw_begin_set_parameter(&self, param: ParamPtr) {
        self.record("begin", param, 0.0);
    }

    unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, normalized: f32) {
        self.record("set", param, normalized);
        if self.applies.load(Ordering::Relaxed) {
            // SAFETY: the test keeps the parameters alive and uses them on one thread.
            unsafe { param._internal_set_normalized_value(normalized) };
        }
    }

    unsafe fn raw_end_set_parameter(&self, param: ParamPtr) {
        self.record("end", param, 0.0);
    }

    fn get_state(&self) -> PluginState {
        unimplemented!()
    }

    fn set_state(&self, _state: PluginState) {
        unimplemented!()
    }

    fn request_restart(&self) {}
}

struct Window {
    context: Context,
    editor: EightfoldEditor,
    host: Arc<FakeHost>,
    time: f64,
    canvas: Canvas,
}

impl Window {
    fn new() -> Self {
        let editor = EightfoldEditor {
            params: Arc::default(),
            meters: Arc::default(),
            bars: Bars::default(),
            needle: Needle::default(),
            page: Page::default(),
            chain: Chain::default(),
            notes: Notes::default(),
            layer: 0,
            library: Library::open(None),
            browser: Browser::default(),
            picker: modulation::Picker::default(),
            notice: String::new(),
            host: None,
        };
        let mut window = Self {
            context: Context::default(),
            editor,
            host: Arc::default(),
            time: 0.0,
            canvas: Canvas::default(),
        };
        theme::apply(&window.context);
        window.frame(vec![]);
        window
    }

    /// One whose host does as it is asked.
    fn with_host() -> Self {
        let window = Self::new();
        window.host.applies.store(true, Ordering::Relaxed);
        window
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![button(from, true)]);
        self.frame(vec![Event::PointerMoved(from + vec2(20.0, 0.0))]);
        self.frame(vec![Event::PointerMoved(to)]);
        self.frame(vec![button(to, false)]);
        self.frame(vec![Event::PointerMoved(Pos2::ZERO)]);
    }

    fn press(&mut self, key: Key) {
        for pressed in [true, false] {
            let modifiers = Modifiers::default();
            let event = Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
            self.frame(vec![event]);
        }
    }

    /// The names on the tiles of the chain, in order.
    fn chain(&mut self) -> Vec<String> {
        assert_eq!(self.editor.page, Page::Chain);
        let area = self.chain_area();
        let mut tiles: Vec<_> =
            self.texts().into_iter().filter(|(_, rect)| area.contains_rect(*rect)).collect();
        tiles.sort_by_key(|(_, rect)| ((rect.center().y / 20.0) as i32, rect.center().x as i32));
        tiles.into_iter().map(|(text, _)| text).collect()
    }

    /// Where the tiles are.
    fn chain_area(&self) -> Rect {
        let top = MARGIN + HEADER_HEIGHT + LAYERS_HEIGHT + GAP + 34.0;
        Rect::from_min_size(pos2(MARGIN + 246.0, top), vec2(880.0, 206.0))
    }

    /// A name on a tile rather than on the card below or in the list beside.
    fn tile(&mut self, name: &str) -> Pos2 {
        let area = self.chain_area();
        let texts = self.texts();
        let found = texts.iter().find(|(text, at)| text == name && area.contains_rect(*at));
        found.unwrap_or_else(|| panic!("no tile {name}")).1.center()
    }

    /// A name in the list of all effects.
    fn entry(&mut self, name: &str) -> Pos2 {
        let texts = self.texts();
        // The last, as some groups are called like one of their effects.
        let found = texts.iter().rfind(|(text, at)| text == name && at.right() < 246.0);
        found.unwrap_or_else(|| panic!("no entry {name}")).1.center()
    }

    fn frame(&mut self, events: Vec<Event>) -> FullOutput {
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

    fn texts(&mut self) -> Vec<(String, Rect)> {
        self.frame(vec![])
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Text(text) if !text.galley.text().is_empty() => {
                    // Only what can be seen, as lists go on beyond what they show.
                    let seen = text.visual_bounding_rect().intersect(clipped.clip_rect);
                    seen.is_positive().then(|| (text.galley.text().to_owned(), seen))
                }
                _ => None,
            })
            .collect()
    }

    fn centre_of(&mut self, text: &str) -> Pos2 {
        let texts = self.texts();
        texts.iter().find(|(found, _)| found == text).expect(text).1.center()
    }

    fn click(&mut self, at: Pos2) {
        for pressed in [true, false] {
            self.frame(vec![Event::PointerMoved(at), button(at, pressed)]);
        }
    }

    fn show(&mut self, page: Page) {
        let tab = self.centre_of(page.name());
        self.click(tab);
        assert_eq!(self.editor.page, page);
    }

    fn requests(&self) -> Vec<(&'static str, String, f32)> {
        std::mem::take(&mut self.host.requests.lock().unwrap())
    }
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    }
}

#[test]
fn every_text_fits_the_window_and_touches_no_other() {
    let mut window = Window::new();
    let stages = Stage::ALL.map(|stage| {
        window.editor.params.show(0, stage, !(stage as usize).is_multiple_of(4));
        stage
    });
    let copies = [Stage::SynthVoice, Stage::SynthVoice, Stage::Compressor];
    window.editor.params.set_copies(0, copies.map(|stage| copy(stage, Some(stages[2]))).into());
    let loud = crate::dsp::chain::Levels {
        output_peak: [1.5; 2],
        limiter_db: 40.0,
        layers: [crate::dsp::Reduction { gate_db: 40.0, compressor_db: 40.0 }; LAYERS],
    };
    window.editor.meters.raise(&loud);
    let bounds = Rect::from_min_size(Pos2::ZERO, vec2(WINDOW_SIZE.width, WINDOW_SIZE.height));
    let mut drawn = 0;
    for page in Page::ALL {
        window.editor.page = page;
        let texts = window.texts();
        drawn += texts.len();
        for (index, (text, rect)) in texts.iter().enumerate() {
            assert!(bounds.contains_rect(*rect), "{text:?} leaves the window at {rect:?}");
            for (other, other_rect) in &texts[index + 1..] {
                let overlap = rect.intersect(*other_rect);
                assert!(
                    overlap.width() <= 0.0 || overlap.height() <= 0.0,
                    "{text:?} overlaps {other:?} on {page:?}"
                );
            }
        }
    }
    window.editor.browser.is_open = true;
    window
        .editor
        .params
        .set_sound_name(0, "A name far too long to fit between the arrows".to_owned());
    let texts = window.texts();
    assert!(texts.len() > 100, "only {} texts in the browser", texts.len());
    for (index, (text, rect)) in texts.iter().enumerate() {
        assert!(bounds.contains_rect(*rect), "{text:?} leaves the window at {rect:?}");
        for (other, other_rect) in &texts[index + 1..] {
            let overlap = rect.intersect(*other_rect);
            assert!(
                overlap.width() <= 0.0 || overlap.height() <= 0.0,
                "{text:?} overlaps {other:?} in the browser"
            );
        }
    }
    assert!(drawn > 100, "only {drawn} texts drawn");
}

#[test]
fn clicking_a_tab_shows_its_page() {
    let mut window = Window::new();
    let has =
        |window: &mut Window, text: &str| window.texts().iter().any(|(found, _)| found == text);
    window.show(Page::Dynamics);
    assert!(has(&mut window, "Gate"));
    assert!(!has(&mut window, "Reverb"));
    window.show(Page::Space);
    assert!(has(&mut window, "Reverb"));
    assert!(!has(&mut window, "Gate"));
    assert!(window.requests().is_empty(), "switching pages changes no setting");
}

#[test]
fn dragging_a_knob_up_raises_its_value_as_one_change() {
    let mut window = Window::new();
    window.show(Page::Space);
    let at = window.centre_of("Size") - vec2(0.0, 35.0);
    window.frame(vec![Event::PointerMoved(at)]);
    window.frame(vec![button(at, true)]);
    window.frame(vec![Event::PointerMoved(at - vec2(0.0, 20.0))]);
    window.frame(vec![Event::PointerMoved(at - vec2(0.0, 40.0))]);
    window.frame(vec![button(at - vec2(0.0, 40.0), false)]);

    let requests = window.requests();
    assert!(requests.iter().all(|(_, name, _)| name == "Reverb Size"), "{requests:?}");
    let actions: Vec<_> = requests.iter().map(|(action, ..)| *action).collect();
    assert_eq!(actions.first(), Some(&"begin"));
    assert_eq!(actions.last(), Some(&"end"));
    assert_eq!(actions.iter().filter(|action| **action != "set").count(), 2);
    let (.., last) = requests[requests.len() - 2];
    assert!((last - 0.7).abs() < 0.02, "ended at {last}");
}

#[test]
fn clicking_an_effects_name_switches_it() {
    let mut window = Window::new();
    window.show(Page::Modulation);
    let name = window.centre_of("Chorus");
    window.click(name);
    let requests = window.requests();
    assert_eq!(requests[1], ("set", "Chorus On".to_owned(), 1.0), "{requests:?}");
}

#[test]
fn choosing_a_preset_sets_what_differs() {
    let mut window = Window::new();
    let menu = window.centre_of("Presets");
    window.click(menu);
    let preset = window.centre_of("Slapback");
    window.click(preset);
    let requests = window.requests();
    let set = |name: &str| {
        requests
            .iter()
            .find(|(action, found, _)| *action == "set" && found == name)
            .map(|set| set.2)
    };
    assert_eq!(set("Reverb On"), Some(0.0), "{requests:?}");
    assert_eq!(set("Delay Sync"), Some(0.0));
    assert_eq!(set("Delay On"), None, "already on by default");
}

#[test]
fn small_touchpad_scrolls_add_up_to_single_steps() {
    let mut window = Window::new();
    window.show(Page::Space);
    let at = window.centre_of("Size") - vec2(0.0, 35.0);
    window.frame(vec![Event::PointerMoved(at)]);
    let scroll = Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, 0.25),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Unknown,
        modifiers: Modifiers::default(),
    };
    for _ in 0..8 {
        window.frame(vec![scroll.clone()]);
    }
    let sets = window.requests().iter().filter(|(action, ..)| *action == "set").count();
    assert_eq!(sets, 2);
}

#[test]
fn tuner_names_the_nearest_note_and_its_cents() {
    let semitones = |hz: f32| 69.0 + 12.0 * (hz / 440.0).log2();
    let (name, octave, cents) = tuner::note(semitones(440.0));
    assert_eq!((name, octave), ("A", 4));
    assert!(cents.abs() < 0.01);
    let (name, octave, cents) = tuner::note(semitones(82.0));
    assert_eq!((name, octave), ("E", 2));
    assert!((cents + 8.6).abs() < 0.1, "{cents}");
    let (name, octave, _) = tuner::note(semitones(30.87));
    assert_eq!((name, octave), ("B", 0));
    let (name, octave, cents) = tuner::note(semitones(270.0));
    assert_eq!((name, octave), ("C#", 4));
    assert!((cents + 45.5).abs() < 0.2, "{cents}");
}

#[test]
fn tuner_shows_the_note_heard_and_lets_it_go_after_a_while() {
    let mut window = Window::new();
    window.editor.meters.show_pitch(Some(110.0));
    window.frame(vec![]);
    assert!(window.editor.needle.is_showing());
    for _ in 0..60 {
        window.editor.meters.show_pitch(None);
        window.frame(vec![]);
    }
    assert!(!window.editor.needle.is_showing());
}

fn copy(stage: Stage, after: Option<Stage>) -> CopyParams {
    let Link::Copy(knobs) = Link::new_copy(stage) else { unreachable!() };
    CopyParams::new(knobs, after)
}

#[test]
fn dragging_a_tile_moves_the_effect_and_its_light_switches_it() {
    let mut window = Window::new();
    for stage in [Stage::Gate, Stage::Filter, Stage::Eq] {
        window.editor.params.show(0, stage, true);
    }
    assert_eq!(window.chain(), ["Gate", "Filter", "EQ", "Delay", "Reverb", "Limiter"]);
    let gate = window.tile("Gate");
    window.click(gate);
    assert!(window.requests().is_empty(), "a click only shows its knobs");
    window.click(gate - vec2(45.0, 25.0));
    assert_eq!(window.requests()[1], ("set", "Gate On".to_owned(), 1.0));

    let eq = window.tile("EQ");
    window.frame(vec![Event::PointerMoved(gate)]);
    window.frame(vec![button(gate, true)]);
    window.frame(vec![Event::PointerMoved(gate + vec2(40.0, 0.0))]);
    window.frame(vec![Event::PointerMoved(eq)]);
    assert!(window.requests().is_empty(), "nothing changes before the tile is dropped");
    window.frame(vec![button(eq, false)]);
    let last = Stage::ALL.len() as f32 - 1.0;
    let set: Vec<_> =
        window.requests().into_iter().filter(|(action, ..)| *action == "set").collect();
    assert_eq!(
        set,
        [("Filter Place", 0.0), ("EQ Place", 1.0), ("Gate Place", 2.0)].map(|(name, place)| (
            "set",
            name.to_owned(),
            place / last
        ))
    );
}

#[test]
fn effects_are_added_behind_the_selected_one_as_often_as_wanted() {
    let mut window = Window::with_host();
    assert_eq!(window.chain(), ["Delay", "Reverb", "Limiter"]);
    let drive = window.entry("Drive");
    window.click(drive);
    assert_eq!(window.chain(), ["Delay", "Drive", "Reverb", "Limiter"]);
    let params = window.editor.params.clone();
    assert!(params.layers[0].drive.on.value(), "the first one is the host's");
    assert!(params.copies(0).is_empty());

    window.click(drive);
    window.click(drive);
    assert_eq!(window.chain(), ["Delay", "Drive 1", "Drive 2", "Drive 3", "Reverb", "Limiter"]);
    let copies = params.copies(0);
    assert_eq!(copies.len(), 2);
    assert!(copies.iter().all(|copy| copy.after == Some(Stage::Drive)));
    assert!(copies.iter().all(|copy| copy.knobs.switch().value()));
}

#[test]
fn the_search_adds_the_first_effect_it_finds() {
    let mut window = Window::with_host();
    let search = window.centre_of("Add effect");
    window.click(search);
    window.frame(vec![Event::Text("FLAN".to_owned())]);
    window.press(Key::Enter);
    assert_eq!(window.chain(), ["Delay", "Flanger", "Reverb", "Limiter"]);
    assert!(!window.context.egui_wants_keyboard_input());
}

#[test]
fn a_dragged_copy_keeps_its_place_and_leaves_the_others_theirs() {
    let mut window = Window::with_host();
    let params = window.editor.params.clone();
    let copies = vec![copy(Stage::Eq, Some(Stage::Delay)), copy(Stage::Drive, Some(Stage::Delay))];
    params.set_copies(0, copies);
    assert_eq!(window.chain(), ["Delay", "EQ", "Drive", "Reverb", "Limiter"]);

    let (drive, delay) = (window.tile("Drive"), window.tile("Delay"));
    window.drag(drive, delay);
    assert_eq!(window.chain(), ["Drive", "Delay", "EQ", "Reverb", "Limiter"]);
    // Moving the first of an effect doesn't take the copies behind it along.
    let (delay, reverb) = (window.tile("Delay"), window.tile("Reverb"));
    window.drag(delay, reverb);
    assert_eq!(window.chain(), ["Drive", "EQ", "Reverb", "Delay", "Limiter"]);
    let order = params.layers[0].order();
    let rest = |order: &[Stage]| -> Vec<Stage> {
        order.iter().copied().filter(|stage| *stage != Stage::Delay).collect()
    };
    assert_eq!(rest(&order), rest(&Stage::ALL), "effects that aren't in use stay in order");

    // One from the list goes where it is dropped.
    let (chorus, eq) = (window.entry("Chorus"), window.tile("EQ"));
    window.drag(chorus, eq);
    assert_eq!(window.chain(), ["Drive", "Chorus", "EQ", "Reverb", "Delay", "Limiter"]);
}

#[test]
fn an_effect_switched_off_stays_until_it_is_removed() {
    let mut window = Window::with_host();
    window.frame(vec![]);
    let delay = window.tile("Delay");
    window.click(delay - vec2(45.0, 25.0));
    assert!(!window.editor.params.layers[0].delay.on.value());
    assert_eq!(window.chain(), ["Delay", "Reverb", "Limiter"]);

    let remove = |window: &mut Window, name: &str| {
        let tile = window.tile(name);
        window.click(tile + vec2(43.0, -25.0));
    };
    remove(&mut window, "Delay");
    remove(&mut window, "Reverb");
    assert_eq!(window.chain(), ["Limiter"]);
    assert!(!window.editor.params.layers[0].reverb.on.value());

    // Also while the host hasn't switched it off yet.
    window.host.applies.store(false, Ordering::Relaxed);
    let switch = window.editor.params.layers[0].chorus.on.as_ptr();
    // SAFETY: the parameters are alive and used on one thread.
    unsafe { switch._internal_set_normalized_value(1.0) };
    window.frame(vec![]);
    remove(&mut window, "Chorus");
    assert_eq!(window.chain(), ["Limiter"]);
    // Something else holds it on, and what is heard must be seen.
    for _ in 0..12 {
        window.frame(vec![]);
    }
    assert_eq!(window.chain(), ["Chorus", "Limiter"]);
}

#[test]
fn a_duplicate_has_the_same_settings_and_knobs_of_its_own() {
    let mut window = Window::with_host();
    let params = window.editor.params.clone();
    let delay = &params.layers[0].delay;
    // SAFETY: the parameters are alive and used on one thread.
    unsafe { delay.feedback.as_ptr()._internal_set_normalized_value(0.8) };
    let tile = window.tile("Delay");
    window.click(tile);
    let duplicate = window.centre_of("Duplicate");
    window.click(duplicate);
    assert_eq!(window.chain(), ["Delay 1", "Delay 2", "Reverb", "Limiter"]);
    let copies = params.copies(0);
    let EffectParams::Delay(copied) = &*copies[0].knobs else { panic!("another effect") };
    assert_eq!(copied.feedback.value(), delay.feedback.value());
    assert!(copied.on.value());

    // The new one is selected. Turning its knob is a change the host hears about, but not one of
    // the first delay's.
    window.requests();
    let knob = window.centre_of("Feedback") - vec2(0.0, 35.0);
    window.drag(knob, knob + vec2(20.0, 40.0));
    assert!(copied.feedback.value() < delay.feedback.value() - 0.1);
    let requests = window.requests();
    let actions: Vec<_> = requests.iter().map(|(action, ..)| *action).collect();
    assert_eq!(actions, ["begin", "set", "end"], "one step to undo");
    assert!(requests.iter().all(|(_, name, _)| name == "Chain Edits"), "{requests:?}");
}

#[test]
fn undoing_brings_back_the_chain_and_keeps_what_plays() {
    let mut window = Window::with_host();
    let params = window.editor.params.clone();
    let drive = window.entry("Drive");
    window.click(drive);
    window.click(drive);
    window.requests();
    let playing = params.copies(0)[0].knobs.clone();
    let before = params.serialize_fields();

    let EffectParams::Drive(knobs) = &*playing else { panic!("another effect") };
    // SAFETY: the parameters are alive and used on one thread.
    unsafe { knobs.drive.as_ptr()._internal_set_normalized_value(0.9) };
    let undo = || {
        assert_ne!(params.serialize_fields(), before);
        params.deserialize_fields(&before);
        assert_eq!(params.serialize_fields(), before);
        assert_eq!(params.copies(0).len(), 1);
        assert!(Arc::ptr_eq(&params.copies(0)[0].knobs, &playing), "it would fade out and in");
    };
    undo();
    window.click(drive);
    assert_eq!(params.copies(0).len(), 2);
    undo();
}

#[test]
fn a_copy_shows_how_far_it_turns_the_sound_down() {
    let mut window = Window::new();
    let params = window.editor.params.clone();
    params.set_copies(0, vec![copy(Stage::Gate, None), copy(Stage::Chorus, None)]);
    let mut chain = crate::dsp::chain::Chain::new(48_000.0);
    params.attach(chain.publisher(48_000.0));
    let (mut left, mut right) = (vec![1e-4; 24_000], vec![1e-4; 24_000]);
    chain.process(&params.settings(120.0), &mut left, &mut right, None);
    window.frame(vec![]);
    let [gate, chorus] = [0, 1].map(|index| Link::Copy(params.copies(0)[index].knobs.clone()));
    let shown = window.editor.bars.reduction(0, &gate).unwrap();
    assert!((shown - 40.0).abs() < 1.0, "the gate's range, not {shown}");
    assert_eq!(window.editor.bars.reduction(0, &chorus), None);
    for _ in 0..12 {
        window.frame(vec![]);
    }
    assert_eq!(window.editor.bars.reduction(0, &gate), Some(0.0), "it falls back");
}

#[test]
fn the_processor_load_is_shown_while_sound_is_made() {
    let mut window = Window::new();
    let has =
        |window: &mut Window, text: &str| window.texts().iter().any(|(found, _)| found == text);
    assert!(has(&mut window, "CPU -"));
    for _ in 0..500 {
        window.editor.meters.measure_load(0.002, 0.01);
    }
    assert!(has(&mut window, "CPU 20%"));
    for _ in 0..30 {
        window.frame(vec![]);
    }
    assert!(has(&mut window, "CPU -"));
}

#[test]
fn a_value_can_be_typed_and_the_keyboard_is_given_back() {
    let mut window = Window::with_host();
    window.show(Page::Space);
    let params = window.editor.params.clone();
    let value = window.centre_of("Size") + vec2(0.0, 18.0);
    let type_in = |window: &mut Window, text: &str, key: Key| {
        window.click(value);
        assert!(window.context.egui_wants_keyboard_input(), "right from the click");
        window.frame(vec![]);
        window.frame(vec![Event::Text(text.to_owned())]);
        window.press(key);
        window.frame(vec![]);
        assert!(!window.context.egui_wants_keyboard_input());
    };
    type_in(&mut window, "73", Key::Enter);
    assert!((params.layers[0].reverb.size.value() - 0.73).abs() < 1e-4);
    type_in(&mut window, "20", Key::Escape);
    type_in(&mut window, "loud", Key::Enter);
    assert!((params.layers[0].reverb.size.value() - 0.73).abs() < 1e-4);
}

#[test]
fn choices_open_as_a_list() {
    let mut window = Window::with_host();
    window.show(Page::Drive);
    let kinds = window.centre_of("Overdrive");
    window.click(kinds);
    window.frame(vec![]);
    let fuzz = window.centre_of("Big fuzz");
    window.click(fuzz);
    let kind = &window.editor.params.layers[0].drive.kind;
    assert_eq!(kind.to_string(), "Big fuzz");
}

/// Typing what a knob shows must lead back to about the same value.
#[test]
fn every_value_shown_can_be_typed() {
    let params = EightfoldParams::default();
    let map = params.param_map().into_iter();
    for (id, param, _) in map.filter(|(_, param, _)| !matches!(param, ParamPtr::BoolParam(_))) {
        for value in [0.0, 0.3, 0.5, 0.8, 1.0] {
            // SAFETY: `params` is alive.
            let (text, typed) = unsafe {
                let value = param.preview_normalized(param.preview_plain(value));
                let text = param.normalized_value_to_string(value, true);
                let typed = param.string_to_normalized_value(&text);
                (text, typed.map(|typed| (typed, value)))
            };
            let (typed, value) = typed.unwrap_or_else(|| panic!("{id} can't read {text}"));
            assert!((typed - value).abs() < 0.06, "{id}: {text} became {typed}, not {value}");
        }
    }
}

#[test]
fn every_control_is_explained() {
    let layer = &EightfoldParams::default().layers[0];
    let explained = |help: &help::Help, face: faces::Face, name: &str| {
        for control in face.knobs.iter().chain(&face.chips) {
            assert!(!help.control(control.label).is_empty(), "{name}: {}", control.label);
        }
    };
    // These show other knobs once they are on.
    let switches = [&layer.wah.envelope, &layer.tremolo.sync, &layer.delay.sync];
    for value in [0.0, 1.0] {
        for switch in switches {
            // SAFETY: `layer` is alive and used on one thread.
            unsafe { switch.as_ptr()._internal_set_normalized_value(value) };
        }
        for stage in Stage::ALL {
            explained(help::of(stage), Link::First(stage).face(layer), stage_name(stage));
        }
    }
    let params = EightfoldParams::default();
    for lfo in [&layer.sources.lfo1, &layer.sources.lfo2] {
        // SAFETY: as above.
        unsafe { lfo.sync.as_ptr()._internal_set_normalized_value(1.0) };
        explained(&help::LFO, faces::lfo(lfo), "LFO");
        // SAFETY: as above.
        unsafe { lfo.sync.as_ptr()._internal_set_normalized_value(0.0) };
        explained(&help::LFO, faces::lfo(lfo), "LFO");
    }
    explained(&help::ENVELOPE, faces::follower(&layer.sources.follower), "Envelope");
    explained(&help::NOTE, faces::note(&layer.sources.note), "Note");
    explained(&help::MACROS, faces::macros(&params.macros), "Macros");
    explained(&help::TRIM, faces::trim(&params.trim), "Trim");
    explained(&help::LIMITER, faces::limiter(&params.limiter), "Limiter");
}

#[test]
fn every_effect_is_on_one_page_with_all_its_settings() {
    let layer = &EightfoldParams::default().layers[0];
    let mut stages: Vec<Stage> = Page::ALL.into_iter().flat_map(Page::stages).collect();
    assert_eq!(stages.len(), Stage::ALL.len());
    stages.sort_by_key(|stage| *stage as usize);
    assert_eq!(stages, Stage::ALL);
    for stage in Stage::ALL {
        let link = Link::First(stage);
        let face = link.face(layer);
        // Some knobs take turns, such as a delay's time in milliseconds or in beats.
        let hidden = match stage {
            Stage::Wah | Stage::Tremolo | Stage::Delay => 1,
            _ => 0,
        };
        assert_eq!(
            face.knobs.len() + face.chips.len() + hidden,
            link.knobs(layer).len(),
            "{}",
            stage_name(stage)
        );
    }
}

#[test]
fn the_tuner_only_shows_once_clicked() {
    let mut window = Window::new();
    let shows_note = |window: &mut Window| {
        window.editor.meters.show_pitch(Some(110.0));
        window.frame(vec![]);
        window.texts().iter().any(|(text, _)| text == "A2")
    };
    assert!(!shows_note(&mut window));
    let tuner = window.centre_of("Tuner");
    window.click(tuner);
    assert!(shows_note(&mut window));
    window.click(tuner);
    assert!(!shows_note(&mut window));
    assert!(window.requests().is_empty(), "the tuner is no setting of the sound");
}

#[test]
fn clicking_a_layer_shows_its_effects_and_only_its_light_switches_it() {
    let mut window = Window::new();
    let name = window.centre_of("Layer 2");
    window.click(name);
    assert_eq!(window.editor.layer, 1);
    assert!(window.requests().is_empty(), "showing a layer changes no setting");
    window.show(Page::Dynamics);
    let gate = window.centre_of("Gate");
    window.click(gate);
    assert_eq!(window.requests()[1], ("set", "Layer 2 Gate On".to_owned(), 1.0));
    window.click(pos2(name.x - 40.0, name.y));
    assert_eq!(window.requests()[1], ("set", "Layer 2 On".to_owned(), 1.0));
}

#[test]
fn a_preset_fills_the_layer_shown_and_leaves_the_others_alone() {
    let mut window = Window::new();
    window.editor.layer = 1;
    let index = window.editor.library.find("Slapback").unwrap();
    let host = GuiContext::new(window.host.clone());
    window.editor.handle(Some(Request::Load(index)), &host);
    let requests = window.requests();
    assert!(requests.iter().all(|(_, name, _)| name.starts_with("Layer 2 ")), "{requests:?}");
    assert!(requests.contains(&("set", "Layer 2 On".to_owned(), 1.0)));
}

#[test]
fn the_arrows_go_through_the_sounds_the_browser_lists() {
    let mut window = Window::new();
    let host = GuiContext::new(window.host.clone());
    let listed = window.editor.browser.listed(&window.editor.library);
    let name = |window: &Window, index: usize| window.editor.library.sounds[index].name.clone();
    window.editor.step(true, &host);
    assert_eq!(window.editor.params.sound_name(0), name(&window, listed[0]));
    window.editor.step(false, &host);
    assert_eq!(window.editor.params.sound_name(0), name(&window, listed[listed.len() - 1]));
}

#[test]
fn searching_narrows_the_sounds() {
    let mut window = Window::new();
    let menu = window.centre_of("Presets");
    window.click(menu);
    let search = window.centre_of("Search");
    window.click(search);
    window.frame(vec![Event::Text("SLAP".to_owned())]);
    let listed = window.editor.browser.listed(&window.editor.library);
    assert!(!listed.is_empty());
    for index in listed {
        assert!(window.editor.library.sounds[index].name.to_lowercase().contains("slap"));
    }
}

#[test]
fn an_effects_menu_sets_only_that_effect() {
    let mut window = Window::new();
    window.show(Page::Drive);
    let top = MARGIN + HEADER_HEIGHT + LAYERS_HEIGHT + GAP;
    window.click(pos2(MARGIN + ROW_WIDTH - 20.0, top + 19.0));
    window.frame(vec![]);
    let layer = &window.editor.params.layers[0];
    let first =
        window.editor.library.for_effect(layer, &Link::First(Stage::Drive))[0].0.name.clone();
    let entry = window.centre_of(&first);
    window.click(entry);
    let requests = window.requests();
    assert!(requests.contains(&("set", "Drive On".to_owned(), 1.0)), "{requests:?}");
    assert!(requests.iter().all(|(_, name, _)| name.starts_with("Drive ")), "{requests:?}");
}

#[test]
fn a_stack_is_named_after_its_sounds() {
    let mut window = Window::new();
    let host = GuiContext::new(window.host.clone());
    for name in ["Slapback", "Large Hall", "Large Hall"] {
        let index = window.editor.library.find(name).unwrap();
        window.editor.handle(Some(Request::Add(index)), &host);
    }
    assert_eq!(window.editor.params.sound_name(0), "Slapback + Large Hall");
}

#[test]
fn the_names_of_the_sounds_are_saved_with_the_project() {
    let window = Window::new();
    window.editor.params.set_sound_name(0, "Slapback".to_owned());
    let saved = window.editor.params.serialize_fields();
    let params = EightfoldParams::default();
    params.deserialize_fields(&saved);
    assert_eq!(params.sound_name(0), "Slapback");
    params.deserialize_fields(&Default::default());
    assert_eq!(params.sound_name(0), "");
}

#[test]
fn picking_a_source_and_a_knob_lets_one_move_the_other() {
    let mut window = Window::new();
    window.show(Page::Motion);
    // The first of these is the name on the card with its knobs.
    let source = |window: &mut Window, name: &str| {
        let texts = window.texts();
        let last = texts.iter().rfind(|(text, _)| text == name).expect(name);
        last.1.center()
    };
    let lfo = source(&mut window, "LFO 2");
    window.click(lfo);
    let filter = window.centre_of("Filter");
    window.click(filter);
    let cut = window.centre_of("High Cut");
    window.click(cut);
    let target = crate::modulation::Target { copy: None, id: "fl_hc".to_owned() };
    let there = |window: &Window| window.editor.params.assignments_of(0, &target);
    assert_eq!(there(&window).len(), 1);
    assert_eq!(there(&window)[0].source, crate::dsp::modulation::Source::Lfo2);
    assert_eq!(there(&window)[0].amount, 0.5);
    assert!(window.texts().iter().any(|(text, _)| text == "LFO 2: Filter High Cut"));

    let amount = window.centre_of("+50%");
    window.frame(vec![Event::PointerMoved(amount)]);
    window.frame(vec![button(amount, true)]);
    for step in 1..=10 {
        window.frame(vec![Event::PointerMoved(amount - vec2(6.0 * step as f32, 0.0))]);
    }
    window.frame(vec![button(amount - vec2(60.0, 0.0), false)]);
    let now = there(&window)[0].amount;
    assert!((-0.35..-0.15).contains(&now), "dragged to {now}");

    window.click(cut);
    assert!(there(&window).is_empty(), "a second click takes it away");
    assert!(window.requests().is_empty(), "the knobs stay where they were set");
}

#[test]
fn many_assignments_stay_inside_the_window() {
    let mut window = Window::new();
    let sound = "c0 dr_ -\nc1 dr_ -\n";
    window.editor.params.set_copies(0, crate::params::read_copies(sound));
    for source in crate::dsp::modulation::Source::ALL {
        for id in ["sv_vr", "dr_dr"] {
            for copy in [None, Some(1), Some(9)] {
                let target = crate::modulation::Target { copy, id: id.to_owned() };
                let assignment = crate::modulation::Assignment::new(source, target, -1.0);
                window.editor.params.assign(0, assignment);
            }
        }
    }
    window.editor.page = Page::Motion;
    let bounds = Rect::from_min_size(Pos2::ZERO, vec2(WINDOW_SIZE.width, WINDOW_SIZE.height));
    let texts = window.texts();
    assert!(texts.iter().any(|(text, _)| text == "LFO 1: Drive 3 Drive"));
    for (text, rect) in texts {
        assert!(bounds.contains_rect(rect), "{text:?} leaves the window at {rect:?}");
    }
}

/// Draws every page into `target/window` for looking at, as PPM files.
#[test]
#[ignore = "writes files"]
fn draw_pages() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/window");
    std::fs::create_dir_all(&folder).unwrap();
    let mut window = Window::with_host();
    let params = window.editor.params.clone();
    let index = window
        .editor
        .library
        .sounds
        .iter()
        .position(|sound| sound.effects(&params.layers[0]).len() > 6);
    let host = GuiContext::new(window.host.clone());
    window.editor.handle(index.map(Request::Load), &host);
    window.editor.meters.toggle_tuner();
    let save = |window: &mut Window, name: &str| {
        window.editor.meters.show_pitch(Some(111.0));
        window.editor.meters.measure_load(0.012, 0.1);
        window.editor.meters.raise(&crate::dsp::chain::Levels {
            output_peak: [0.5, 0.4],
            limiter_db: 3.0,
            layers: [crate::dsp::Reduction { gate_db: 12.0, compressor_db: 5.0 }; LAYERS],
        });
        let output = window.frame(vec![]);
        let shapes = window.context.tessellate(output.shapes, output.pixels_per_point);
        let size = [WINDOW_SIZE.width as usize, WINDOW_SIZE.height as usize];
        let image = window.canvas.paint(size, &shapes);
        std::fs::write(folder.join(name).with_extension("ppm"), image).unwrap();
    };
    let copies = [Stage::Compressor, Stage::Drive, Stage::Delay];
    params.set_copies(0, copies.map(|stage| copy(stage, Some(Stage::Drive))).into());
    save(&mut window, "chain");
    let voice = window.entry("Synth Voice");
    window.click(voice);
    save(&mut window, "chain-voice");
    let tile = window.tile("Reverb");
    window.frame(vec![Event::PointerMoved(tile)]);
    window.frame(vec![button(tile, true)]);
    window.frame(vec![Event::PointerMoved(tile - vec2(300.0, 60.0))]);
    save(&mut window, "chain-drag");
    window.frame(vec![button(tile - vec2(300.0, 60.0), false)]);
    for page in Page::ALL.into_iter().skip(1) {
        window.show(page);
        save(&mut window, page.name());
    }
    window.show(Page::Drive);
    let kind = window.centre_of("Overdrive");
    window.click(kind);
    window.frame(vec![]);
    save(&mut window, "choices");
    window.editor.browser.is_open = true;
    save(&mut window, "browser");
}
