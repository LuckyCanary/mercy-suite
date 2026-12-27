//! Runs the window without a display.

mod canvas;
mod catch;
mod tab_page;
mod takes;
mod timing;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use egui::{
    Context, Event, FullOutput, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton,
    Pos2, RawInput, Shape, TouchPhase,
};
use nice_plug::context::gui::GuiContextInner;
use nice_plug::prelude::*;

use super::*;
use crate::dsp::modulation::Source;
use crate::modulation::{Assignment, KnobMoves};
use crate::params::{CopyParams, EffectParams, TremoloType, stage_name};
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
    editor: SuiteEditor,
    host: Arc<FakeHost>,
    time: f64,
    canvas: Canvas,
}

impl Window {
    fn new() -> Self {
        let editor = SuiteEditor {
            params: Arc::default(),
            meters: Arc::default(),
            bars: Bars::default(),
            needle: Needle::default(),
            tuner: tuner::TunerPage::default(),
            timing: TimingPage::default(),
            tab: TabPage::default(),
            loop_saver: Default::default(),
            loops: false,
            levels: Cell::new(false),
            trigger: Cell::new(None),
            // Most tests are about it.
            page: Page::Chain,
            chain: Chain::default(),
            notes: Notes::default(),
            guide: Guide::default(),
            layer: 0,
            library: Library::open(None),
            browser: Browser::default(),
            compare: Compare::default(),
            picker: Picker::default(),
            hides_strain: false,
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
        let top = MARGIN + HEADER_HEIGHT + GAP + 34.0;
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
        let top = MARGIN + HEADER_HEIGHT;
        let is_listed = |at: &Rect| at.right() < 246.0 && at.top() > top;
        let found = texts.iter().rfind(|(text, at)| text == name && is_listed(at));
        found.unwrap_or_else(|| panic!("no entry {name}")).1.center()
    }

    /// A text on the card below the tiles.
    fn on_card(&mut self, text: &str) -> Pos2 {
        let area = self.chain_area();
        let texts = self.texts();
        let below = |at: &Rect| at.left() > area.left() && at.top() > area.bottom();
        let found = texts.iter().find(|(found, at)| found == text && below(at));
        found.unwrap_or_else(|| panic!("no {text} on the card")).1.center()
    }

    /// Puts the first of an effect into the chain, without switching it on, and shows its card.
    fn select(&mut self, stage: Stage) {
        self.editor.params.show(self.editor.layer, stage, true);
        let tile = self.tile(stage_name(stage));
        self.click(tile);
        self.on_card(stage_name(stage));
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

    fn right_click(&mut self, pos: Pos2) {
        for pressed in [true, false] {
            let button = PointerButton::Secondary;
            let modifiers = Modifiers::default();
            let event = Event::PointerButton { pos, button, pressed, modifiers };
            self.frame(vec![Event::PointerMoved(pos), event]);
        }
        self.frame(vec![]);
    }

    fn show(&mut self, page: Page) {
        let tab = self.centre_of(page.name());
        self.click(tab);
        assert_eq!(self.editor.page, page);
    }

    fn show_levels(&mut self) {
        self.show(Page::Play);
        if !self.editor.levels.get() {
            let button = self.centre_of("All levels");
            self.click(button);
        }
        assert!(self.editor.levels.get());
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
    let copies = [Stage::Pitch, Stage::Pitch, Stage::Compressor];
    window.editor.params.set_copies(0, copies.map(|stage| copy(stage, Some(stages[2]))).into());
    let loud = crate::dsp::chain::Levels {
        output_peak: [1.5; 2],
        limiter_db: 40.0,
        layers: [crate::dsp::Reduction { gate_db: 40.0, compressor_db: 40.0, gate_heard: 1.0 }],
        ..Default::default()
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
    window.editor.page = Page::Play;
    window.editor.levels.set(true);
    window.editor.meters.listen(true);
    window.editor.meters.hear(&[1e-3], &[0.0]);
    let texts = window.texts();
    for (index, (text, rect)) in texts.iter().enumerate() {
        for (other, other_rect) in &texts[index + 1..] {
            assert!(!rect.shrink(0.1).intersects(*other_rect), "{text:?} overlaps {other:?}");
        }
    }
    window.editor.loops = true;
    let texts = window.texts();
    for (index, (text, rect)) in texts.iter().enumerate() {
        for (other, other_rect) in &texts[index + 1..] {
            assert!(!rect.shrink(0.1).intersects(*other_rect), "{text:?} overlaps {other:?}");
        }
    }
    window.editor.tuner.is_open = true;
    window.editor.tuner.read("tuning Seven strings");
    window.editor.meters.toggle_tuner();
    window.editor.meters.show_pitch(Some(63.0));
    window.frame(vec![]);
    let texts = window.texts();
    for (index, (text, rect)) in texts.iter().enumerate() {
        for (other, other_rect) in &texts[index + 1..] {
            assert!(!rect.shrink(0.1).intersects(*other_rect), "{text:?} overlaps {other:?}");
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
    window.show_levels();
    assert!(has(&mut window, "Trim"));
    assert!(!has(&mut window, "Tremolo"));
    window.show(Page::Chain);
    assert!(has(&mut window, "Tremolo"));
    assert!(!has(&mut window, "Trim"));
    assert!(window.requests().is_empty(), "switching pages changes no setting");
}

#[test]
fn the_page_for_playing_has_the_sound_its_knobs_a_tuner_and_the_level() {
    assert_eq!(Page::default(), Page::Play, "the window opens with it");
    let mut window = Window::with_host();
    let has =
        |window: &mut Window, text: &str| window.texts().iter().any(|(found, _)| found == text);
    window.frame(vec![]);
    assert!(!window.editor.meters.shows_pitch() && !window.editor.meters.shows_input());
    window.show(Page::Play);
    window.frame(vec![]);
    assert!(window.editor.meters.shows_pitch() && window.editor.meters.shows_input());
    assert!(!window.editor.meters.is_silenced(), "the tuner here is for between songs");
    assert!(has(&mut window, "Choose a sound"));

    let host = GuiContext::new(window.host.clone());
    let index = window.editor.library.find("Edge of Breakup").unwrap();
    window.editor.handle(Some(Request::Load(index)), &host);
    assert!(has(&mut window, "Edge of Breakup"));
    window.requests();
    let gain = window.centre_of("Gain") - vec2(0.0, 45.0);
    window.drag(gain, gain - vec2(0.0, 40.0));
    let requests = window.requests();
    assert!(requests.iter().any(|(action, name, _)| *action == "set" && name.contains("Gain")));
    assert!(has(&mut window, "* Edge of Breakup"), "it says that the sound was changed");

    window.editor.meters.show_pitch(Some(110.0));
    window.frame(vec![]);
    assert!(has(&mut window, "A2") && has(&mut window, "In tune"));

    let name = window.centre_of("* Edge of Breakup");
    let name = pos2(name.x, MARGIN + HEADER_HEIGHT + GAP + 60.0);
    window.click(name);
    assert!(window.editor.browser.is_open);
    window.frame(vec![]);
    assert!(!window.editor.meters.shows_pitch(), "nothing listens for a page out of sight");
}

#[test]
fn macros_in_use_come_first_on_the_page_for_playing() {
    let mut window = Window::new();
    let params = window.editor.params.clone();
    window.show(Page::Play);
    let has = |window: &mut Window| window.texts().iter().any(|(text, _)| text == "Macro 2");
    assert!(!has(&mut window));
    let own = Assignment::read("m2>rv_mx", 0.5).expect("an assignment");
    params.set_chain(0, Vec::new(), vec![own]);
    assert!(has(&mut window));
    let (first, reverb) = (window.centre_of("Macro 2"), window.centre_of("Reverb"));
    assert!(first.x < reverb.x);
}

#[test]
fn dragging_a_knob_up_raises_its_value_as_one_change() {
    let mut window = Window::new();
    window.select(Stage::Reverb);
    let at = window.on_card("Size") - vec2(0.0, 35.0);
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
    window.select(Stage::Modulator);
    let name = window.on_card("Modulation");
    window.click(name);
    let requests = window.requests();
    assert_eq!(requests[1], ("set", "Modulation On".to_owned(), 1.0), "{requests:?}");
}

#[test]
fn choosing_a_preset_sets_what_differs() {
    let mut window = Window::new();
    let menu = window.centre_of("Presets");
    window.click(menu);
    let preset = window.centre_of("Jazz Clean");
    window.click(preset);
    let requests = window.requests();
    let set = |name: &str| {
        requests
            .iter()
            .find(|(action, found, _)| *action == "set" && found == name)
            .map(|set| set.2)
    };
    assert_eq!(set("Amp On"), Some(1.0), "{requests:?}");
    assert_eq!(set("Delay On"), Some(0.0));
    assert_eq!(set("Reverb On"), None, "already on by default");
}

#[test]
fn small_touchpad_scrolls_add_up_to_single_steps() {
    let mut window = Window::new();
    window.select(Stage::Reverb);
    let at = window.on_card("Size") - vec2(0.0, 35.0);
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
fn the_tuner_goes_by_the_strings_of_its_tuning() {
    let mut page = tuner::TunerPage::default();
    page.read("reference 432\ntuning Drop D\nmute off\n");
    assert_eq!(page.written(), "reference 432\ntuning Drop D\nmute off\n");
    // Two semitones flat of the E string is the D of this tuning, and an F is still its D.
    assert_eq!([38.1, 40.9, 44.0, 70.0].map(|pitch| page.target(pitch)), [38, 38, 45, 64]);
    page.read("reference 9\ntuning Banjo\ntuning Any note");
    assert_eq!(page.reference, 432);
    assert_eq!(page.target(70.2), 70);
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
    for stage in [Stage::Gate, Stage::Eq, Stage::Compressor] {
        window.editor.params.show(0, stage, true);
    }
    assert_eq!(window.chain(), ["Gate", "EQ", "Compressor", "Delay", "Reverb", "Limiter"]);
    let gate = window.tile("Gate");
    window.click(gate);
    assert!(window.requests().is_empty(), "a click only shows its knobs");
    window.click(gate - vec2(45.0, 25.0));
    assert_eq!(window.requests()[1], ("set", "Gate On".to_owned(), 1.0));

    let compressor = window.tile("Compressor");
    window.frame(vec![Event::PointerMoved(gate)]);
    window.frame(vec![button(gate, true)]);
    window.frame(vec![Event::PointerMoved(gate + vec2(40.0, 0.0))]);
    window.frame(vec![Event::PointerMoved(compressor)]);
    assert!(window.requests().is_empty(), "nothing changes before the tile is dropped");
    window.frame(vec![button(compressor, false)]);
    let last = Stage::ALL.len() as f32 - 1.0;
    let set: Vec<_> =
        window.requests().into_iter().filter(|(action, ..)| *action == "set").collect();
    assert_eq!(
        set,
        [("EQ Place", 0.0), ("Compressor Place", 1.0), ("Gate Place", 2.0)].map(|(name, place)| (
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
    assert_eq!(window.chain(), ["Delay", "Modulation", "Reverb", "Limiter"]);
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
    let (modulation, eq) = (window.entry("Modulation"), window.tile("EQ"));
    window.drag(modulation, eq);
    assert_eq!(window.chain(), ["Drive", "Modulation", "EQ", "Reverb", "Delay", "Limiter"]);
}

#[test]
fn an_effect_has_a_chain_of_its_own() {
    let mut window = Window::with_host();
    let params = window.editor.params.clone();
    let delay = window.tile("Delay");
    window.click(delay);
    let open = window.centre_of("Subchain");
    window.click(open);
    assert_eq!(window.chain(), ["Delay"], "the holder, and no limiter");
    for name in ["Drive", "EQ"] {
        let entry = window.entry(name);
        window.click(entry);
    }
    assert_eq!(window.chain(), ["Delay", "Drive", "EQ"]);
    let holder = Link::First(Stage::Delay);
    let stages = |params: &SuiteParams, holder: &Link| -> Vec<Stage> {
        params.members(0, holder).iter().map(CopyParams::stage).collect()
    };
    assert_eq!(stages(&params, &holder), [Stage::Drive, Stage::Eq]);
    assert!(!params.layers[0].drive.on.value(), "the layer's own stays out of it");

    // Nothing gets in front of the holder, which can't be dragged.
    let (eq, delay) = (window.tile("EQ"), window.tile("Delay"));
    window.drag(eq, delay - vec2(40.0, 0.0));
    assert_eq!(window.chain(), ["Delay", "EQ", "Drive"]);
    let (eq, delay) = (window.tile("EQ"), window.tile("Delay"));
    window.drag(delay, eq + vec2(60.0, 0.0));
    assert_eq!(window.chain(), ["Delay", "EQ", "Drive"]);

    // Out of it, behind the holder.
    let drive = window.tile("Drive");
    window.right_click(drive);
    let out = window.centre_of("Move out of the subchain");
    window.click(out);
    assert_eq!(window.chain(), ["+ EQ", "Delay", "Drive", "Reverb", "Limiter"]);

    // The subchain comes along with a duplicate, and what moves it too.
    let member = Link::Copy(params.members(0, &holder)[0].knobs.clone());
    let knob = moves(&window, &member, "eq_hc").target;
    params.assign(0, Assignment::new(Source::Envelope, knob, 0.5));
    let delay = window.tile("Delay");
    window.click(delay);
    let duplicate = window.centre_of("Duplicate");
    window.click(duplicate);
    let copies = params.copies(0);
    let twin = copies.iter().find(|copy| copy.stage() == Stage::Delay).unwrap();
    let twin = Link::Copy(twin.knobs.clone());
    assert_eq!(stages(&params, &twin), [Stage::Eq]);
    let member = Link::Copy(params.members(0, &twin)[0].knobs.clone());
    assert_eq!(moves(&window, &member, "eq_hc").pulls, [(Source::Envelope, 0.5)]);
    let remove = window.centre_of("Remove");
    window.click(remove);
    assert_eq!(stages(&params, &holder), [Stage::Eq]);
    assert_eq!(params.copies(0).len(), 2, "the EQ and the drive that moved out");
}

#[test]
fn a_split_has_another_path_that_holds_no_splits() {
    let mut window = Window::with_host();
    let params = window.editor.params.clone();
    for name in ["Split", "Drive", "Return", "Split"] {
        let entry = window.entry(name);
        window.click(entry);
        window.frame(vec![]);
    }
    assert_eq!(
        window.chain(),
        ["Delay", "Split 1", "Drive", "Return", "Split 2", "Reverb", "Limiter", "+ Add", "+ Add"],
        "each path shows below the tiles"
    );
    let split = window.tile("Split 1");
    window.click(split);
    let path = window.on_card("Other path");
    window.click(path);
    window.centre_of("Other path of Split 1");
    let listed = |window: &mut Window, name: &str| {
        window.texts().iter().any(|(text, at)| text == name && at.right() < 246.0)
    };
    assert!(!listed(&mut window, "Split") && !listed(&mut window, "Return"));
    let modulation = window.entry("Modulation");
    window.click(modulation);
    let members = params.members(0, &Link::First(Stage::Split));
    assert_eq!(members.iter().map(CopyParams::stage).collect::<Vec<_>>(), [Stage::Modulator]);
}

#[test]
fn effects_on_a_cable_work_like_tiles() {
    let mut window = Window::with_host();
    let params = window.editor.params.clone();
    for name in ["Split", "Drive", "Tremolo", "Return"] {
        let entry = window.entry(name);
        window.click(entry);
        window.frame(vec![]);
    }
    let split = Link::First(Stage::Split);
    let on_path =
        || -> Vec<Stage> { params.members(0, &split).iter().map(CopyParams::stage).collect() };
    // From the list onto the cable.
    let (modulation, cable) = (window.entry("Modulation"), window.tile("+ Add"));
    window.drag(modulation, cable);
    assert_eq!(on_path(), [Stage::Modulator]);
    assert!(!params.layers[0].modulator.on.value());
    window.on_card("Modulation");

    // One in the chain goes there with its settings and what moves it.
    let knob = moves(&window, &Link::First(Stage::Drive), "dr_dr").target;
    params.assign(0, Assignment::new(Source::Envelope, knob, 0.5));
    let (drive, modulation) = (window.tile("Drive"), window.tile("Modulation"));
    window.drag(drive, modulation + vec2(15.0, 0.0));
    window.frame(vec![]);
    assert_eq!(on_path(), [Stage::Modulator, Stage::Drive]);
    assert!(!params.layers[0].drive.on.value(), "it is not heard twice");
    let drive = Link::Copy(params.members(0, &split)[1].knobs.clone());
    assert_eq!(moves(&window, &drive, "dr_dr").pulls, [(Source::Envelope, 0.5)]);

    // New ones go behind the selected one, but a split stays in the chain.
    let modulation = window.tile("Modulation");
    window.click(modulation);
    let eq = window.entry("EQ");
    window.click(eq);
    assert_eq!(on_path(), [Stage::Modulator, Stage::Eq, Stage::Drive]);
    let duplicate = window.on_card("Duplicate");
    window.click(duplicate);
    assert_eq!(on_path(), [Stage::Modulator, Stage::Eq, Stage::Eq, Stage::Drive]);
    let remove = window.on_card("Remove");
    window.click(remove);
    assert_eq!(on_path().len(), 3);

    // Back into the chain, by hand and by the menu.
    let (modulation, reverb) = (window.tile("Modulation"), window.tile("Reverb"));
    window.drag(modulation, reverb);
    assert_eq!(on_path(), [Stage::Eq, Stage::Drive]);
    let drive = window.tile("Drive");
    window.right_click(drive);
    let out = window.centre_of("Move to the chain");
    window.click(out);
    assert_eq!(on_path(), [Stage::Eq]);
    let eq = window.tile("EQ");
    // Long enough after the last click not to count as a third.
    window.time += 1.0;
    window.click(eq);
    window.click(eq);
    window.centre_of("Other path of Split");
}

#[test]
fn a_subchain_is_blended_by_its_holder_or_by_itself() {
    let mut window = Window::with_host();
    let params = window.editor.params.clone();
    let text = "c0 dr_ in dl_ 1\nc1 dr_ in eq_ 1\n";
    params.set_copies(0, crate::params::read_copies(text));
    window.requests();
    for (name, mixes) in [("Delay", "Delay Mix"), ("EQ", "Chain Edits")] {
        let tile = window.tile(name);
        window.click(tile);
        window.click(tile);
        assert!(window.texts().iter().any(|(text, _)| *text == format!("Inside {name}")));
        let area = window.chain_area();
        let texts = window.texts();
        let mix = texts.iter().find(|(text, at)| text.starts_with("Mix ") && at.top() < area.top());
        let mix = mix.expect("a mix").1.center();
        window.drag(mix, mix - vec2(30.0, 0.0));
        let requests = window.requests();
        assert!(requests.iter().all(|(_, name, _)| name == mixes), "{requests:?}");
        assert!(!requests.is_empty());
        let back = window.centre_of("Back to the chain");
        window.click(back);
    }
    let blend = params.members(0, &Link::First(Stage::Eq))[0].within.clone().unwrap().blend;
    assert!(blend.value() < 0.9, "at {}", blend.value());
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
    let switch = window.editor.params.layers[0].modulator.on.as_ptr();
    // SAFETY: the parameters are alive and used on one thread.
    unsafe { switch._internal_set_normalized_value(1.0) };
    window.frame(vec![]);
    remove(&mut window, "Modulation");
    assert_eq!(window.chain(), ["Limiter"]);
    // Something else holds it on, and what is heard must be seen.
    for _ in 0..12 {
        window.frame(vec![]);
    }
    assert_eq!(window.chain(), ["Modulation", "Limiter"]);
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
    params.set_copies(0, vec![copy(Stage::Gate, None), copy(Stage::Modulator, None)]);
    let mut chain = crate::dsp::chain::Chain::new(48_000.0);
    params.attach(chain.publisher(48_000.0));
    let (mut left, mut right) = (vec![1e-4; 24_000], vec![1e-4; 24_000]);
    chain.process(&params.settings(120.0), &mut left, &mut right, None);
    window.frame(vec![]);
    let [gate, modulation] = [0, 1].map(|index| Link::Copy(params.copies(0)[index].knobs.clone()));
    let shown = window.editor.bars.reduction(0, &gate).unwrap();
    assert!((shown - 40.0).abs() < 1.0, "the gate's range, not {shown}");
    assert_eq!(window.editor.bars.reduction(0, &modulation), None);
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
    window.select(Stage::Reverb);
    let params = window.editor.params.clone();
    let value = window.on_card("Size") + vec2(0.0, 18.0);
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
fn drawing_on_an_lfo_turns_its_shape_into_a_curve() {
    let mut window = Window::with_host();
    window.show(Page::Motion);
    let shape = |window: &Window| window.editor.params.layers[0].sources.lfo1.shape.to_string();
    let steps = |window: &Window| window.editor.params.layers[0].sources.lfo1.steps();
    let sine = steps(&window);
    // On the last bar of the first card, near the top.
    window.click(pos2(309.0, 134.0));
    assert_eq!(shape(&window), "Drawn curve");
    let drawn = steps(&window);
    assert!(drawn[15] > 0.5, "{drawn:?}");
    let apart = drawn[..15].iter().zip(&sine).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
    assert!(apart < 0.01, "the rest is the sine it was");
}

#[test]
fn a_vocoder_tells_when_there_is_no_voice() {
    let mut window = Window::with_host();
    window.select(Stage::Vocoder);
    let warns = |window: &mut Window| {
        window.texts().iter().any(|(text, _)| text == "No sound on the sidechain")
    };
    let params = window.editor.params.clone();
    let set = |on: f32| {
        // SAFETY: the parameter is alive and used on one thread.
        unsafe { params.layers[0].vocoder.on.as_ptr()._internal_set_normalized_value(on) };
    };
    set(0.0);
    assert!(!warns(&mut window), "switched off it misses nothing");
    set(1.0);
    assert!(warns(&mut window));
    window.editor.meters.hear_sidechain([&[0.0, 0.1], &[0.0, 0.0]]);
    assert!(!warns(&mut window));
}

#[test]
fn choices_open_as_a_list() {
    let mut window = Window::with_host();
    window.select(Stage::Drive);
    let kinds = window.centre_of("Overdrive");
    window.click(kinds);
    window.frame(vec![]);
    let fuzz = window.centre_of("Big fuzz");
    window.click(fuzz);
    let kind = &window.editor.params.layers[0].drive.kind;
    assert_eq!(kind.to_string(), "Big fuzz");
}

#[test]
fn drawing_on_a_pattern_starts_from_the_one_there_is() {
    let mut window = Window::with_host();
    let params = window.editor.params.clone();
    let tremolo = &params.layers[0].tremolo;
    let kind = tremolo.kind.preview_normalized(TremoloType::Pattern);
    // SAFETY: the parameter is alive and used on one thread.
    unsafe { tremolo.kind.as_ptr()._internal_set_normalized_value(kind) };
    window.select(Stage::Tremolo);
    let before = tremolo.steps();
    // The graph is right of the knobs, one bar after the other.
    let mix = window.on_card("Smooth");
    let left = pos2(mix.x + 56.0, mix.y - 60.0);
    window.click(left);
    let drawn = tremolo.steps();
    assert_eq!(drawn[1..], before[1..], "the others stay");
    assert_ne!(drawn[0], before[0]);
    window.right_click(left);
    assert_eq!(tremolo.steps()[0], 0.0, "a right click puts it back");
}

#[test]
fn the_compressors_curve_is_dragged_by_its_points() {
    let mut window = Window::with_host();
    window.select(Stage::Compressor);
    window.frame(vec![]);
    let own = |window: &Window| {
        let compressor = &window.editor.params.layers[0].compressor;
        (compressor.threshold.value(), compressor.ratio.value())
    };
    let before = own(&window);
    let at = |window: &Window, name: &str| {
        let targets = window.editor.notes.targets.borrow();
        targets.iter().find(|target| target.name == name).unwrap().rect.center()
    };
    let point = at(&window, "Threshold point");
    window.drag(point, point - vec2(60.0, 0.0));
    let (threshold, ratio) = own(&window);
    assert!(threshold < before.0 - 5.0, "{threshold} dB");
    assert_eq!(ratio, before.1);
    window.frame(vec![]);
    let point = at(&window, "Ratio point");
    window.drag(point, point + vec2(0.0, 25.0));
    assert!(own(&window).1 > before.1 + 0.5, "{}:1", own(&window).1);
    assert_eq!(own(&window).0, threshold);
}

#[test]
fn the_arrows_below_a_choice_step_through_it() {
    let mut window = Window::with_host();
    window.select(Stage::Compressor);
    let kind = |window: &Window| window.editor.params.layers[0].compressor.kind.to_string();
    let count = window.centre_of("1/3");
    // There is nothing before the first.
    window.click(count - vec2(24.0, 0.0));
    assert_eq!(kind(&window), "Clean");
    for expected in ["Optical", "Squash", "Squash"] {
        window.click(count + vec2(24.0, 0.0));
        assert_eq!(kind(&window), expected);
    }
    assert_eq!(window.requests().iter().filter(|(action, ..)| *action == "set").count(), 2);
}

/// Typing what a knob shows must lead back to about the same value.
#[test]
fn every_value_shown_can_be_typed() {
    let params = SuiteParams::default();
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
    let layer = &SuiteParams::default().layers[0];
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
    let params = SuiteParams::default();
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
    let trigger = layer.triggers.all()[0];
    for when in 0..=10 {
        for act in 0..=3 {
            // SAFETY: as above.
            unsafe {
                trigger.when.as_ptr()._internal_set_normalized_value(when as f32 / 10.0);
                trigger.act.as_ptr()._internal_set_normalized_value(act as f32 / 3.0);
            }
            explained(&help::TRIGGER, faces::trigger(trigger), "Trigger");
        }
    }
    explained(&help::MACROS, faces::macros(&params.macros), "Macros");
    explained(&help::TRIM, faces::trim(&params), "Trim");
    explained(&help::LIMITER, faces::limiter(&params.limiter), "Limiter");
    explained(&help::AUTO_LEVEL, faces::auto_level(&params.auto_level), "Auto level");
}

#[test]
fn every_control_is_explained_at_length() {
    for article in manual::articles() {
        assert!(article.text.len() > 20, "{}", article.title);
        for (label, hint) in &article.controls {
            let more = help::more(&article.title, label);
            assert!(!more.is_empty(), "{}: {label}", article.title);
            assert_ne!(more, *hint);
        }
    }
    // Every card leads to its article.
    for stage in Stage::ALL {
        assert_eq!(manual::title_of(help::of(stage)), Some(stage_name(stage)));
    }
}

#[test]
fn the_manual_is_searched_by_every_word() {
    let mut window = Window::new();
    let button = window.centre_of("Help");
    window.click(button);
    assert!(window.editor.guide.is_open);
    window.editor.guide.search = "tape wobble".to_owned();
    let has = |window: &mut Window, text: &str| window.texts().iter().any(|(own, _)| own == text);
    assert!(has(&mut window, "Delay") && !has(&mut window, "Gate"));
    window.editor.guide.search = "zzz".to_owned();
    assert!(has(&mut window, "Nothing found. Try a shorter word, or the name of a knob."));
    let button = window.centre_of("Help");
    window.click(button);
    assert!(!window.editor.guide.is_open && !window.chain().is_empty());
    assert!(window.requests().is_empty());
}

#[test]
fn while_clicks_explain_they_change_nothing() {
    let mut window = Window::with_host();
    window.editor.guide.explain_controls();
    window.frame(vec![]);
    window.frame(vec![]);
    let knob = window.on_card("Feedback") - vec2(0.0, 35.0);
    window.click(knob);
    window.frame(vec![]);
    window.centre_of("How many echoes there are.");
    window.centre_of(help::more("Delay", "Feedback"));
    let drive = window.entry("Drive");
    window.click(drive);
    window.frame(vec![]);
    window.centre_of(help::of(Stage::Drive).about);
    assert_eq!(window.chain(), ["Delay", "Reverb", "Limiter"], "nothing was added");
    assert!(window.requests().is_empty());

    let all = window.centre_of("All about Drive");
    window.click(all);
    window.frame(vec![]);
    assert!(window.editor.guide.is_open && !window.editor.guide.explains);
    window.centre_of("Bias");
}

#[test]
fn a_tooltip_shows_once_the_pointer_rests() {
    let mut window = Window::new();
    let at = window.on_card("Feedback") - vec2(0.0, 35.0);
    let shows = |window: &mut Window| {
        // The footer says it as well.
        let texts = window.texts();
        texts.iter().filter(|(text, _)| text == "How many echoes there are.").count()
    };
    window.frame(vec![Event::PointerMoved(at)]);
    assert_eq!(shows(&mut window), 1);
    for _ in 0..12 {
        window.frame(vec![]);
    }
    assert_eq!(shows(&mut window), 2);
    window.editor.guide.settings.tooltips = false;
    assert_eq!(shows(&mut window), 1);
}

#[test]
fn every_effect_is_in_one_group_with_all_its_settings() {
    let layer = &SuiteParams::default().layers[0];
    let mut stages: Vec<Stage> =
        Group::ALL.iter().flat_map(|group| group.stages()).copied().collect();
    assert_eq!(stages.len(), Stage::ALL.len());
    stages.sort_by_key(|stage| *stage as usize);
    assert_eq!(stages, Stage::ALL);
    for stage in Stage::ALL {
        let link = Link::First(stage);
        let face = link.face(layer);
        // Some knobs take turns, such as a delay's time in milliseconds or in beats.
        let hidden = match stage {
            Stage::Delay => 1,
            // And what only Pattern and Pump use.
            Stage::Tremolo => 5 + 16,
            // What the other types use.
            Stage::Modulator => 10,
            // What only the envelope or only Manual uses, and the wave on top of those.
            Stage::Wah => 7,
            // The notes left out, which are clicked on the keys.
            Stage::Autotune => 1,
            // The levels and the tone of the octaves.
            Stage::Pitch => 5,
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
fn strings_out_of_tune_show_in_the_tuners_place() {
    let mut window = Window::with_host();
    window.editor.params.report.drift.store(-22.4, Ordering::Relaxed);
    let texts = window.texts();
    let (_, sign) = texts.iter().find(|(text, _)| text == "22 cents flat").expect("the sign");
    for (text, place) in &texts {
        assert!(place == sign || !place.intersects(*sign), "it touches {text}");
    }
    window.click(sign.center());
    assert!(window.editor.tuner.is_open && window.editor.meters.is_tuning());
}

#[test]
fn the_tuner_only_shows_once_clicked() {
    let mut window = Window::new();
    let shows_note = |window: &mut Window| {
        window.editor.meters.show_pitch(Some(110.0));
        window.frame(vec![]);
        window.texts().iter().any(|(text, _)| text == "+0 cents" || text == "-0 cents")
    };
    assert!(!shows_note(&mut window));
    let tuner = window.centre_of("Tuner");
    window.click(tuner);
    assert!(shows_note(&mut window));
    assert!(window.editor.meters.is_silenced(), "muted while the page is open");
    window.centre_of("In tune");
    window.show_levels();
    assert!(shows_note(&mut window), "goes on in the header");
    assert!(!window.editor.meters.is_silenced(), "heard on another page");
    window.click(tuner);
    assert!(!shows_note(&mut window));
    assert!(window.requests().is_empty(), "the tuner is no setting of the sound");
}

#[test]
fn playing_sets_the_input_gain_once_it_is_accepted() {
    let mut window = Window::new();
    window.show_levels();
    let play = |window: &Window, loudness: f32| {
        // As the plugin does for every buffer.
        if window.editor.meters.is_listening() {
            let mut left = [0.5 * loudness; 2_400];
            left[7] = -loudness;
            window.editor.meters.hear(&left, &[f32::NAN; 2_400]);
        }
    };
    play(&window, 1.0);
    let start = window.centre_of("Set gain by playing");
    window.click(start);
    let ask = window.centre_of("Play as hard as you ever do");
    let apply = window.centre_of("Apply");
    window.click(apply);
    assert!(window.requests().is_empty(), "nothing to apply before anything was played");
    assert_eq!(window.centre_of("Play as hard as you ever do"), ask);

    // The loudest counts, however it goes on: -40 dB is 28 dB short of the -12 dB it aims for. A bump
    // against the guitar doesn't, however loud.
    for loudness in [0.002, 0.01, 0.01, 0.9, 0.7, 0.01, 0.01, 0.005] {
        play(&window, loudness);
    }
    window.centre_of("Loudest -40.0 dB");
    window.centre_of("Gain +28.0 dB");
    assert!(window.requests().is_empty(), "the result shows before it applies");
    window.click(apply);
    let gain = &window.editor.params.trim.gain;
    let requests = window.requests();
    assert_eq!(requests.len(), 3, "{requests:?}");
    assert_eq!(requests[1].1, "Input Gain");
    assert!((gain.preview_plain(requests[1].2) - 28.0).abs() < 0.01, "{requests:?}");
    assert!(!window.editor.meters.is_listening());

    // Cancelling changes nothing, and closing the window stops listening.
    window.frame(vec![]);
    window.click(start);
    play(&window, 0.1);
    let cancel = window.centre_of("Cancel");
    window.click(cancel);
    assert!(window.requests().is_empty() && !window.editor.meters.is_listening());
    window.click(start);
    window.editor.editor_closed();
    assert!(!window.editor.meters.is_listening());
}

#[test]
fn the_arrows_go_through_the_sounds_the_browser_lists() {
    let mut window = Window::new();
    let host = GuiContext::new(window.host.clone());
    let listed = window.editor.browser.listed(&window.editor.library);
    let name = |window: &Window, index: usize| window.editor.library.sounds[index].name.clone();
    window.editor.step(true, &host);
    assert_eq!(window.editor.params.sound_name(0), name(&window, listed[0]));
    let changing: Vec<_> = window.editor.meters.changing().collect();
    assert_eq!(changing, [0], "the echoes of the sound before are to ring out");
    window.editor.step(false, &host);
    assert_eq!(window.editor.params.sound_name(0), name(&window, listed[listed.len() - 1]));
}

#[test]
fn starred_sounds_make_a_list_for_the_arrows() {
    let mut window = Window::with_host();
    window.editor.browser.is_open = true;
    let sounds = &window.editor.library.sounds;
    let listed = window.editor.browser.listed(&window.editor.library);
    let names = [5, 2].map(|place| sounds[listed[place]].name.clone());
    for name in &names {
        let texts = window.texts();
        let (_, name) = texts.iter().rfind(|(text, _)| text == name).unwrap();
        window.click(name.left_center() - vec2(14.0, 0.0));
    }
    assert_eq!(window.editor.params.sound_name(0), "", "a star does not load the sound");
    let shelf = window.centre_of("Favourites");
    window.click(shelf);
    let listed = window.editor.browser.listed(&window.editor.library);
    let sounds = &window.editor.library.sounds;
    assert_eq!(
        listed.iter().map(|index| &sounds[*index].name).collect::<Vec<_>>(),
        [&names[0], &names[1]]
    );
    let host = GuiContext::new(window.host.clone());
    for name in [&names[0], &names[1], &names[0]] {
        window.editor.step(true, &host);
        assert_eq!(window.editor.params.sound_name(0), *name);
    }
    // Another click takes it out.
    let texts = window.texts();
    let numbered = format!("1. {}", names[0]);
    let (_, name) = texts.iter().rfind(|(text, _)| *text == numbered).unwrap();
    // Each has a button for the host to teach to a pedal, which loads it whatever is listed.
    window.right_click(name.center());
    let requests = window.requests();
    assert!(requests.iter().any(|(_, name, _)| name == "Pedal Favourite 1"), "{requests:?}");
    window.editor.browser.is_open = false;
    window.editor.meters.ask_favourite(1);
    window.frame(vec![]);
    assert_eq!(window.editor.params.sound_name(0), names[1]);
    window.editor.meters.ask_favourite(7);
    window.frame(vec![]);
    assert_eq!(window.editor.params.sound_name(0), names[1], "there are only two");
    window.editor.browser.is_open = true;
    window.frame(vec![]);
    window.click(name.left_center() - vec2(14.0, 0.0));
    assert_eq!(window.editor.browser.listed(&window.editor.library).len(), 1);
    // Without any, the arrows go through all.
    window.editor.browser.favourites.toggle(&names[1]);
    assert!(window.editor.browser.listed(&window.editor.library).is_empty());
    let before = window.editor.params.sound_name(0);
    window.editor.step(true, &host);
    assert_ne!(window.editor.params.sound_name(0), before);
}

#[test]
fn a_pedal_goes_through_the_sounds_while_the_window_is_open() {
    let mut window = Window::new();
    let listed = window.editor.browser.listed(&window.editor.library);
    let third = window.editor.library.sounds[listed[2]].name.clone();
    for _ in 0..3 {
        window.editor.meters.step_sound(true);
    }
    window.frame(vec![]);
    assert_eq!(window.editor.params.sound_name(0), third);
    window.frame(vec![]);
    assert_eq!(window.editor.params.sound_name(0), third, "only once");
}

#[test]
fn two_versions_of_a_sound_are_kept_with_their_chains() {
    let mut window = Window::with_host();
    let params = window.editor.params.clone();
    params.set_copies(0, vec![copy(Stage::Eq, Some(Stage::Delay))]);
    let click = |window: &mut Window, text: &str| {
        let at = window.centre_of(text);
        window.click(at);
        window.frame(vec![]);
        window.frame(vec![]);
    };
    // One that is switched off keeps its tile too.
    window.editor.params.show(0, Stage::Gate, true);
    let before = window.chain();
    assert_eq!(window.editor.meters.compared(), None);
    click(&mut window, "A / B");
    assert_eq!(window.editor.meters.compared(), Some((0, 1)));
    assert_eq!(window.chain(), before, "B starts as a copy");
    window.requests();

    params.set_copies(0, Vec::new());
    let drive = window.entry("Drive");
    window.click(drive);
    let changed = window.chain();
    assert_ne!(changed, before);
    click(&mut window, "A");
    assert_eq!(window.editor.meters.compared(), Some((0, 0)));
    assert_eq!(window.chain(), before);
    assert!(!params.layers[0].drive.on.value());
    click(&mut window, "B");
    assert_eq!(window.chain(), changed);
    assert!(params.layers[0].drive.on.value() && params.copies(0).is_empty());

    click(&mut window, "Copy");
    click(&mut window, "A");
    assert_eq!(window.chain(), changed, "both are the same now");
    click(&mut window, "Keep");
    assert_eq!(window.editor.meters.compared(), None);
    window.centre_of("A / B");
    click(&mut window, "A / B");
    window.editor.editor_closed();
    assert_eq!(window.editor.meters.compared(), None, "nothing is turned down unseen");
}

#[test]
fn searching_narrows_the_sounds() {
    let mut window = Window::new();
    let menu = window.centre_of("Presets");
    window.click(menu);
    let search = window.centre_of("Search");
    window.click(search);
    window.frame(vec![Event::Text("ECHOES".to_owned())]);
    let listed = window.editor.browser.listed(&window.editor.library);
    assert!(!listed.is_empty());
    for index in listed {
        assert!(window.editor.library.sounds[index].name.to_lowercase().contains("echoes"));
    }
}

#[test]
fn an_effects_menu_sets_only_that_effect() {
    let mut window = Window::new();
    window.select(Stage::Drive);
    // The browser's button in the header may be called the same.
    let menu = window.on_card("Presets");
    window.click(menu);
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
    for name in ["Jazz Clean", "Shimmer Hall", "Shimmer Hall"] {
        let index = window.editor.library.find(name).unwrap();
        window.editor.handle(Some(Request::Add(index)), &host);
    }
    assert_eq!(window.editor.params.sound_name(0), "Jazz Clean + Shimmer Hall");
}

#[test]
fn the_names_of_the_sounds_are_saved_with_the_project() {
    let window = Window::new();
    window.editor.params.set_sound_name(0, "Jazz Clean".to_owned());
    let saved = window.editor.params.serialize_fields();
    let params = SuiteParams::default();
    params.deserialize_fields(&saved);
    assert_eq!(params.sound_name(0), "Jazz Clean");
    params.deserialize_fields(&Default::default());
    assert_eq!(params.sound_name(0), "");
}

fn moves(window: &Window, link: &Link, id: &str) -> KnobMoves {
    let moves = window.editor.params.moves(0, link);
    moves.into_iter().find(|moves| moves.target.id == id).unwrap()
}

#[test]
fn the_menu_of_a_knob_lets_a_source_move_it() {
    let mut window = Window::new();
    window.select(Stage::Eq);
    let there = |window: &Window| moves(window, &Link::First(Stage::Eq), "eq_hc").pulls;
    let marks = |window: &Window| {
        let requests = window.requests();
        assert!(requests.iter().all(|(_, name, _)| name == "Chain Edits"), "{requests:?}");
        requests.len() / 3
    };
    let knob = window.on_card("High cut") - vec2(0.0, 35.0);
    window.right_click(knob);
    let lfo = window.centre_of("LFO 2");
    window.click(lfo);
    assert_eq!(there(&window), [(Source::Lfo2, 0.5)]);
    assert_eq!(marks(&window), 1, "one step to undo, and the knob stays where it was set");

    // The menu stays open to set how far.
    let amount = window.centre_of("+50%");
    window.drag(amount, amount - vec2(60.0, 0.0));
    let [(_, now)] = there(&window)[..] else { panic!("it should still move") };
    assert!((-0.35..-0.15).contains(&now), "dragged to {now}");
    assert_eq!(marks(&window), 1, "a drag is one step");

    let amount = window.centre_of(&format!("{:+.0}%", 100.0 * now));
    window.click(pos2(amount.x + 87.0, amount.y));
    assert!(there(&window).is_empty());
    assert_eq!(marks(&window), 1);
}

#[test]
fn dragging_a_point_of_the_eq_moves_its_frequency_and_level() {
    let mut window = Window::with_host();
    window.select(Stage::Eq);
    let params = window.editor.params.clone();
    let eq = &params.layers[0].eq;
    let point = |window: &Window, name: &str| {
        let targets = window.editor.notes.targets.borrow();
        let found = targets.iter().find(|t| t.kind == Kind::Button && t.name == name);
        found.unwrap().rect.center()
    };
    window.requests();
    let mid = point(&window, "Mid 2");
    window.drag(mid, mid + vec2(40.0, -30.0));
    assert!(eq.second_mid.value() > 3.0 && eq.second_mid_frequency.value() > 4_000.0);
    let requests = window.requests();
    let count = |action: &str| requests.iter().filter(|(own, ..)| *own == action).count();
    assert_eq!((count("begin"), count("end")), (2, 2), "one change of each");
    let moved = point(&window, "Mid 2");
    assert!((moved - mid - vec2(40.0, -30.0)).length() < 1.0, "it stays under the pointer");

    // The points of the cuts wait at the ends, where they are off.
    assert!(!eq.low_cut.to_string().contains("Hz"));
    let cut = point(&window, "Low cut");
    window.drag(cut, cut + vec2(100.0, 0.0));
    assert!((50.0..500.0).contains(&eq.low_cut.value()), "{}", eq.low_cut.value());
    let cut = point(&window, "Low cut");
    window.click(cut);
    window.click(cut);
    assert_eq!(eq.low_cut.to_string(), "Off");
}

#[test]
fn switches_can_be_moved_and_the_levels_cannot() {
    let mut window = Window::new();
    let has = |window: &mut Window| window.texts().iter().any(|(text, _)| text == "Move with");
    for (name, up, stage) in [
        ("Ceiling", 35.0, None),
        ("Input", 35.0, None),
        ("HPF", 0.0, Some(Stage::Compressor)),
        ("EQ", 0.0, Some(Stage::Eq)),
    ] {
        let can = stage.is_some();
        let at = match stage {
            Some(stage) => {
                window.show(Page::Chain);
                window.select(stage);
                window.on_card(name)
            }
            None => {
                window.show_levels();
                window.centre_of(name)
            }
        } - vec2(0.0, up);
        window.right_click(at);
        assert_eq!(has(&mut window), can, "{name}");
        window.click(pos2(5.0, 5.0));
        window.frame(vec![]);
        assert!(!has(&mut window), "a click elsewhere closes it");
    }
}

#[test]
fn too_much_load_is_only_warned_of() {
    let mut window = Window::with_host();
    let params = window.editor.params.clone();
    // SAFETY: the parameters are alive and used on one thread.
    unsafe { params.layers[0].switch(Stage::Amp).as_ptr()._internal_set_normalized_value(1.0) };
    window.frame(vec![]);
    let strain = |window: &mut Window, is_strained: bool| {
        window.editor.meters.strained.store(is_strained, Ordering::Relaxed);
        window.frame(vec![]);
    };
    let warning = |window: &mut Window| {
        window.texts().into_iter().map(|(text, _)| text).find(|text| text.starts_with("Close to"))
    };
    assert_eq!(warning(&mut window), None);
    strain(&mut window, true);
    for page in Page::ALL {
        window.show(page);
        let text = warning(&mut window).unwrap_or_else(|| panic!("{}", page.name()));
        assert!(text.contains("Heaviest: Amp, Reverb"), "{text}");
    }
    window.requests();
    let show = window.centre_of("Show me");
    window.click(show);
    window.frame(vec![]);
    window.on_card("Presence");
    let hide = window.centre_of("Hide");
    window.click(hide);
    assert_eq!(warning(&mut window), None);
    assert!(window.requests().is_empty(), "nothing is switched for it");
    // Until it is over and comes again.
    strain(&mut window, false);
    strain(&mut window, true);
    assert!(warning(&mut window).is_some());
}

#[test]
fn the_window_says_when_no_more_fits() {
    let mut window = Window::with_host();
    let params = window.editor.params.clone();
    let hint = |window: &mut Window, at: Pos2| {
        window.frame(vec![Event::PointerMoved(at)]);
        window.editor.notes.hint.get()
    };
    let reverb = window.entry("Reverb");
    let usual = hint(&mut window, reverb);
    assert_ne!(usual, chain::TOO_HEAVY);
    // While what plays takes nearly all there is.
    for _ in 0..100 {
        window.editor.meters.measure_load(0.0080, 0.01);
        window.frame(vec![]);
    }
    assert_eq!(hint(&mut window, reverb), chain::TOO_HEAVY);
    window.editor.browser.is_open = true;
    let sound = window.centre_of("+");
    window.frame(vec![Event::PointerMoved(sound)]);
    assert!(window.texts().iter().any(|(text, _)| text.contains(chain::TOO_HEAVY)));
    window.editor.browser.is_open = false;

    while params.has_room(0, 1) {
        let mut copies = params.copies(0);
        copies.push(copy(Stage::Width, None));
        params.set_copies(0, copies);
    }
    let count = params.copies(0).len();
    window.click(reverb);
    assert_eq!(params.copies(0).len(), count);
    let full = "There is no room for another copy. Remove one first.";
    assert!(window.texts().iter().any(|(text, _)| text == full));
    // The first of an effect always has a place.
    let modulation = window.entry("Modulation");
    window.click(modulation);
    assert!(params.is_shown(0, Stage::Modulator));
    // A project may come with more.
    let mut copies = params.copies(0);
    copies.push(copy(Stage::Width, None));
    params.set_copies(0, copies);
    assert!(window.texts().iter().any(|(text, _)| text.contains("more copies than can play")));
}

/// Whatever makes an effect from another one or from a preset brings the files.
#[test]
fn files_go_along_with_effects_and_sounds() {
    let mut window = Window::with_host();
    let params = window.editor.params.clone();
    let folder = crate::library::tests::Folder::new("carried");
    window.editor.library = Library::open(Some(folder.0.clone()));
    let host = GuiContext::new(window.host.clone());
    let request = |window: &mut Window, request| {
        window.requests();
        window.editor.handle(Some(request), &host);
        window
            .requests()
            .iter()
            .filter(|(action, name, _)| *action == "set" && name == "Chain Edits")
            .count()
    };
    let paths = |link: &Link| -> Vec<String> {
        link.files(&params.layers[0]).iter().map(|file| file.path()).collect()
    };
    let first = Link::First(Stage::Cabinet);
    params.show(0, Stage::Cabinet, true);
    // SAFETY: the parameters are alive and used on one thread.
    unsafe { params.layers[0].cabinet.on.as_ptr()._internal_set_normalized_value(1.0) };
    let files = first.files(&params.layers[0]);
    files[1].choose("kept.wav");
    let tile = window.tile("Cabinet");
    window.click(tile);
    let duplicate = window.centre_of("Duplicate");
    window.click(duplicate);
    let copy = Link::Copy(params.copies(0)[0].knobs.clone());
    assert_eq!(paths(&copy), ["", "kept.wav"]);

    // As a preset of the effect, for the first and a copy, and as a whole sound, replacing or added.
    request(&mut window, Request::Save(Some(first.clone()), "Speakers".to_owned()));
    request(&mut window, Request::Save(None, "Whole".to_owned()));
    let find = |window: &Window, name: &str| window.editor.library.find(name).unwrap();
    for link in [&first, &copy] {
        link.files(&params.layers[0])[1].choose("other.wav");
        let targets = {
            let presets = window.editor.library.for_effect(&params.layers[0], link);
            presets.into_iter().find(|(sound, _)| sound.name == "Speakers").unwrap().1
        };
        assert_eq!(request(&mut window, Request::SetEffect(link.clone(), targets)), 1, "one step");
        assert_eq!(paths(link), ["", "kept.wav"]);
    }
    files[1].choose("");
    let whole = find(&window, "Whole");
    assert!(request(&mut window, Request::Load(whole)) > 0);
    let all = || -> Vec<Vec<String>> {
        let links = params.links(0).into_iter().filter(|link| link.stage() == Stage::Cabinet);
        links.map(|link| paths(&link)).collect()
    };
    assert_eq!(all(), [["", "kept.wav"], ["", "kept.wav"]]);
    files[1].choose("");
    params.set_copies(0, Vec::new());
    let whole = find(&window, "Whole");
    assert!(request(&mut window, Request::Add(whole)) > 0);
    assert_eq!(all(), [["", "kept.wav"], ["", "kept.wav"]]);
}

#[test]
fn a_duplicate_moves_alike_and_takes_its_moves_along_when_removed() {
    let mut window = Window::with_host();
    let params = window.editor.params.clone();
    let tile = window.tile("Delay");
    window.click(tile);
    let knob = window.centre_of("Feedback") - vec2(0.0, 35.0);
    window.right_click(knob);
    let envelope = window.centre_of("Envelope");
    window.click(envelope);
    window.click(pos2(5.0, 5.0));
    let first = Link::First(Stage::Delay);
    assert_eq!(moves(&window, &first, "dl_fb").pulls, [(Source::Envelope, 0.5)]);

    let duplicate = window.centre_of("Duplicate");
    window.click(duplicate);
    // One of a copy, which has more copies made of it in turn.
    window.click(duplicate);
    let copies = params.copies(0);
    let links: Vec<Link> = copies.iter().map(|copy| Link::Copy(copy.knobs.clone())).collect();
    assert_eq!(links.len(), 2);
    for link in &links {
        assert_eq!(moves(&window, link, "dl_fb").pulls, [(Source::Envelope, 0.5)]);
    }
    let saved = params.serialize_fields();

    params
        .assign(0, Assignment::new(Source::Pitch, moves(&window, &links[0], "dl_tn").target, 0.2));
    let tile = window.tile("Delay 2");
    window.frame(vec![Event::PointerMoved(tile)]);
    window.click(tile + vec2(43.0, -25.0));
    assert_eq!(params.assignments(0).len(), 2, "only those of the one removed are gone");
    let removed = &links[0];
    assert!(params.moves(0, removed).is_empty());

    // An undo brings back the copy, its number and what moves it, and the other plays on.
    params.deserialize_fields(&saved);
    assert_eq!(params.serialize_fields(), saved);
    let numbers = |copies: &[CopyParams]| copies.iter().map(CopyParams::number).collect::<Vec<_>>();
    assert_eq!(numbers(&params.copies(0)), numbers(&copies));
    assert!(Arc::ptr_eq(&params.copies(0)[1].knobs, &copies[1].knobs));
}

#[test]
fn a_knob_shows_how_far_it_moves_and_where_it_is() {
    let params = SuiteParams::default();
    let mut chain = crate::dsp::chain::Chain::new(48_000.0);
    params.attach(chain.publisher(48_000.0));
    let link = Link::First(Stage::Delay);
    let knob = |params: &SuiteParams| {
        params.moves(0, &link).into_iter().find(|moves| moves.target.id == "dl_mx").unwrap()
    };
    assert_eq!(knob(&params).now, None);
    for (source, amount) in [(Source::Macro1, 0.5), (Source::Lfo1, -0.1)] {
        params.assign(0, Assignment::new(source, knob(&params).target, amount));
    }
    let (low, high) = knob(&params).range(0.2);
    assert!((low - 0.1).abs() < 1e-5 && (high - 0.8).abs() < 1e-5, "{low} to {high}");
    assert_eq!(knob(&params).range(0.9).1, 1.0);

    params.unassign(0, Source::Lfo1, &knob(&params).target);
    // SAFETY: the parameters are alive and used on one thread.
    unsafe { params.macros.all()[0].as_ptr()._internal_set_normalized_value(1.0) };
    let (mut left, mut right) = (vec![0.0; 4_800], vec![0.0; 4_800]);
    chain.process(&params.settings(120.0), &mut left, &mut right, None);
    let now = knob(&params).now.unwrap();
    assert!((now - 0.7).abs() < 0.01, "at {now}");
    assert!((params.layers[0].delay.mix.value() - 0.2).abs() < 1e-5, "the knob itself stays");
}

#[test]
fn many_assignments_stay_inside_the_window() {
    let mut window = Window::new();
    let sound = "c0 dr_ -\nc1 dr_ -\n";
    window.editor.params.set_copies(0, crate::params::read_copies(sound));
    for source in crate::dsp::modulation::Source::ALL {
        for id in ["tr_rt", "dr_dr"] {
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
    assert!(texts.iter().any(|(text, _)| text == "LFO 1: Drive 2 Drive"));
    for (text, rect) in texts {
        assert!(bounds.contains_rect(rect), "{text:?} leaves the window at {rect:?}");
    }
}

#[test]
fn the_levels_open_in_place_of_the_knobs() {
    let mut window = Window::new();
    let has =
        |window: &mut Window, text: &str| window.texts().iter().any(|(found, _)| found == text);
    window.show_levels();
    for name in ["Trim", "Auto level", "Limiter"] {
        assert!(has(&mut window, name), "{name}");
    }
    assert!(!has(&mut window, "All levels"), "the knobs and the tuner make room");
    let close = window.centre_of("Close levels");
    window.click(close);
    assert!(has(&mut window, "All levels") && !has(&mut window, "Trim"));
    assert!(!window.editor.browser.is_open, "the button is not the name behind it");
    assert!(window.requests().is_empty(), "looking changes no setting");
}

#[test]
fn the_motion_page_shows_the_list_or_one_trigger() {
    let mut window = Window::new();
    window.show(Page::Motion);
    let list = window.centre_of("List");
    window.centre_of("What moves what");
    for name in ["Trigger 1", "Trigger 2", "Trigger 3"] {
        let button = window.centre_of(name);
        window.click(button);
        let texts = window.texts();
        let count = texts.iter().filter(|(text, _)| text == name).count();
        assert_eq!(count, 2, "{name} is on its button and its card");
        assert!(!texts.iter().any(|(text, _)| text == "What moves what"));
        window.click(list);
    }
    window.centre_of("What moves what");
}

#[test]
fn triggers_take_over_what_was_played_and_turn_switches_over() {
    use crate::dsp::triggers::Sight;

    let mut window = Window::with_host();
    window.show(Page::Motion);
    let first = window.centre_of("Trigger 1");
    window.click(first);
    window.frame(vec![]);
    assert_eq!(window.editor.meters.watched(), Some(0));
    let sight = Sight { now: Some(-40.0), last: Some(-12.0), on: false };
    let levels = crate::dsp::chain::Levels { triggers: Some([sight; 3]), ..Default::default() };
    window.editor.meters.raise(&levels);
    let button = window.centre_of("Set to last pick");
    window.click(button);
    let level = window.editor.params.layers[0].triggers.all()[0].level.value();
    assert!((level + 14.0).abs() < 0.01, "set to {level}");

    // Every condition fits beside its knobs, whatever it hears.
    let trigger = window.editor.params.clone();
    let trigger = trigger.layers[0].triggers.all()[0];
    for when in 0..=10 {
        // SAFETY: the parameters are alive and used on one thread.
        unsafe { trigger.when.as_ptr()._internal_set_normalized_value(when as f32 / 10.0) };
        window.editor.meters.raise(&levels);
        let texts = window.texts();
        for (index, (text, rect)) in texts.iter().enumerate() {
            for (other, other_rect) in &texts[index + 1..] {
                let touch = rect.shrink(0.1).intersects(*other_rect);
                assert!(!touch, "{text:?} overlaps {other:?} waiting for {when}");
            }
        }
    }

    window.show(Page::Chain);
    window.frame(vec![]);
    assert_eq!(window.editor.meters.watched(), None);
    for (name, stage, amount) in [("Gate", Stage::Gate, 1.0), ("EQ", Stage::Eq, 1.0)] {
        window.select(stage);
        let title = window.on_card(name);
        window.right_click(title);
        let entry = window.centre_of("Trigger 2");
        window.click(entry);
        window.click(pos2(5.0, 5.0));
        let id = format!("{}on", crate::params::stage_prefix(stage));
        assert_eq!(moves(&window, &Link::First(stage), &id).pulls, [(Source::Trigger2, amount)]);
    }
}

/// Draws the card of every effect into `target/window/cards`, for looking at their knobs.
#[test]
#[ignore]
fn draw_cards() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/window/cards");
    std::fs::create_dir_all(&folder).unwrap();
    for stage in Stage::ALL {
        let mut window = Window::new();
        let params = window.editor.params.clone();
        params.show(0, stage, true);
        // SAFETY: the parameters are alive and used on one thread.
        unsafe { params.layers[0].switch(stage).as_ptr()._internal_set_normalized_value(1.0) };
        // The type that shows the most.
        let kind = params.layers[0].tremolo.kind.as_ptr();
        // SAFETY: as above.
        unsafe { kind._internal_set_normalized_value(0.75) };
        let tile = window.tile(stage_name(stage));
        window.click(tile);
        let output = window.frame(vec![]);
        let shapes = window.context.tessellate(output.shapes, output.pixels_per_point);
        let size = [WINDOW_SIZE.width as usize, WINDOW_SIZE.height as usize];
        let image = window.canvas.paint(size, &shapes);
        std::fs::write(folder.join(stage_name(stage)).with_extension("ppm"), image).unwrap();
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
            layers: [crate::dsp::Reduction {
                gate_db: 12.0,
                compressor_db: 5.0,
                gate_heard: 0.0015,
            }],
            ..Default::default()
        });
        let output = window.frame(vec![]);
        let shapes = window.context.tessellate(output.shapes, output.pixels_per_point);
        let size = [WINDOW_SIZE.width as usize, WINDOW_SIZE.height as usize];
        let image = window.canvas.paint(size, &shapes);
        std::fs::write(folder.join(name).with_extension("ppm"), image).unwrap();
    };
    let folder_of_files = crate::library::tests::Folder::new("drawn");
    std::fs::create_dir_all(&folder_of_files.0).unwrap();
    let file = folder_of_files.0.join("Greenback SM57.wav");
    std::fs::write(&file, crate::wav::tests::mono(48_000, &[0.5, 0.2])).unwrap();
    let chain = crate::dsp::chain::Chain::new(48_000.0);
    params.attach(chain.publisher(48_000.0));
    params.layers[0].cabinet.responses[0].file.choose(file.to_str().unwrap());
    params.layers[0].cabinet.responses[1].file.choose("gone.wav");
    let capture = folder_of_files.0.join("Deluxe crunch.nam");
    std::fs::write(&capture, crate::dsp::capture_files::wire(48_000, "")).unwrap();
    params.layers[0].amp.capture.file.choose(capture.to_str().unwrap());
    for stage in [Stage::Amp, Stage::Cabinet] {
        // SAFETY: the parameters are alive and used on one thread.
        unsafe { params.layers[0].switch(stage).as_ptr()._internal_set_normalized_value(1.0) };
    }
    params.layers[0].files().iter().for_each(|file| file.load());
    let copies = [Stage::Compressor, Stage::Drive, Stage::Delay];
    params.set_copies(0, copies.map(|stage| copy(stage, Some(Stage::Drive))).into());
    window.editor.tuner.is_open = true;
    window.editor.tuner.read("tuning Standard");
    save(&mut window, "tuner");
    window.editor.tuner.is_open = false;
    let mut looper = crate::dsp::looper::Looper::new(48_000.0);
    looper.attach(params.looper.control.clone());
    let own = params.settings(120.0).looper;
    let mut sound = (0..).map(|i: u32| {
        let fades = 1.0 - (i % 24_000) as f32 / 24_000.0;
        0.4 * fades * (i as f32 * 0.03).sin()
    });
    params.looper.control.send(crate::dsp::looper::Command::Record);
    for _ in 0..500 {
        let played: Vec<f32> = sound.by_ref().take(960).collect();
        let mut frames: Vec<_> = played.iter().map(|x| [*x; 2]).collect();
        looper.process(&own, 120.0, played.into_iter(), &mut frames);
    }
    window.editor.loops = true;
    save(&mut window, "looper");
    window.editor.loops = false;
    save(&mut window, "chain");
    for stage in [Stage::Amp, Stage::Cabinet] {
        params.show(0, stage, true);
        let tile = window.tile(stage_name(stage));
        window.click(tile);
        save(&mut window, &format!("chain-{}", stage_name(stage)));
    }
    let vocoder = window.entry("Vocoder");
    window.click(vocoder);
    save(&mut window, "chain-vocoder");
    let reverb = window.tile("Reverb");
    window.click(reverb);
    window.click(reverb);
    for name in ["EQ", "Modulation"] {
        let entry = window.entry(name);
        window.click(entry);
    }
    save(&mut window, "subchain");
    let back = window.centre_of("Back to the chain");
    window.click(back);
    save(&mut window, "chain-with-subchain");
    for name in ["Split", "Drive", "Split", "Modulation", "Return"] {
        let entry = window.entry(name);
        window.click(entry);
    }
    let split = window.tile("Split 1");
    window.click(split);
    save(&mut window, "chain-split");
    let path = window.on_card("Other path");
    window.click(path);
    for name in ["EQ", "Tremolo"] {
        let entry = window.entry(name);
        window.click(entry);
    }
    save(&mut window, "path");
    let back = window.centre_of("Back to the chain");
    window.click(back);
    save(&mut window, "chain-path");
    let (delay, lane) = (window.tile("Delay"), window.on_card("Tremolo"));
    window.frame(vec![Event::PointerMoved(delay)]);
    window.frame(vec![button(delay, true)]);
    window.frame(vec![Event::PointerMoved(lane + vec2(60.0, 0.0))]);
    window.frame(vec![Event::PointerMoved(lane + vec2(40.0, 0.0))]);
    save(&mut window, "path-drag");
    window.frame(vec![button(lane + vec2(40.0, 0.0), false)]);
    save(&mut window, "path-dropped");
    let compare = window.centre_of("A / B");
    window.click(compare);
    window.editor.meters.show_matched(true);
    save(&mut window, "compare");
    let tile = window.tile("Reverb");
    window.frame(vec![Event::PointerMoved(tile)]);
    window.frame(vec![button(tile, true)]);
    window.frame(vec![Event::PointerMoved(tile - vec2(300.0, 60.0))]);
    save(&mut window, "chain-drag");
    window.frame(vec![button(tile - vec2(300.0, 60.0), false)]);
    for page in Page::ALL.into_iter().filter(|page| *page != Page::Chain) {
        window.show(page);
        save(&mut window, page.name());
    }
    let second = window.centre_of("Trigger 2");
    window.click(second);
    save(&mut window, "Triggers");
    let list = window.centre_of("List");
    window.click(list);
    window.show_levels();
    save(&mut window, "Levels");
    window.show(Page::Chain);
    window.select(Stage::Cabinet);
    window.editor.meters.strained.store(true, Ordering::Relaxed);
    save(&mut window, "strained");
    window.editor.meters.strained.store(false, Ordering::Relaxed);
    window.editor.picker = Picker::starting_in(folder_of_files.0.clone());
    let speaker = window.centre_of("Speaker 1: Greenback SM57");
    window.click(speaker);
    save(&mut window, "files");
    let done = window.centre_of("Done");
    window.click(done);
    params.set_copies(0, Vec::new());
    window.select(Stage::Wah);
    window.frame(vec![]);
    save(&mut window, "wah");
    window.select(Stage::Pitch);
    window.frame(vec![]);
    save(&mut window, "pitch");
    // SAFETY: the parameter is alive and used on one thread.
    unsafe { params.layers[0].pitch.kind.as_ptr()._internal_set_normalized_value(0.5) };
    window.frame(vec![]);
    save(&mut window, "octaves");
    window.select(Stage::Modulator);
    let kind = params.layers[0].modulator.kind.as_ptr();
    for (name, value) in [("chorus", 0.0), ("phaser", 5.0 / 7.0), ("rotary", 1.0)] {
        // SAFETY: the parameter is alive and used on one thread.
        unsafe { kind._internal_set_normalized_value(value) };
        window.frame(vec![]);
        save(&mut window, name);
    }
    window.select(Stage::Eq);
    let map = params.layers[0].param_map();
    let preset =
        crate::presets::EFFECT_PRESETS.iter().find(|(_, _, name, _)| *name == "Fit the Mix");
    for (id, value) in preset.unwrap().3.iter().chain(&[("eq_on", 1.0)]) {
        let (_, param, _) = map.iter().find(|(own, ..)| own == id).unwrap();
        // SAFETY: the parameters are alive and used on one thread.
        unsafe { param._internal_set_normalized_value(param.preview_normalized(*value)) };
    }
    let targets = window.editor.notes.targets.borrow();
    let point = targets.iter().find(|t| t.kind == Kind::Button && t.name == "Mid 2").unwrap();
    let at = point.rect.center();
    drop(targets);
    // A low chord, with less of each harmonic than of the one before.
    let sample = |i: usize| -> f32 {
        let tone = |hz: f32| (i as f32 / 48_000.0 * hz * std::f32::consts::TAU).sin() / hz * 8.0;
        [82.4, 123.5, 164.8]
            .iter()
            .flat_map(|hz| (1..60).map(move |h| hz * h as f32))
            .map(tone)
            .sum()
    };
    let sound: Vec<f32> = (0..4_800).map(sample).collect();
    window.editor.meters.scope.hear(&sound, &sound, 48_000.0);
    for _ in 0..30 {
        window.frame(vec![Event::PointerMoved(at)]);
    }
    save(&mut window, "eq");
    window.select(Stage::Drive);
    let kind = window.on_card(&params.layers[0].drive.kind.to_string());
    window.click(kind);
    window.frame(vec![]);
    save(&mut window, "choices");
    window.click(pos2(5.0, 5.0));
    let drive = moves(&window, &Link::First(Stage::Compressor), "cp_th").target;
    params.assign(0, Assignment::new(Source::Envelope, drive.clone(), 0.4));
    params.assign(0, Assignment::new(Source::Lfo1, drive, -0.1));
    window.select(Stage::Compressor);
    let knob = window.on_card("Threshold") - vec2(0.0, 35.0);
    window.right_click(knob);
    save(&mut window, "menu");
    window.click(pos2(5.0, 5.0));
    window.show(Page::Motion);
    save(&mut window, "motion-list");
    let first = window.centre_of("Connect");
    window.click(first);
    window.frame(vec![]);
    save(&mut window, "connect");
    let done = window.centre_of("Done");
    window.click(done);
    window.show(Page::Chain);
    window.select(Stage::Autotune);
    save(&mut window, "autotune");
    window.select(Stage::Delay);
    save(&mut window, "delay");
    window.select(Stage::Gate);
    let gate = &params.layers[0].gate;
    for (param, value) in [(gate.on.as_ptr(), 1.0), (gate.close.as_ptr(), 0.4)] {
        // SAFETY: the parameters are alive and used on one thread.
        unsafe { param._internal_set_normalized_value(value) };
    }
    save(&mut window, "gate");
    window.select(Stage::Compressor);
    window.editor.browser.is_open = true;
    for index in [3, 9, 1] {
        let name = window.editor.library.sounds[index].name.clone();
        window.editor.browser.favourites.toggle(&name);
    }
    save(&mut window, "browser");
    window.editor.browser.is_open = false;
    let presets = window.on_card("Presets");
    window.click(presets);
    window.frame(vec![]);
    save(&mut window, "effect-presets");
    window.click(pos2(5.0, 5.0));
    window.editor.guide.explain_controls();
    window.frame(vec![]);
    let knob = window.on_card("Threshold") - vec2(0.0, 35.0);
    window.click(knob);
    window.frame(vec![]);
    save(&mut window, "explain");
    window.editor.guide.explains = false;
    window.editor.guide.is_open = true;
    window.editor.guide.search = "tape wobble".to_owned();
    save(&mut window, "help-search");
    window.editor.guide.search.clear();
    window.editor.guide.topic = manual::Topic::Start;
    save(&mut window, "help");
}

#[test]
fn a_loop_is_opened_and_comes_back_with_the_project() {
    use crate::dsp::looper::{Command, Looper, State};
    let temporary = crate::library::tests::Folder::new("loop");
    std::fs::create_dir_all(&temporary.0).unwrap();
    let path = temporary.0.join("Riff.wav");
    let sound: Vec<f32> = (0..22_050).map(|i| 0.3 * (i as f32 * 0.05).sin()).collect();
    // At another rate than the looper's.
    std::fs::write(&path, crate::wav::tests::mono(44_100, &sound)).unwrap();

    let mut looper = Looper::new(48_000.0);
    let mut window = Window::with_host();
    let params = window.editor.params.clone();
    let own = &params.looper;
    looper.attach(own.control.clone());
    own.file.renew(48_000.0);
    let settings = params.settings(120.0).looper;
    let play = |looper: &mut Looper, blocks: usize| {
        for _ in 0..blocks {
            looper.process(&settings, 120.0, [0.0; 480].into_iter(), &mut [[0.0; 2]; 480]);
        }
    };
    window.editor.loops = true;
    let open = window.centre_of("Open");
    window.click(open);
    assert!(window.editor.picker.is_open());
    window.editor.picker.start_in(temporary.0.clone());
    window.editor.picker.open(own.file.clone(), "Loop".to_owned());
    let file = window.centre_of("Riff.wav");
    window.click(file);
    params.finish_loading();
    play(&mut looper, 5);
    assert_eq!(own.control.sight().state, State::Playing, "to hear which it is");
    assert!((own.control.sight().length - 0.5).abs() < 1e-4);
    let done = window.centre_of("Done");
    window.click(done);
    let told = |window: &mut Window, part: &str| {
        window.texts().iter().any(|(text, _)| text.contains(part))
    };
    assert!(told(&mut window, "Comes back with the project"));

    // What is added to it isn't in the file.
    for _ in 0..2 {
        own.control.send(Command::Record);
        play(&mut looper, 5);
    }
    assert!(told(&mut window, "Changed since it was saved"));
    own.control.send(Command::Undo);
    play(&mut looper, 100);
    own.control.ask_copy();
    play(&mut looper, 5);
    own.control.take_copy().unwrap().unwrap();
    assert!(told(&mut window, "Comes back with the project"));

    // The project opened again, by a plugin that already runs or doesn't yet.
    let saved = params.serialize_fields();
    let again = SuiteParams::default();
    let mut other = Looper::new(48_000.0);
    other.attach(again.looper.control.clone());
    again.deserialize_fields(&saved);
    again.looper.file.renew(48_000.0);
    again.looper.file.load();
    play(&mut other, 5);
    let sight = again.looper.control.sight();
    assert!(sight.state == State::Stopped && sight.length > 0.0, "but not playing");

    own.control.send(Command::Clear);
    play(&mut looper, 5);
    window.frame(vec![]);
    assert_eq!(own.file.path(), "");
    assert!(!told(&mut window, "Comes back with the project"));
    // As the host's undo does.
    params.deserialize_fields(&saved);
    play(&mut looper, 5);
    assert_eq!(own.control.sight().state, State::Stopped);
    // An older state without it takes nothing away.
    params.deserialize_fields(&Default::default());
    play(&mut looper, 5);
    assert_eq!(own.control.sight().state, State::Stopped);
    assert_eq!(own.file.path(), path.to_str().unwrap());

    // Nor does one from when another was there, once something new was recorded.
    own.control.send(Command::Clear);
    play(&mut looper, 5);
    params.serialize_fields();
    for blocks in [1, 100, 5] {
        own.control.send(Command::Record);
        play(&mut looper, blocks);
    }
    let recorded = own.control.sight().length;
    assert!(recorded > 0.6, "{recorded}");
    params.deserialize_fields(&saved);
    play(&mut looper, 5);
    assert_eq!(own.control.sight().length, recorded);
    assert_eq!(own.file.path(), "");

    own.control.send(Command::Clear);
    play(&mut looper, 5);
    std::fs::remove_file(&path).unwrap();
    params.deserialize_fields(&saved);
    assert!(told(&mut window, "file not found"));
}

#[test]
fn notes_are_left_out_of_autotune_on_its_keys() {
    let mut window = Window::with_host();
    window.select(Stage::Autotune);
    let params = window.editor.params.clone();
    let own = &params.layers[0].autotune;
    let set = |param: ParamPtr, value: f32| {
        // SAFETY: the parameters are alive and used on one thread.
        unsafe { param._internal_set_normalized_value(value) };
    };
    // G major, whose notes are G A B C D E F#.
    set(own.key.as_ptr(), own.key.preview_normalized(crate::params::KeyNote::G));
    set(own.scale.as_ptr(), own.scale.preview_normalized(crate::params::ScaleKind::Major));
    assert_eq!(own.scale_notes(), 0b1010_1101_0101);
    let notes = || params.settings(120.0).layers[0].autotune.1.scale.notes;
    let major = notes();
    let key = window.centre_of("F#");
    window.click(key);
    // The seventh of the key.
    assert_eq!(notes(), major & !(1 << 11));
    let other = window.centre_of("F");
    window.click(other);
    assert_eq!(notes(), major & !(1 << 11), "not in the scale anyway");
    window.click(key);
    assert_eq!(notes(), major);
}

#[test]
fn a_gate_is_set_on_the_level_it_hears() {
    let mut window = Window::with_host();
    window.select(Stage::Gate);
    let params = window.editor.params.clone();
    let gate = &params.layers[0].gate;
    let point = |window: &Window, name: &str| {
        let targets = window.editor.notes.targets.borrow();
        targets.iter().find(|target| target.name == name).unwrap().rect.center()
    };
    let (opens, closes) = (point(&window, "Opens at"), point(&window, "Closes at"));
    assert_eq!(opens.x, closes.x);
    window.drag(closes, closes - vec2(40.0, 0.0));
    let close = gate.close.value();
    assert!(close > 4.0 && gate.threshold.value() == -50.0, "{close}");
    window.drag(opens, opens + vec2(40.0, 0.0));
    assert!((gate.threshold.value() + 50.0 - close).abs() < 1.0, "as far the other way");
    // Both at once, for the closing level is counted from the other.
    assert_eq!(gate.close.value(), close);
}

#[test]
fn a_speaker_file_is_chosen_from_the_list() {
    let temporary = crate::library::tests::Folder::new("picker");
    let folder = &temporary.0;
    std::fs::create_dir_all(folder.join("More")).unwrap();
    std::fs::write(folder.join("Speaker.WAV"), b"no sound").unwrap();
    std::fs::write(folder.join("notes.txt"), b"").unwrap();
    let mut window = Window::new();
    window.select(Stage::Cabinet);
    window.editor.picker = Picker::starting_in(folder.join("More"));
    let button = window.centre_of("Speaker 1: no file");
    window.click(button);
    assert!(window.editor.picker.is_open());
    let up = window.centre_of("Up");
    window.click(up);
    let texts = window.texts();
    assert!(!texts.iter().any(|(text, _)| text == "notes.txt"));
    let more = window.centre_of("More/");
    window.click(more);
    let up = window.centre_of("Up");
    window.click(up);
    let file = window.centre_of("Speaker.WAV");
    window.click(file);
    let slot = window.editor.params.layers[0].cabinet.responses[0].file.clone();
    assert_eq!(slot.path(), folder.join("Speaker.WAV").to_str().unwrap());

    // Once it plays, or here fails to, the window says so.
    slot.renew(48_000.0);
    slot.load();
    let told = |window: &mut Window, part: &str| {
        window.texts().iter().any(|(text, _)| text.contains(part))
    };
    assert!(told(&mut window, "not a WAV file"));
    let done = window.centre_of("Done");
    window.click(done);
    assert!(!window.editor.picker.is_open() && told(&mut window, "not a WAV file"));
    window.click(button);
    let none = window.centre_of("No file");
    window.click(none);
    assert_eq!(slot.path(), "");
    // The files are no parameters, but the host has to save them and gets a step to undo for each.
    let requests = window.requests();
    assert!(requests.iter().all(|(_, name, _)| name == "Chain Edits"), "{requests:?}");
    assert_eq!(requests.iter().filter(|(action, ..)| *action == "set").count(), 2);
}

#[test]
fn files_are_searched_and_kept_as_favourites() {
    let temporary = crate::library::tests::Folder::new("file search");
    let folder = &temporary.0;
    std::fs::create_dir_all(folder.join("British/Loud")).unwrap();
    for name in ["Here.nam", "British/Loud/Plexi.nam", "British/Vox.nam"] {
        std::fs::write(folder.join(name), b"no capture").unwrap();
    }
    let mut window = Window::new();
    window.select(Stage::Amp);
    window.editor.picker = Picker::starting_in(folder.clone());
    let button = window.centre_of("Capture: no file");
    window.click(button);
    let is_shown =
        |window: &mut Window, name: &str| window.texts().iter().any(|(text, _)| text == name);
    assert!(is_shown(&mut window, "Here.nam") && is_shown(&mut window, "British/"));
    let search = window.centre_of("Search");
    window.click(search);
    window.frame(vec![Event::Text("brit PLEX".to_owned())]);
    // As many frames as a slow disk needs.
    for _ in 0..200 {
        window.frame(vec![]);
    }
    assert!(!is_shown(&mut window, "Here.nam") && !is_shown(&mut window, "Vox.nam, British"));
    let (_, plexi) = window
        .texts()
        .into_iter()
        .find(|(text, _)| text == "Plexi.nam, British/Loud")
        .expect("the file isn't found");
    window.click(pos2(plexi.left() - 19.0, plexi.center().y));
    let slot = window.editor.params.layers[0].amp.capture.file.clone();
    assert_eq!(slot.path(), "", "the star chose the file");
    window.click(plexi.center());
    assert!(slot.path().ends_with("Plexi.nam"));

    // Opened again, nothing is searched, and the favourite is there.
    let done = window.centre_of("Done");
    window.click(done);
    slot.choose("");
    let button = window.centre_of("Capture: no file");
    window.click(button);
    assert!(is_shown(&mut window, "Here.nam") && is_shown(&mut window, "British/"));
    let favourites = window.centre_of("Favourites");
    window.click(favourites);
    assert!(is_shown(&mut window, "Plexi.nam, Loud") && !is_shown(&mut window, "Here.nam"));
    // The folder for amps is there after the first click.
    assert!(!folder.join("Amps").exists());
    let own = window.centre_of("My files");
    window.click(own);
    assert!(folder.join("Amps").is_dir());
    assert!(is_shown(&mut window, "No folders or .nam files here."));
    // Files for something else aren't offered.
    let done = window.centre_of("Done");
    window.click(done);
    window.select(Stage::Cabinet);
    let button = window.centre_of("Speaker 1: no file");
    window.click(button);
    let favourites = window.centre_of("Favourites");
    window.click(favourites);
    assert!(!is_shown(&mut window, "Plexi.nam, Loud"));
}

/// Draws the list of files into `target/window`, with a search and with favourites.
#[test]
#[ignore = "writes files"]
fn draw_files() {
    let target = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/window");
    std::fs::create_dir_all(&target).unwrap();
    let temporary = crate::library::tests::Folder::new("draw files");
    let folder = &temporary.0;
    for amp in ["British 800", "American Twin", "A folder with a name that is far too long"] {
        std::fs::create_dir_all(folder.join(amp).join("Close microphone")).unwrap();
        for gain in 1..8 {
            let name = format!("{amp}/Close microphone/{amp} gain {gain}.nam");
            std::fs::write(folder.join(name), b"").unwrap();
        }
    }
    std::fs::write(folder.join("My amp.nam"), b"").unwrap();
    let mut window = Window::new();
    window.select(Stage::Amp);
    window.editor.picker = Picker::starting_in(folder.clone());
    let button = window.centre_of("Capture: no file");
    window.click(button);
    let save = |window: &mut Window, name: &str| {
        let output = window.frame(vec![Event::PointerMoved(Pos2::ZERO)]);
        let shapes = window.context.tessellate(output.shapes, output.pixels_per_point);
        let size = [WINDOW_SIZE.width as usize, WINDOW_SIZE.height as usize];
        std::fs::write(target.join(name), window.canvas.paint(size, &shapes)).unwrap();
    };
    save(&mut window, "files.ppm");
    let search = window.centre_of("Search");
    window.click(search);
    window.frame(vec![Event::Text("gain".to_owned())]);
    for _ in 0..50 {
        window.frame(vec![]);
    }
    let texts = window.texts();
    let (_, first) = texts.iter().find(|(text, _)| text.contains("gain 3")).unwrap();
    window.click(pos2(first.left() - 19.0, first.center().y));
    save(&mut window, "files search.ppm");
}

#[test]
fn connecting_a_source_takes_clicks_and_drags_on_knobs() {
    let mut window = Window::with_host();
    window.select(Stage::Compressor);
    let knob = window.on_card("Threshold") - vec2(0.0, 35.0);
    window.show(Page::Motion);
    let buttons: Vec<Rect> = window
        .texts()
        .into_iter()
        .filter(|(text, _)| text == "Connect")
        .map(|(_, rect)| rect)
        .collect();
    // Two waves, two of the playing, the macros and the pitch.
    assert_eq!(buttons.len(), 6);
    window.click(buttons[0].center());
    window.frame(vec![]);
    assert_eq!(window.editor.page, Page::Chain);
    assert_eq!(window.editor.notes.connecting.get(), Some(Source::Lfo1));
    let params = window.editor.params.clone();
    let set = params.layers[0].compressor.threshold.value();
    let link = Link::First(Stage::Compressor);
    let pull = |window: &Window, id: &str| moves(window, &link, id).pull(Source::Lfo1);

    window.click(knob);
    assert_eq!(pull(&window, "cp_th"), Some(0.5));
    window.drag(knob, knob + vec2(0.0, 30.0));
    let less = pull(&window, "cp_th").unwrap();
    assert!(less < 0.5, "dragged down to {less}");
    window.click(knob);
    assert_eq!(pull(&window, "cp_th"), None);
    let on = params.layers[0].compressor.on.value();
    let name = window.on_card("Compressor");
    window.click(name);
    assert_eq!(pull(&window, "cp_on"), Some(0.5));
    assert_eq!(params.layers[0].compressor.on.value(), on, "the switch itself stays");
    assert_eq!(params.layers[0].compressor.threshold.value(), set, "the knob itself stays");

    let done = window.centre_of("Done");
    window.click(done);
    assert_eq!(window.editor.notes.connecting.get(), None);
    window.click(name);
    assert_ne!(params.layers[0].compressor.on.value(), on);
}

#[test]
fn turning_to_another_page_ends_connecting() {
    let mut window = Window::new();
    window.show(Page::Motion);
    let third = window.centre_of("3");
    window.click(third);
    window.frame(vec![]);
    assert_eq!(window.editor.notes.connecting.get(), Some(Source::Macro3));
    window.show_levels();
    window.frame(vec![]);
    assert_eq!(window.editor.notes.connecting.get(), None);
}

#[test]
fn the_motion_page_shows_where_sources_are_that_move_nothing() {
    let mut window = Window::new();
    window.show(Page::Motion);
    window.frame(vec![]);
    let params = window.editor.params.clone();
    let mut chain = crate::dsp::chain::Chain::new(48_000.0);
    params.attach(chain.publisher(48_000.0));
    let mut settings = params.settings(120.0);
    // A quarter of the LFO's second, at the top of its wave.
    let mut play = |settings: &crate::dsp::chain::Settings| {
        let (mut left, mut right) = (vec![0.5; 12_000], vec![0.5; 12_000]);
        chain.process(settings, &mut left, &mut right, None)
    };
    assert!(play(&settings).sources.is_none());
    settings.watched = window.editor.meters.watched();
    assert_eq!(settings.watched, Some(0));
    window.editor.meters.raise(&play(&settings));
    assert!(window.editor.meters.source(Source::Lfo1) > 0.95);
    assert!(window.editor.meters.source(Source::Envelope) > 0.5);
    window.show(Page::Chain);
    window.frame(vec![]);
    assert_eq!(window.editor.meters.source(Source::Lfo1), 0.0);
}
