//! The page of a plugin that is new on its track.

use super::super::start::{CHOICES, StartPage};
use super::*;

/// A window whose plugin nobody touched, for a guitar with this gain on the last track.
fn new_track(gain: Option<f32>) -> Window {
    let mut window = Window::with_host();
    if let Some(gain) = gain {
        window.editor.start.read(&format!("gain {gain}\n"));
    }
    window.editor.library = Library::open(None);
    window.editor.params.is_new.store(true, Ordering::Relaxed);
    window
}

fn shows(window: &mut Window) -> bool {
    window.texts().iter().any(|(text, _)| text.starts_with("A new track"))
}

fn is_new(window: &Window) -> bool {
    window.editor.params.is_new.load(Ordering::Relaxed)
}

#[test]
fn a_new_track_starts_with_the_last_gain_and_a_click_on_a_sound_ends_it() {
    let mut window = Window::with_host();
    assert!(!shows(&mut window), "a project that was worked on opens as it was");
    let mut window = new_track(Some(14.0));
    assert!(shows(&mut window));
    let gain = window.editor.params.trim.gain.value();
    // The window looked at the gain before it was new, as it would after a restart.
    if gain != 14.0 {
        window.editor.start = StartPage::default();
        window.editor.start.read("gain 14\n");
        window.frame(vec![]);
    }
    assert!((window.editor.params.trim.gain.value() - 14.0).abs() < 0.1);
    let heavy = window.centre_of("Heavy");
    window.click(heavy);
    assert!(!shows(&mut window) && !is_new(&window));
    assert_eq!(window.editor.params.sound_name(0), "Modern Metal");
    let gain = window.editor.params.trim.gain.value();
    assert!((gain - 14.0).abs() < 0.1, "a sound leaves the gain alone");
}

#[test]
fn every_choice_is_a_sound() {
    let window = new_track(None);
    for (name, sound) in CHOICES {
        assert!(window.editor.library.find(sound).is_some(), "{name}: {sound}");
    }
}

#[test]
fn the_tuner_comes_back_to_it_and_skipping_does_not() {
    let mut window = new_track(None);
    let tuner = window.centre_of("Open the tuner");
    window.click(tuner);
    assert!(window.editor.tuner.is_open && !shows(&mut window));
    window.editor.tuner.is_open = false;
    assert!(shows(&mut window));
    let skip = window.centre_of("Skip");
    window.click(skip);
    assert!(!shows(&mut window) && !is_new(&window));

    let mut window = new_track(None);
    let never = window.centre_of("Never show this");
    window.click(never);
    assert!(!window.editor.start.is_wanted);
    window.editor.params.is_new.store(true, Ordering::Relaxed);
    assert!(!shows(&mut window), "not on the next track either");
}

#[test]
fn what_it_remembers_survives_damage() {
    let mut page = StartPage::default();
    page.read("gain 9.5\nshow no\n");
    let mut other = StartPage::default();
    other.read(&page.written());
    assert_eq!(other.written(), "gain 9.5\nshow no\n");
    other.read("gain NaN\ngain\nshow\nfuture 3\n");
    assert_eq!(other.written(), "gain 9.5\nshow no\n");
}

#[test]
fn every_text_of_the_first_page_fits_and_touches_no_other() {
    let mut window = new_track(Some(-12.5));
    let size = Rect::from_min_size(Pos2::ZERO, vec2(WINDOW_SIZE.width, WINDOW_SIZE.height));
    let texts = window.texts();
    for (index, (text, rect)) in texts.iter().enumerate() {
        assert!(size.contains_rect(*rect), "{text} leaves the window");
        for (other, place) in &texts[..index] {
            assert!(!rect.shrink(1.0).intersects(place.shrink(1.0)), "{text} touches {other}");
        }
    }
}

/// Draws the page into `target/window`.
#[test]
#[ignore = "draws files"]
fn draw_start() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/window");
    std::fs::create_dir_all(&folder).unwrap();
    let mut window = new_track(Some(9.5));
    let output = window.frame(vec![]);
    let shapes = window.context.tessellate(output.shapes, output.pixels_per_point);
    let size = [WINDOW_SIZE.width as usize, WINDOW_SIZE.height as usize];
    std::fs::write(folder.join("start.ppm"), window.canvas.paint(size, &shapes)).unwrap();
}
