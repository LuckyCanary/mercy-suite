//! The timing on the tuner's page.

use super::super::timing::TimingPage;
use super::*;
use crate::dsp::timing::{Pick, Picks};

/// Eighths at 120 bpm, each so many milliseconds late.
fn play(window: &Window, late: impl Iterator<Item = f32>) {
    let mut picks = Picks::default();
    for (index, late) in late.enumerate() {
        picks.add(Pick { beat: index as f64 / 2.0 + f64::from(late) / 500.0, beat_ms: 500.0 });
    }
    window.editor.meters.timing.show(picks);
}

fn open() -> Window {
    let mut window = Window::with_host();
    let tuner = window.centre_of("Tuner");
    window.click(tuner);
    let timing = window.centre_of("Timing");
    assert!(window.editor.meters.is_silenced());
    window.click(timing);
    window
}

fn shows(window: &mut Window, start: &str) -> bool {
    window.texts().iter().any(|(text, _)| text.starts_with(start))
}

#[test]
fn the_timing_is_heard_and_listens_only_while_it_shows() {
    let mut window = open();
    window.frame(vec![]);
    let meters = window.editor.meters.clone();
    assert!(meters.timing.is_wanted() && !meters.is_silenced(), "something to play to");
    let click = || meters.timing.click.load(Ordering::Relaxed);
    let soft = click();
    assert!(soft > 0.0);
    let button = window.centre_of("Click soft");
    window.click(button);
    window.frame(vec![]);
    assert!(click() > soft);
    window.click(button);
    window.frame(vec![]);
    assert_eq!(click(), 0.0);
    window.click(button);
    window.frame(vec![]);
    assert_eq!(click(), soft);
    let back = window.centre_of("Tuning");
    window.click(back);
    window.frame(vec![]);
    assert!(!meters.timing.is_wanted() && meters.is_silenced());
    assert_eq!(click(), 0.0, "it stops with the page");
    window.editor.tuner.show(false);
    window.frame(vec![]);
    assert!(!meters.timing.is_wanted() && !meters.is_silenced());
}

#[test]
fn early_and_late_show_once_zero_is_set() {
    let mut window = open();
    let zero = window.centre_of("Set zero");
    window.click(zero);
    assert_eq!(window.editor.timing.delay_ms, None, "nothing was played");
    play(&window, (0..32).map(|i| 12.0 + (i % 3) as f32));
    assert!(shows(&mut window, "Within") && !shows(&mut window, "On the beat"));
    window.click(zero);
    let delay = window.editor.timing.delay_ms.expect("a delay");
    assert!((delay - 13.0).abs() < 1.1, "{delay}");
    assert!(shows(&mut window, "On the beat"));
    play(&window, (0..32).map(|_| 13.0 - 25.0));
    assert!(shows(&mut window, "25 ms early") && shows(&mut window, "You keep"));
    play(&window, (0..32).map(|i| 13.0 + i as f32));
    assert!(shows(&mut window, "You drag"));
}

#[test]
fn what_the_timing_remembers_survives_damage() {
    let mut page = TimingPage::default();
    page.read("grid 1/16\nclick loud\ndelay 11.5\n");
    let mut other = TimingPage::default();
    other.read(&page.written());
    assert_eq!(other.written(), "grid 1/16\nclick loud\ndelay 11.5\n");
    other.read("delay NaN\ndelay\ndelay 9999\ngrid 1/5\nclick\nclick ?\n");
    assert_eq!(other.written(), "grid 1/16\nclick loud\ndelay 11.5\n");
}

#[test]
fn every_text_of_the_timing_fits_and_touches_no_other() {
    let mut window = open();
    let size = Rect::from_min_size(Pos2::ZERO, vec2(WINDOW_SIZE.width, WINDOW_SIZE.height));
    for is_played in [false, true] {
        if is_played {
            play(&window, (0..32).map(|i| 3.0 * i as f32));
        }
        let texts = window.texts();
        for (index, (text, rect)) in texts.iter().enumerate() {
            assert!(size.contains_rect(*rect), "{text} leaves the window");
            for (other, place) in &texts[..index] {
                assert!(!rect.shrink(0.1).intersects(*place), "{text} touches {other}");
            }
        }
    }
}

/// Draws the page into `target/window`.
#[test]
#[ignore = "draws files"]
fn draw_timing() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/window");
    std::fs::create_dir_all(&folder).unwrap();
    let mut window = open();
    window.editor.timing.delay_ms = Some(12.0);
    play(&window, (0..32).map(|i| 26.0 - i as f32 + 9.0 * (i as f32 * 2.3).sin()));
    window.editor.params.report.drift.store(-22.0, Ordering::Relaxed);
    let output = window.frame(vec![]);
    let shapes = window.context.tessellate(output.shapes, output.pixels_per_point);
    let size = [WINDOW_SIZE.width as usize, WINDOW_SIZE.height as usize];
    std::fs::write(folder.join("timing.ppm"), window.canvas.paint(size, &shapes)).unwrap();
}
