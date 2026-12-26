//! The page that records tab.

use super::*;
use crate::takes::tabber::{Stage as Doing, Tabber};

const RATE: f32 = 48_000.0;

fn shows(window: &mut Window, start: &str) -> bool {
    window.texts().iter().any(|(text, _)| text.starts_with(start))
}

fn open() -> Window {
    let mut window = Window::with_host();
    window.editor.meters.tab.use_rate(RATE);
    let tab = window.centre_of("Tab");
    window.click(tab);
    window.frame(vec![]);
    assert!(window.editor.tab.is_open);
    window
}

fn hear(window: &Window, tabber: &mut Tabber, sound: &[f32]) {
    let control = &window.editor.meters.tab;
    for block in sound.chunks(480) {
        if tabber.hear(control, None, block, block).has_ended {
            control.find(0.0);
        }
    }
}

/// Clicks Record, plays the pentatonic for a few bars at 120 bpm, and clicks Stop.
fn record(window: &mut Window, bars: usize) {
    let mut tabber = Tabber::default();
    let button = window.centre_of("Record");
    window.click(button);
    while window.editor.meters.tab.stage() != Doing::Playing {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    hear(window, &mut tabber, &[0.0; 48_000]);
    assert!(shows(window, "Get ready"));
    hear(window, &mut tabber, &[0.0; 48_000]);
    let mut sound = Vec::new();
    for pitch in [45, 48, 50, 52, 55, 57, 60, 57, 55, 52, 50, 48].iter().cycle().take(8 * bars) {
        let hz = 440.0 * ((*pitch as f32 - 69.0) / 12.0).exp2();
        sound.extend((0..12_000).map(|i| {
            let t = i as f32 / RATE;
            let wave = |h: f32| (std::f32::consts::TAU * (h * hz * t).fract()).sin() / h;
            0.2 * (-4.0 * t).exp() * (wave(1.0) + wave(2.0) + wave(3.0))
        }));
    }
    hear(window, &mut tabber, &sound);
    assert!(shows(window, "Playing, bar"));
    window.click(button);
    hear(window, &mut tabber, &[0.0; 480]);
}

fn assert_tidy(window: &mut Window) {
    let bounds = Rect::from_min_size(Pos2::ZERO, vec2(WINDOW_SIZE.width, WINDOW_SIZE.height));
    let texts = window.texts();
    for (index, (text, rect)) in texts.iter().enumerate() {
        assert!(bounds.contains_rect(*rect), "{text} leaves the window");
        for (other, place) in &texts[..index] {
            assert!(!rect.shrink(1.5).intersects(place.shrink(1.5)), "{text} touches {other}");
        }
    }
}

#[test]
fn a_riff_becomes_a_tab_on_the_page() {
    let mut window = open();
    assert!(shows(&mut window, "Click Record") && !shows(&mut window, "Open in Guitar Pro"));
    assert_tidy(&mut window);
    record(&mut window, 6);
    assert!(shows(&mut window, "48 notes, 6 bars") && shows(&mut window, "Open in Guitar Pro"));
    assert!(shows(&mut window, "Record again"));
    assert_tidy(&mut window);

    // Another tuning writes the same notes elsewhere, and goes for the tuner, too.
    let tuning = window.centre_of("Standard");
    window.click(tuning);
    let bass = window.centre_of("Bass, five strings");
    window.click(bass);
    window.frame(vec![]);
    assert_eq!(window.editor.tuner.strings().len(), 5);
    assert!(shows(&mut window, "48 notes, 6 bars"));

    let chain = window.centre_of("Chain");
    window.click(chain);
    assert!(!window.editor.tab.is_open);
}

/// The frets of every bar stand at the same places in it.
#[test]
fn frets_stand_where_their_beat_is_in_every_bar() {
    let mut window = open();
    record(&mut window, 4);
    let is_fret = |(text, at): &(String, Rect)| {
        text.parse::<i32>().is_ok() && at.top() > 173.0 && at.top() < 265.0
    };
    let mut places: Vec<f32> =
        window.texts().iter().filter(|x| is_fret(x)).map(|(_, at)| at.center().x).collect();
    places.sort_by(f32::total_cmp);
    assert_eq!(places.len(), 32, "{places:?}");
    let bar = (places[31] - places[7]) / 3.0;
    for (index, place) in places.iter().enumerate() {
        let expected = places[index % 8] + (index / 8) as f32 * bar;
        assert!((place - expected).abs() < 1.5, "{index}: {place} instead of {expected}");
    }
}

#[test]
fn a_recording_without_notes_says_so() {
    let mut window = open();
    let mut tabber = Tabber::default();
    let button = window.centre_of("Record");
    window.click(button);
    while window.editor.meters.tab.stage() != Doing::Playing {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    hear(&window, &mut tabber, &[0.0; 4_800]);
    window.click(button);
    hear(&window, &mut tabber, &[0.0; 4_800]);
    assert!(shows(&mut window, "No single notes"));
}

/// Draws the page into `target/window`.
#[test]
#[ignore = "draws files"]
fn draw_tab_page() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/window");
    std::fs::create_dir_all(&folder).unwrap();
    let mut window = open();
    record(&mut window, 10);
    window.frame(vec![Event::PointerMoved(Pos2::ZERO)]);
    let output = window.frame(vec![]);
    let shapes = window.context.tessellate(output.shapes, output.pixels_per_point);
    let size = [WINDOW_SIZE.width as usize, WINDOW_SIZE.height as usize];
    std::fs::write(folder.join("tab-page.ppm"), window.canvas.paint(size, &shapes)).unwrap();
}
