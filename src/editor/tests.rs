//! Runs the window without a display.

use std::sync::Mutex;

use egui::{
    Context, Event, FullOutput, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2,
    RawInput, Shape, TouchPhase,
};
use nice_plug::context::gui::GuiContextInner;

use super::*;
use crate::dsp::Stage;

/// Records what the window asks of the host and applies nothing.
#[derive(Default)]
struct FakeHost(Mutex<Vec<(&'static str, String, f32)>>);

impl FakeHost {
    fn record(&self, action: &'static str, param: ParamPtr, value: f32) {
        // SAFETY: the test keeps the parameters alive.
        let name = unsafe { param.name() }.to_owned();
        self.0.lock().unwrap().push((action, name, value));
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
}

impl Window {
    fn new() -> Self {
        let editor = EightfoldEditor {
            params: Arc::default(),
            meters: Arc::default(),
            bars: Bars::default(),
            needle: Needle::default(),
            page: Page::default(),
            layer: 0,
            library: Library::open(None),
            browser: Browser::default(),
            panel: modulation::Panel::default(),
            notice: String::new(),
            host: None,
        };
        let mut window =
            Self { context: Context::default(), editor, host: Arc::default(), time: 0.0 };
        window.frame(vec![]);
        window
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
        // Nothing here draws the textures, and egui panics when they are dropped unused.
        output.textures_delta.clear();
        output
    }

    fn texts(&mut self) -> Vec<(String, Rect)> {
        self.frame(vec![])
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Text(text) if !text.galley.text().is_empty() => {
                    Some((text.galley.text().to_owned(), text.visual_bounding_rect()))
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
        std::mem::take(&mut self.host.0.lock().unwrap())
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
    let at = window.centre_of("Size") - vec2(0.0, 25.0);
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
    let at = window.centre_of("Size") - vec2(0.0, 25.0);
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

#[test]
fn dragging_a_tile_moves_the_effect_and_clicking_switches_it() {
    let mut window = Window::new();
    window.show(Page::Order);
    let gate = window.centre_of("Gate");
    let eq = window.centre_of("EQ");
    window.click(gate);
    assert_eq!(window.requests()[1], ("set", "Gate On".to_owned(), 1.0));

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
    let (rect, _) = cells(
        pos2(MARGIN, 2.0 * GAP + MARGIN - GAP + HEADER_HEIGHT + LAYERS_HEIGHT),
        Page::Drive.layout(),
    )
    .nth(1)
    .unwrap();
    window.click(pos2(rect.right() - 20.0, rect.top() + 16.0));
    window.frame(vec![]);
    let layer = &window.editor.params.layers[0];
    let first = window.editor.library.for_effect(layer, Stage::Drive)[0].0.name.clone();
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
    window.show(Page::Control);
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
    window.editor.page = Page::Control;
    let bounds = Rect::from_min_size(Pos2::ZERO, vec2(WINDOW_SIZE.width, WINDOW_SIZE.height));
    let texts = window.texts();
    assert!(texts.iter().any(|(text, _)| text == "LFO 1: Drive 3 Drive"));
    for (text, rect) in texts {
        assert!(bounds.contains_rect(rect), "{text:?} leaves the window at {rect:?}");
    }
}
