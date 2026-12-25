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
    assert!(!shows(&mut window, "Show file") && !shows(&mut window, "Tab"));

    let jam = std::env::temp_dir().join("no such jam.wav");
    let meter = Some(Meter { tempo: 98.6, count: 3, unit: 4 });
    let text = "Saved the last 120 s: Jam 99 BPM 1.wav".to_owned();
    control.show(News { text: text.clone(), file: Some(jam), jam: Some(meter) });
    let texts = window.texts();
    assert!(texts.iter().any(|(shown, _)| *shown == text), "it isn't cut short");
    let names = ["Show file", "Tab"];
    let buttons: Vec<Rect> =
        texts.iter().filter(|(text, _)| names.contains(&text.as_str())).map(|(_, r)| *r).collect();
    assert_eq!(buttons.len(), 2);
    for (text, place) in &texts {
        assert!(buttons.iter().all(|b| b == place || !b.intersects(*place)), "one touches {text}");
    }
    let tab = window.centre_of("Tab");
    window.click(tab);
    let started = std::time::Instant::now();
    while !control.news().is_some_and(|news| news.text.starts_with("Can't read the jam")) {
        assert!(started.elapsed().as_secs() < 20, "{:?}", control.news());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(shows(&mut window, "Show file") && !shows(&mut window, "Tab"));
}
