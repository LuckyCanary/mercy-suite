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
        text.parse::<i32>().is_ok() && at.top() > 178.0 && at.top() < 270.0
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
    assert!(shows(&mut window, "No notes"));
}

const STRINGS: [i32; 6] = [40, 45, 50, 55, 59, 64];

/// The frets in the first row of the tab, from the left.
fn first_row(window: &mut Window) -> Vec<(String, Rect)> {
    let is_fret = |(text, at): &(String, Rect)| {
        (text == "?" || text.parse::<i32>().is_ok()) && at.top() > 178.0 && at.top() < 270.0
    };
    let mut frets: Vec<_> = window.texts().into_iter().filter(is_fret).collect();
    frets.sort_by(|a, b| a.1.center().x.total_cmp(&b.1.center().x));
    frets
}

fn note(window: &mut Window, index: usize) -> Pos2 {
    first_row(window)[index].1.center()
}

fn write(window: &mut Window, text: &str) {
    window.frame(vec![Event::Text(text.to_owned())]);
}

/// String and fret of each note.
fn places(window: &Window) -> Vec<(usize, i32)> {
    let phrase = window.editor.meters.tab.phrase().unwrap();
    phrase.sheet(&STRINGS).notes.iter().filter_map(|note| note.place).collect()
}

fn doubt(window: &Window, doubtful: &[usize]) {
    let control = &window.editor.meters.tab;
    let mut phrase = (*control.phrase().unwrap()).clone();
    for (index, note) in phrase.notes.iter_mut().enumerate() {
        note.sure = if doubtful.contains(&index) { 0.2 } else { 1.0 };
    }
    control.change(Arc::new(phrase));
}

#[test]
fn a_note_is_corrected_with_the_keyboard_the_wheel_and_buttons() {
    let mut window = open();
    record(&mut window, 4);
    doubt(&window, &[]);
    let start = places(&window);
    let (string, fret) = start[1];
    let at = note(&mut window, 1);
    window.click(at);
    assert!(shows(&mut window, "Delete") && !shows(&mut window, "Undo"));
    assert_eq!(places(&window), start, "a click alone changes nothing");
    assert_tidy(&mut window);

    // Two digits are one fret, and one step to undo.
    write(&mut window, "1");
    write(&mut window, "2");
    assert_eq!(places(&window)[1], (string, 12));
    let undo = window.centre_of("Undo");
    window.click(undo);
    assert_eq!(places(&window), start);
    let redo = window.centre_of("Redo");
    window.click(redo);
    assert_eq!(places(&window)[1], (string, 12));
    window.frame(vec![]);
    window.click(undo);
    assert_eq!(places(&window), start);

    window.time += 2.0;
    let higher = window.centre_of("+");
    window.click(higher);
    assert_eq!(places(&window)[1], (string, fret + 1));
    let turn = |y: f32| Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, y),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        modifiers: Modifiers::default(),
    };
    window.frame(vec![Event::PointerMoved(at)]);
    window.frame(vec![turn(-1.0)]);
    assert_eq!(places(&window)[1], (string, fret));
    assert!(places(&window).iter().zip(&start).all(|(now, then)| now == then));

    // The same pitch on another string.
    window.click(at);
    window.frame(vec![]);
    window.press(Key::ArrowDown);
    assert_eq!(places(&window)[1], (string - 1, fret + 5));
    let count = start.len();
    window.press(Key::Delete);
    assert_eq!(places(&window).len(), count - 1);
    assert!(!shows(&mut window, "Delete"), "no other is chosen by itself");
    window.click(undo);
    assert_eq!(places(&window).len(), count);

    // Another recording can't be undone into this one.
    doubt(&window, &[]);
    assert!(!shows(&mut window, "Undo"));
}

#[test]
fn the_tab_moves_to_the_chosen_part_of_the_neck() {
    let mut window = open();
    let choose = |window: &mut Window, from: &str, to: &str| {
        let button = window.centre_of(from);
        window.click(button);
        let entry = window.centre_of(to);
        window.click(entry);
        window.frame(vec![]);
    };
    // The fret in the middle of the notes, open strings left out.
    let middle = |window: &Window| {
        let frets: Vec<i32> = places(window).into_iter().map(|x| x.1).filter(|x| *x > 0).collect();
        frets.iter().sum::<i32>() as f32 / frets.len() as f32
    };
    choose(&mut window, "Automatic", "Around fret 12");
    record(&mut window, 2);
    let high = middle(&window);
    assert!(high > 9.0, "a new recording: {high}");
    assert_tidy(&mut window);
    choose(&mut window, "Around fret 12", "Low, around fret 2");
    assert!(middle(&window) < 4.0 && !shows(&mut window, "Undo"));
    assert_tidy(&mut window);

    // A note put on another string goes along, and comes back with Undo.
    let at = note(&mut window, 4);
    window.click(at);
    window.press(Key::ArrowDown);
    let corrected = places(&window);
    choose(&mut window, "Low, around fret 2", "Around fret 12");
    assert_eq!(middle(&window), high);
    let undo = window.centre_of("Undo");
    window.click(undo);
    assert_eq!(places(&window), corrected);
    window.frame(vec![]);
    assert!(shows(&mut window, "Low, around fret 2"), "the button goes by the tab");
}

#[test]
fn a_new_recording_asks_before_it_drops_corrections() {
    let mut window = open();
    record(&mut window, 2);
    let first = note(&mut window, 0);
    window.click(first);
    write(&mut window, "3");
    let again = window.centre_of("Record again");
    window.click(again);
    assert!(shows(&mut window, "Drop your corrections?"));
    assert!(window.editor.meters.tab.phrase().is_some());
}

#[test]
fn a_click_on_an_empty_place_adds_a_note_there() {
    let mut window = open();
    record(&mut window, 4);
    let start = places(&window).len();
    let (first, second) = (note(&mut window, 0), note(&mut window, 1));
    // Between two eighths, on the highest string.
    let top = window.editor.meters.tab.phrase().unwrap().sheet(&STRINGS).notes[0].place.unwrap().0;
    let up = 13.0 * (5 - top) as f32;
    let at = pos2(0.5 * (first.x + second.x), first.y - up);
    window.frame(vec![Event::PointerMoved(at)]);
    window.click(at);
    assert_eq!(places(&window).len(), start + 1);
    let phrase = window.editor.meters.tab.phrase().unwrap();
    let sheet = phrase.sheet(&STRINGS);
    let added = sheet.notes[1];
    assert_eq!((added.from - sheet.notes[0].from, added.place.unwrap().0), (210, 5));
    // It is chosen, so its fret can be typed at once.
    write(&mut window, "7");
    assert_eq!(places(&window)[1], (5, 7));
    assert_tidy(&mut window);
    // A second click there takes the note.
    window.click(at);
    assert_eq!(places(&window).len(), start + 1);
}

#[test]
fn doubtful_notes_are_counted_and_gone_through() {
    let mut window = open();
    record(&mut window, 6);
    doubt(&window, &[2, 30, 40]);
    let red = |window: &mut Window| {
        let shapes = window.frame(vec![]).shapes;
        let is_red = |shape: &&egui::epaint::ClippedShape| match &shape.shape {
            Shape::Text(text) => {
                text.fallback_color == theme::WARNING && text.galley.text().parse::<i32>().is_ok()
            }
            _ => false,
        };
        shapes.iter().filter(is_red).count()
    };
    assert_eq!(red(&mut window), 3);
    let next = window.centre_of("Next of 3 doubtful");
    window.click(next);
    assert!(shows(&mut window, "It is right"));
    assert_tidy(&mut window);
    // In the smallest and the largest window.
    for zoom in [0.75, 2.0, 1.0] {
        window.context.set_zoom_factor(zoom);
        window.frame(vec![]);
        assert_tidy(&mut window);
    }
    window.click(next);
    window.click(next);
    window.click(next);
    // Around to the first, which was played like that.
    let right = window.centre_of("It is right");
    window.click(right);
    assert!(shows(&mut window, "Next of 2 doubtful"));
    window.click(right);
    let at = note(&mut window, 0);
    window.click(at);
    window.click(next);
    window.frame(vec![]);
    window.click(right);
    assert!(!shows(&mut window, "Next of") && red(&mut window) == 0);
}

#[test]
fn the_recording_is_heard_from_a_place_in_the_tab() {
    let mut window = open();
    record(&mut window, 6);
    let control = |window: &Window| window.editor.meters.clone();
    let meters = control(&window);
    let hear = window.centre_of("Hear it");
    window.click(hear);
    assert!(meters.tab.place().unwrap() < 1.0);
    let (mut left, mut right) = (vec![9.0; 24_000], vec![9.0; 24_000]);
    let before = meters.tab.place().unwrap();
    meters.tab.play_into(RATE, &mut left, &mut right);
    assert!((meters.tab.place().unwrap() - before - 0.5).abs() < 0.01);
    let peak = left.iter().fold(0.0f32, |peak, x| peak.max(x.abs()));
    assert!(left == right && (0.05..0.6).contains(&peak), "the guitar makes way: {peak}");
    let stop = window.centre_of("Stop");
    window.click(stop);
    meters.tab.play_into(RATE, &mut left, &mut right);
    assert!(meters.tab.place().is_none() && left[23_999] == 0.0);
    left.fill(9.0);
    meters.tab.play_into(RATE, &mut left, &mut right);
    assert_eq!(left[0], 9.0, "the guitar is back");

    // Above the third bar: four seconds in, and the half beat before the first one.
    let numbers = window.texts();
    let third =
        numbers.iter().find(|(text, at)| text == "3" && at.top() < 178.0 && at.top() > 140.0);
    let third = third.unwrap().1.center();
    window.click(third);
    let place = meters.tab.place().unwrap();
    assert!((place - 4.2).abs() < 0.1, "{place}");
    assert_tidy(&mut window);
    // It stops with the page.
    let chain = window.centre_of("Chain");
    window.click(chain);
    window.frame(vec![]);
    meters.tab.play_into(RATE, &mut left, &mut right);
    assert!(meters.tab.place().is_none());
}

#[test]
fn a_take_is_kept_as_clips_but_for_those_left_out() {
    let folder = std::env::temp_dir().join(format!("mercy test clips {}", std::process::id()));
    let mut window = open();
    window.editor.tab.sheet.folder = Some(folder.clone());
    record(&mut window, 20);
    doubt(&window, &[3]);
    let keep = window.centre_of("Keep as test clip");
    window.click(keep);
    let offer = window.texts().into_iter().find(|(text, _)| text.contains("clips, cut at"));
    let offer = offer.unwrap().0;
    assert!(offer.ends_with("1 note is still doubtful."), "{offer}");
    let count: usize = offer.split(' ').next().unwrap().parse().unwrap();
    assert!(count >= 2);
    assert_tidy(&mut window);
    // Leaves out the first, which has the first note.
    let start = places(&window);
    let first = note(&mut window, 0);
    window.click(first);
    assert_eq!(places(&window), start, "clicks change no notes now");
    let save = match count - 1 {
        1 => "Save 1 clip".to_owned(),
        left => format!("Save {left} clips"),
    };
    let save = window.centre_of(&save);
    window.click(save);
    assert!(shows(&mut window, "Saved") && shows(&mut window, "Show test clips"));
    let files = std::fs::read_dir(&folder).unwrap().count();
    assert_eq!(files, 2 * (count - 1), "a sound and a text each");
    // A correction makes it worth keeping again.
    window.click(first);
    write(&mut window, "9");
    assert!(shows(&mut window, "Keep as test clip"));
    std::fs::remove_dir_all(folder).unwrap();
}

/// Draws the page into `target/window`.
#[test]
#[ignore = "draws files"]
fn draw_tab_page() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/window");
    std::fs::create_dir_all(&folder).unwrap();
    let mut window = open();
    record(&mut window, 24);
    doubt(&window, &[5, 20, 21]);
    let draw = |window: &mut Window, name: &str| {
        window.frame(vec![Event::PointerMoved(Pos2::ZERO)]);
        let output = window.frame(vec![]);
        let shapes = window.context.tessellate(output.shapes, output.pixels_per_point);
        let size = [WINDOW_SIZE.width as usize, WINDOW_SIZE.height as usize];
        std::fs::write(folder.join(name), window.canvas.paint(size, &shapes)).unwrap();
    };
    let next = window.centre_of("Next of 3 doubtful");
    window.click(next);
    let higher = window.centre_of("+");
    window.click(higher);
    window.click(next);
    draw(&mut window, "tab-page.ppm");
    let keep = window.centre_of("Keep as test clip");
    window.click(keep);
    let first = note(&mut window, 0);
    window.click(first);
    draw(&mut window, "tab-clips.ppm");
}
