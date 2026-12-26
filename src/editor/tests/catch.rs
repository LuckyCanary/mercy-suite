//! What the bottom line offers after a catch.

use super::*;
use crate::dsp::catch::News;
use crate::takes::jam::Meter;

#[test]
fn a_caught_jam_can_become_a_tab_and_is_easy_to_find() {
    let mut window = Window::with_host();
    let control = window.editor.params.catch.clone();
    let shows =
        |window: &mut Window, name: &str| window.texts().iter().any(|(text, _)| text == name);
    control.show(News { text: "Finding the notes...".to_owned(), ..News::default() });
    assert!(!shows(&mut window, "Show file") && !shows(&mut window, "Make tab"));

    let jam = std::env::temp_dir().join("no such jam.wav");
    let meter = Some(Meter { tempo: 98.6, count: 3, unit: 4 });
    let text = "Saved the last 120 s: Jam 99 BPM 1.wav".to_owned();
    control.show(News { text: text.clone(), file: Some(jam), jam: Some(meter) });
    let texts = window.texts();
    assert!(texts.iter().any(|(shown, _)| *shown == text), "it isn't cut short");
    let names = ["Show file", "Make tab"];
    let buttons: Vec<Rect> =
        texts.iter().filter(|(text, _)| names.contains(&text.as_str())).map(|(_, r)| *r).collect();
    assert_eq!(buttons.len(), 2);
    for (text, place) in &texts {
        assert!(buttons.iter().all(|b| b == place || !b.intersects(*place)), "one touches {text}");
    }
    let tab = window.centre_of("Make tab");
    window.click(tab);
    assert!(window.editor.tab.is_open);
    let started = std::time::Instant::now();
    while !window.editor.meters.tab.message().starts_with("Can't read the sound") {
        assert!(started.elapsed().as_secs() < 20);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    window.frame(vec![]);
    assert!(window.texts().iter().any(|(text, _)| text.starts_with("Can't read the sound")));
}

#[test]
fn the_rec_page_shows_all_there_is_to_choose() {
    let mut window = Window::with_host();
    let rec = window.centre_of("Rec");
    window.click(rec);
    assert!(window.editor.loops);
    let control = window.editor.params.catch.clone();
    let shows = |window: &mut Window, start: &str| {
        window.texts().iter().any(|(text, _)| text.starts_with(start))
    };
    assert!(shows(&mut window, "Nothing saved yet") && !shows(&mut window, "Make tab"));
    for (name, has_effects) in [("Guitar only", false), ("Guitar + effects", true)] {
        let choice = window.centre_of(name);
        window.click(choice);
        assert_eq!(control.has_effects(), has_effects);
    }
    let save = window.centre_of("Save the last 0:00");
    window.click(save);
    let started = std::time::Instant::now();
    while !control.news().is_some_and(|news| news.text.starts_with("There is nothing to catch")) {
        assert!(started.elapsed().as_secs() < 20);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    control.keep(News {
        text: "Saved".to_owned(),
        file: Some(std::env::temp_dir().join("Jam 120 BPM 12.wav")),
        jam: Some(None),
    });
    let bounds = Rect::from_min_size(Pos2::ZERO, vec2(WINDOW_SIZE.width, WINDOW_SIZE.height));
    let texts = window.texts();
    assert!(texts.iter().any(|(text, _)| text == "Last one: Jam 120 BPM 12.wav"));
    assert!(texts.iter().any(|(text, _)| text == "Make tab"));
    for (index, (text, rect)) in texts.iter().enumerate() {
        assert!(bounds.contains_rect(*rect), "{text} leaves the window");
        for (other, place) in &texts[..index] {
            assert!(!rect.shrink(0.5).intersects(place.shrink(0.5)), "{text} touches {other}");
        }
    }
}

/// Draws the page into `target/window`.
#[test]
#[ignore = "draws files"]
fn draw_rec() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/window");
    std::fs::create_dir_all(&folder).unwrap();
    let mut window = Window::with_host();
    let rec = window.centre_of("Rec");
    window.click(rec);
    window.editor.params.catch.keep(News {
        text: "Saved".to_owned(),
        file: Some(std::env::temp_dir().join("Jam 120 BPM 12.wav")),
        jam: Some(None),
    });
    window.frame(vec![Event::PointerMoved(Pos2::ZERO)]);
    let output = window.frame(vec![]);
    let shapes = window.context.tessellate(output.shapes, output.pixels_per_point);
    let size = [WINDOW_SIZE.width as usize, WINDOW_SIZE.height as usize];
    std::fs::write(folder.join("rec.ppm"), window.canvas.paint(size, &shapes)).unwrap();
}
