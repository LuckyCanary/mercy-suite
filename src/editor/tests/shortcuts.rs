//! The strip that leads to the core settings.

use super::*;
use crate::mix::{Track, Tracks};

/// A shortcut by its name, or that name with a plus.
fn shortcut(window: &mut Window, name: &str) -> Rect {
    let top = MARGIN + HEADER_HEIGHT + LAYERS_HEIGHT;
    let strip = Rect::from_min_size(
        pos2(MARGIN, top),
        vec2(ROW_WIDTH, STRIPS_HEIGHT + GAP - LAYERS_HEIGHT),
    );
    let texts = window.texts();
    let found = texts
        .iter()
        .find(|(text, at)| text.trim_start_matches("+ ") == name && strip.contains_rect(*at));
    found.unwrap_or_else(|| panic!("no shortcut {name}")).1
}

fn go(window: &mut Window, name: &str) {
    let place = shortcut(window, name).center();
    window.click(place);
    window.frame(vec![]);
}

#[test]
fn one_click_leads_to_the_knobs_from_every_page() {
    let mut window = Window::with_host();
    window.editor.params.show(0, Stage::Eq, true);
    window.editor.params.show(0, Stage::Reverb, true);
    go(&mut window, "Gain");
    assert!(window.editor.page == Page::Levels);
    go(&mut window, "EQ");
    assert!(window.editor.page == Page::Chain && window.editor.chain.shows(0, Stage::Eq));
    assert!(
        !window.editor.params.layers[0].switch(Stage::Eq).value(),
        "going there changes nothing"
    );
    for cover in 0..4 {
        match cover {
            0 => window.editor.loops = true,
            1 => window.editor.tuner.show(true),
            2 => window.editor.browser.is_open = true,
            _ => window.editor.guide.is_open = true,
        }
        go(&mut window, "Reverb");
        assert!(!window.editor.is_covered(), "{cover}");
        assert!(window.editor.chain.shows(0, Stage::Reverb));
        go(&mut window, "Limiter");
        assert!(window.editor.chain.shows_limiter(0));
    }
}

#[test]
fn a_missing_effect_is_added_where_it_belongs() {
    let mut window = Window::with_host();
    for stage in [Stage::Drive, Stage::Delay] {
        window.editor.params.show(0, stage, true);
    }
    let before = window.chain();
    go(&mut window, "Gate");
    go(&mut window, "Amp");
    let chain = window.chain();
    assert_eq!(chain.len(), before.len() + 2, "{chain:?}");
    let place = |name: &str| chain.iter().position(|tile| tile == name).unwrap();
    assert!(place("Gate") < place("Drive"), "{chain:?}");
    assert!(place("Drive") < place("Amp") && place("Amp") < place("Delay"), "{chain:?}");
    let amp = window.editor.params.layers[0].switch(Stage::Amp).value();
    assert!(amp && window.editor.chain.shows(0, Stage::Amp));
    // Once it is there, another click leaves it alone.
    go(&mut window, "Amp");
    assert_eq!(window.chain(), chain);
}

#[test]
fn a_second_click_goes_to_the_next_of_the_same_kind() {
    let mut window = Window::with_host();
    window.editor.params.show(0, Stage::Drive, true);
    window.editor.params.set_copies(0, vec![copy(Stage::Drive, Some(Stage::Drive))]);
    let is_copy = |window: &Window| {
        let link = window.editor.chain.next_of(&window.editor.params, 0, Stage::Drive);
        link.unwrap().is_copy()
    };
    go(&mut window, "Gain");
    go(&mut window, "Drive");
    assert!(!is_copy(&window));
    go(&mut window, "Drive");
    assert!(is_copy(&window));
    go(&mut window, "Gain");
    go(&mut window, "Drive");
    assert!(is_copy(&window), "back to where it was");
    go(&mut window, "Drive");
    assert!(!is_copy(&window));
}

#[test]
fn a_light_switches_without_leaving_the_page() {
    let mut window = Window::with_host();
    window.editor.params.show(0, Stage::Gate, true);
    go(&mut window, "Gain");
    let before = window.editor.params.layers[0].switch(Stage::Gate).value();
    let name = shortcut(&mut window, "Gate");
    let width = (ROW_WIDTH - 72.0) / 13.0;
    let light = pos2(MARGIN + width + 6.0 + 13.0, name.center().y);
    window.click(light);
    assert_eq!(window.editor.params.layers[0].switch(Stage::Gate).value(), !before);
    assert!(window.editor.page == Page::Levels);
    // On the chain the light of the card goes on working beside it.
    go(&mut window, "Gate");
    let card = window.on_card("Gate");
    window.click(card);
    assert_eq!(window.editor.params.layers[0].switch(Stage::Gate).value(), before);
}

#[test]
fn the_tracks_can_be_mixed_here_and_the_project_knows() {
    let mut window = Window::with_host();
    let list: &'static Tracks = Box::leak(Box::default());
    let tracks = ["Drums", "Rhythm guitar"].map(|name| {
        let track = Arc::new(Track::default());
        track.tell_name(name);
        list.join(&track);
        track
    });
    window.editor.tracks = MixTable::new(tracks[1].clone(), list);
    go(&mut window, "Tracks");
    let bounds = Rect::from_min_size(Pos2::ZERO, vec2(WINDOW_SIZE.width, WINDOW_SIZE.height));
    let texts = window.texts();
    for (index, (text, rect)) in texts.iter().enumerate() {
        assert!(bounds.contains_rect(*rect), "{text} leaves the window");
        for (other, place) in &texts[..index] {
            assert!(!rect.shrink(1.0).intersects(place.shrink(1.0)), "{text} touches {other}");
        }
    }
    let edits = window.editor.params.edits.value();
    let level = texts.iter().rfind(|(text, _)| text == "+0.0 dB").expect("a level").1.center();
    window.drag(level, level + vec2(60.0, 0.0));
    assert!(tracks.iter().any(|track| track.level_db() > 1.0));
    assert_ne!(window.editor.params.edits.value(), edits);
    let chain = window.centre_of("Chain");
    window.click(chain);
    assert!(!window.editor.shows_tracks);
}

/// Draws the strip with the tracks into `target/window`.
#[test]
#[ignore = "draws files"]
fn draw_shortcuts() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/window");
    std::fs::create_dir_all(&folder).unwrap();
    let mut window = Window::with_host();
    for stage in [Stage::Gate, Stage::Drive, Stage::Amp, Stage::Cabinet, Stage::Reverb] {
        window.editor.params.show(0, stage, true);
    }
    let list: &'static Tracks = Box::leak(Box::default());
    let tracks = ["Drums", "Rhythm guitar", "Lead"].map(|name| {
        let track = Arc::new(Track::default());
        track.tell_name(name);
        list.join(&track);
        track
    });
    window.editor.tracks = MixTable::new(tracks[1].clone(), list);
    for name in ["Amp", "Tracks"] {
        go(&mut window, name);
        window.frame(vec![Event::PointerMoved(Pos2::ZERO)]);
        let output = window.frame(vec![]);
        let shapes = window.context.tessellate(output.shapes, output.pixels_per_point);
        let size = [WINDOW_SIZE.width as usize, WINDOW_SIZE.height as usize];
        let image = window.canvas.paint(size, &shapes);
        std::fs::write(folder.join(format!("shortcut-{name}.ppm")), image).unwrap();
    }
}
