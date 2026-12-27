//! Mercy Studio: one button that records a guitar video, with OBS for the picture and Reaper for
//! the guitar. Reaper's script `Lesson Video.lua` opens it.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod camera;
mod finish;
mod layout;
mod obs;
mod reaper;
mod scene;
mod session;

use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use eframe::egui::{
    self, Align2, Button, CentralPanel, Color32, DragValue, FontId, Rect, RichText, ScrollArea,
    Sense, Stroke, StrokeKind, TextEdit, TextureHandle, TextureOptions, Ui, Vec2, ViewportBuilder,
    ViewportCommand, pos2, vec2,
};
use serde_json::{Value, json};

use camera::{Camera, Seen};
use finish::{Done, Finish, Words};
use layout::{Layout, Part};
use reaper::{Reaper, Told};
use scene::Wish;
use session::{Phase, Session, State};

const RED: Color32 = Color32::from_rgb(200, 50, 50);
const AMBER: Color32 = Color32::from_rgb(230, 170, 80);

fn main() -> eframe::Result {
    let folder = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default())
        .join("Mercy Suite")
        .join("Studio");
    let _ = std::fs::create_dir_all(&folder);
    // As long as this file is open, a second window only calls the first one to the front.
    let mut alone = OpenOptions::new();
    alone.write(true).create(true).truncate(true).share_mode(0);
    let Ok(lock) = alone.open(folder.join("open")) else {
        let _ = std::fs::write(folder.join("show"), "");
        return Ok(());
    };
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Mercy Studio")
            .with_inner_size([460.0, 700.0])
            .with_min_inner_size([400.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Mercy Studio",
        options,
        Box::new(move |creation| {
            let ctx = creation.egui_ctx.clone();
            ctx.set_theme(egui::Theme::Dark);
            let session = Session::new(&folder, move || ctx.request_repaint());
            let (ctx, state) = (creation.egui_ctx.clone(), session.watch());
            let is_busy = move || matches!(state().phase, Phase::Busy(_));
            let camera = Camera::new(is_busy, move || ctx.request_repaint());
            Ok(Box::new(App {
                choice: Choice::load(&folder),
                reaper: Reaper::new(&folder),
                session,
                folder,
                camera,
                seen: None,
                is_closing: false,
                finish: Finish::default(),
                stills: None,
                is_new: false,
                later: 0.0,
                _lock: lock,
            }))
        }),
    )
}

/// What the player chose, kept for the next time.
#[derive(Clone, Debug, PartialEq)]
struct Choice {
    layout: Layout,
    /// What is on, for each layout.
    on: [Vec<Part>; Layout::ALL.len()],
    live_mic: bool,
    with_reaper: bool,
    goes_on: bool,
    words: Words,
    /// Whether the next lesson is set up once a video is saved without anything wrong.
    goes_next: bool,
}

impl Default for Choice {
    fn default() -> Self {
        let on = Layout::ALL.map(|layout| {
            layout.parts().iter().copied().filter(|part| *part != Part::Tab).collect()
        });
        Self {
            layout: Layout::Playthrough,
            on,
            live_mic: false,
            with_reaper: true,
            goes_on: true,
            words: Words::default(),
            goes_next: false,
        }
    }
}

impl Choice {
    fn load(folder: &Path) -> Self {
        let text = std::fs::read(folder.join("choice.json")).unwrap_or_default();
        Self::from_json(&serde_json::from_slice(&text).unwrap_or_default())
    }

    fn save(&self, folder: &Path) {
        // Without it, the next time only starts with the usual choice.
        let _ = std::fs::write(folder.join("choice.json"), self.to_json().to_string());
    }

    fn from_json(value: &Value) -> Self {
        let mut choice = Self::default();
        let ready = Layout::ALL.into_iter().filter(|layout| layout.is_ready());
        for layout in ready {
            if value["layout"] == layout.name() {
                choice.layout = layout;
            }
        }
        for (layout, on) in Layout::ALL.into_iter().zip(&mut choice.on) {
            if let Some(names) = value["on"][layout.name()].as_array() {
                let is_on = |part: &Part| names.iter().any(|name| *name == part.name());
                *on = Part::ALL.into_iter().filter(is_on).collect();
            }
        }
        choice.live_mic = value["live_mic"].as_bool().unwrap_or(choice.live_mic);
        choice.with_reaper = value["with_reaper"].as_bool().unwrap_or(choice.with_reaper);
        choice.goes_on = value["goes_on"].as_bool().unwrap_or(choice.goes_on);
        choice.goes_next = value["goes_next"].as_bool().unwrap_or(choice.goes_next);
        choice.words = Words::from_json(&value["words"]);
        choice
    }

    fn to_json(&self) -> Value {
        let names = |on: &[Part]| on.iter().map(|part| part.name()).collect::<Vec<_>>();
        let on = Layout::ALL.into_iter().zip(&self.on);
        json!({
            "layout": self.layout.name(),
            "on": on.map(|(layout, on)| (layout.name().to_owned(), json!(names(on))))
                .collect::<serde_json::Map<_, _>>(),
            "live_mic": self.live_mic,
            "with_reaper": self.with_reaper,
            "goes_on": self.goes_on,
            "goes_next": self.goes_next,
            "words": self.words.to_json(),
        })
    }

    fn on(&mut self) -> &mut Vec<Part> {
        let index = Layout::ALL.iter().position(|layout| *layout == self.layout);
        &mut self.on[index.unwrap_or(0)]
    }
}

struct App {
    folder: PathBuf,
    session: Session,
    reaper: Reaper,
    choice: Choice,
    camera: Camera,
    /// What the camera saw last.
    seen: Option<TextureHandle>,
    /// The window waits until the recording is saved.
    is_closing: bool,
    finish: Finish,
    /// Pictures from the lesson that was saved last.
    stills: Option<TextureHandle>,
    /// That lesson hasn't been scrolled to yet.
    is_new: bool,
    /// How many seconds after its last note a lesson ends.
    later: f64,
    _lock: File,
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(500));
        if std::fs::remove_file(self.folder.join("show")).is_ok() {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        let is_idle = self.session.state().phase == Phase::Idle;
        if ctx.input(|input| input.viewport().close_requested()) && !is_idle {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if !self.is_closing {
                self.is_closing = true;
                self.session.stop();
            }
        } else if self.is_closing && is_idle {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        CentralPanel::default().show(ui, |ui| {
            let state = self.session.state();
            match self.camera.look() {
                Seen::Picture(picture) => {
                    let options = TextureOptions::LINEAR;
                    match &mut self.seen {
                        Some(seen) => seen.set(picture, options),
                        None => self.seen = Some(ui.ctx().load_texture("camera", picture, options)),
                    }
                }
                Seen::Same => {}
                Seen::Nothing => self.seen = None,
            }
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            let before = self.choice.clone();
            ScrollArea::vertical().show(ui, |ui| {
                ui.add_enabled_ui(state.phase == Phase::Idle, |ui| self.choices(ui));
                ui.add_space(8.0);
                self.button(ui, &state.phase);
                if let Some(told) = self.reaper.told() {
                    self.follow(ui, &told);
                    if state.phase == Phase::Idle && told.takes > 0 {
                        self.takes(ui, &told);
                    }
                }
                self.outcome(ui, &state);
                if let Some(done) = &self.finish.done {
                    let shown = ui.scope(|ui| self.show_done(ui, done)).response;
                    if std::mem::take(&mut self.is_new) {
                        shown.scroll_to_me(Some(egui::Align::BOTTOM));
                    }
                }
            });
            if self.choice != before {
                self.choice.save(&self.folder);
            }
        });
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.reaper.say_goodbye();
    }
}

impl App {
    fn choices(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            for layout in Layout::ALL.into_iter().filter(|layout| layout.is_ready()) {
                ui.selectable_value(&mut self.choice.layout, layout, layout.name());
            }
        });
        ui.weak(self.choice.layout.about());
        let seen = self.seen.clone();
        preview(ui, self.choice.layout, self.choice.on(), seen.as_ref());
        ui.horizontal_wrapped(|ui| {
            let on = self.choice.on();
            for part in Part::ALL.into_iter().filter(|part| *part != Part::Tab) {
                let mut is_on = on.contains(&part);
                if ui.checkbox(&mut is_on, part.name()).changed() {
                    // In the order of all parts, whatever was clicked first.
                    let is_wanted = |x: &Part| if *x == part { is_on } else { on.contains(x) };
                    *on = Part::ALL.into_iter().filter(is_wanted).collect();
                }
            }
        });
        ui.checkbox(&mut self.choice.live_mic, "Record my voice too")
            .on_hover_text("From the microphone that Windows uses, on a track of its own.");
        ui.checkbox(&mut self.choice.with_reaper, "Record in Reaper too")
            .on_hover_text("On the tracks that are armed there.");
        ui.add_enabled_ui(self.choice.with_reaper, |ui| {
            ui.checkbox(&mut self.choice.goes_on, "Take after take, until I press Stop")
                .on_hover_text("A lesson starts again when it is over. Then pick the best take.");
        });
        if self.choice.with_reaper && self.reaper.told().is_none() {
            ui.colored_label(AMBER, "Reaper isn't listening. Click Lesson Video there.");
        }
    }

    fn button(&self, ui: &mut Ui, phase: &Phase) {
        let (label, color, is_on) = match phase {
            Phase::Idle => ("Record".to_owned(), RED, true),
            Phase::Busy(what) => ((*what).to_owned(), Color32::DARK_GRAY, false),
            Phase::Recording(since) => {
                let seconds = since.elapsed().as_secs();
                let take = self.reaper.told().map_or(0, |told| told.takes);
                let take = if take > 0 { format!("   Take {take}") } else { String::new() };
                (format!("Stop   {}:{:02}{take}", seconds / 60, seconds % 60), RED, true)
            }
        };
        let text = RichText::new(label).size(22.0).color(Color32::WHITE);
        let button = Button::new(text).fill(color);
        let size = vec2(ui.available_width(), 56.0);
        if ui.add_enabled_ui(is_on, |ui| ui.add_sized(size, button)).inner.clicked() {
            if *phase == Phase::Idle {
                let mut choice = self.choice.clone();
                let on = std::mem::take(choice.on());
                let wish = Wish {
                    layout: choice.layout,
                    on,
                    live_mic: choice.live_mic,
                    goes_on: choice.goes_on,
                };
                self.session.record(wish, choice.with_reaper);
            } else {
                self.session.stop();
            }
        }
    }

    /// Looks whether the video that was asked for is there, and goes on to the next lesson then.
    fn follow(&mut self, ui: &Ui, told: &Told) {
        if !self.finish.follow(told) {
            return;
        }
        self.is_new = true;
        let Some(done) = &self.finish.done else { return };
        let picture =
            done.stills.as_ref().and_then(|path| camera::read(&std::fs::read(path).ok()?));
        self.stills =
            picture.map(|picture| ui.ctx().load_texture("stills", picture, TextureOptions::LINEAR));
        if self.choice.goes_next && done.wrong.is_empty() {
            self.reaper.next_lesson();
        }
    }

    fn takes(&mut self, ui: &mut Ui, told: &Told) {
        if told.is_saving {
            ui.label(
                "Reaper is saving the video and checks it. That takes about as long as it is.",
            );
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for take in 1..=told.takes {
                let button = ui.selectable_label(take == told.shown, format!("Take {take}"));
                if button
                    .on_hover_text("Plays it in Reaper, or stops it. Leave the best one on.")
                    .clicked()
                {
                    self.reaper.look_at(take);
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Ends");
            // Reaper records no longer than 1.5 s after the lesson.
            let later = DragValue::new(&mut self.later).range(-3.0..=1.5).speed(0.05);
            ui.add(later.fixed_decimals(1).suffix(" s"));
            ui.label("after the last note");
        });
        ui.collapsing("Title and description", |ui| {
            let words = &mut self.choice.words;
            ui.weak(Words::PLACES);
            ui.add(TextEdit::singleline(&mut words.title).desired_width(f32::INFINITY));
            let description = TextEdit::multiline(&mut words.description);
            ui.add(description.desired_rows(3).desired_width(f32::INFINITY));
            ui.label(words.title_of(&told.lesson));
        });
        ui.checkbox(&mut self.choice.goes_next, "Then go on to the next lesson")
            .on_hover_text("Unless something is wrong with the video.");
        ui.horizontal_wrapped(|ui| {
            let save = ui.button(RichText::new(format!("Finish take {}", told.shown)).strong());
            let about = "Saves it with the tab, up to the last note, and checks sound and picture.";
            if save.on_hover_text(about).clicked() {
                self.finish.begin(self.reaper.save(self.later));
            }
            let next = ui.button("Next lesson");
            if next.on_hover_text("Makes a project for the next part of the tab.").clicked() {
                self.reaper.next_lesson();
            }
        });
        if !told.trouble.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, &told.trouble);
        }
    }

    fn show_done(&self, ui: &mut Ui, done: &Done) {
        ui.separator();
        show_file(ui, &format!("{} is saved.", done.lesson.name), &done.video);
        ui.weak(&done.about);
        for wrong in &done.wrong {
            ui.colored_label(AMBER, wrong);
        }
        if let Some(stills) = &self.stills {
            let size = stills.resolution_vec2();
            let scale = (ui.available_width() / size.x).min(1.0);
            ui.image((stills.id(), size * scale));
        }
        let title = self.choice.words.title_of(&done.lesson);
        if finish::is_too_long(&title) {
            ui.colored_label(AMBER, "The title is too long for YouTube, which takes 100 letters.");
        }
        ui.horizontal(|ui| {
            if ui.button("Copy title").on_hover_text(&title).clicked() {
                ui.ctx().copy_text(title);
            }
            let description = self.choice.words.description_of(&done.lesson);
            if ui.button("Copy description").on_hover_text(&description).clicked() {
                ui.ctx().copy_text(description);
            }
        });
    }

    fn outcome(&self, ui: &mut Ui, state: &State) {
        for notice in &state.notices {
            ui.colored_label(AMBER, notice);
        }
        if !state.trouble.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, &state.trouble);
        }
        let is_lesson = self.reaper.told().is_some_and(|told| told.takes > 0);
        // Of a lesson, the video that counts is the one with the tab in it.
        if let Some(video) = state.video.as_ref().filter(|_| !is_lesson) {
            show_file(ui, "Saved.", video);
        }
    }
}

fn show_file(ui: &mut Ui, text: &str, file: &Path) {
    ui.horizontal(|ui| {
        ui.label(text);
        if ui.button("Show the video").clicked() {
            // It takes the path only like this, in one piece with its quotes.
            use std::os::windows::process::CommandExt;
            let _ = Command::new("explorer")
                .raw_arg(format!("/select,\"{}\"", file.display()).replace('/', "\\"))
                .spawn();
        }
    });
}

/// The picture in small, with what the camera sees, or else the names of what is where.
fn preview(ui: &mut Ui, layout: Layout, on: &[Part], seen: Option<&TextureHandle>) {
    let canvas = layout.canvas();
    let room = vec2(ui.available_width(), 300.0);
    let scale = (room.x / canvas[0]).min(room.y / canvas[1]);
    let (area, _) = ui.allocate_exact_size(room, Sense::hover());
    let size = vec2(canvas[0], canvas[1]) * scale;
    let picture = Rect::from_center_size(area.center(), size);
    let painter = ui.painter_at(picture);
    painter.rect_filled(picture, 0.0, Color32::BLACK);
    for (part, place) in layout.places(on) {
        let corner = picture.min + vec2(place.x, place.y) * scale;
        let size = vec2(place.width, place.height) * scale;
        let area = Rect::from_min_size(pos2(corner.x, corner.y), size);
        let line = Stroke::new(1.0, Color32::GRAY);
        if let Some(seen) = seen.filter(|_| part == Part::Webcam) {
            painter.image(seen.id(), area, filled(seen.resolution_vec2(), size), Color32::WHITE);
            continue;
        }
        painter.rect(area, 2.0, Color32::from_gray(45), line, StrokeKind::Inside);
        let font = FontId::proportional(13.0);
        painter.text(area.center(), Align2::CENTER_CENTER, part.name(), font, Color32::LIGHT_GRAY);
    }
}

/// The middle part of a picture that fills a place, as OBS shows it.
fn filled(picture: Vec2, place: Vec2) -> Rect {
    let scale = (place.x / picture.x).max(place.y / picture.y);
    Rect::from_center_size(pos2(0.5, 0.5), place / (picture * scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tall_place_shows_the_middle_of_a_wide_picture() {
        let part = filled(vec2(1600.0, 900.0), vec2(450.0, 900.0));
        assert_eq!((part.min.y, part.max.y), (0.0, 1.0));
        assert!((part.width() - 0.28125).abs() < 1e-6 && part.center().x == 0.5);
    }

    #[test]
    fn choices_are_kept() {
        let words = Words { title: "{lesson}!".to_owned(), description: String::new() };
        let mut choice = Choice {
            layout: Layout::Tone,
            live_mic: true,
            goes_next: true,
            words,
            ..Choice::default()
        };
        *choice.on() = vec![Part::Suite];
        assert_eq!(Choice::from_json(&choice.to_json()), choice);
        assert_eq!(Choice::from_json(&Value::Null), Choice::default());
    }
}
