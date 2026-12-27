//! Choosing, stacking and saving sounds, whole or for one effect.

use std::cell::RefCell;
use std::f32::consts::TAU;
use std::path::PathBuf;
use std::sync::Arc;

use egui::{
    Align2, Button, Id, Popup, PopupCloseBehavior, Pos2, Rect, ScrollArea, Sense, Stroke,
    StrokeKind, TextEdit, Ui, UiBuilder, Vec2, pos2, vec2,
};

use super::chain::TOO_HEAVY;
use super::controls::{Hand, Kind, Notes, draw_arrow};
use super::meters::Bars;
use super::{GAP, PAGE_HEIGHT, ROW_WIDTH, theme};
use crate::dsp::Stage;
use crate::files::FileSlot;
use crate::library::{self, Library, Targets, are_set, clean_name, default_effect};
use crate::params::{LayerParams, Link, SuiteParams, stage_name};
use crate::pedal::{FAVOURITES, Press};
use crate::presets::{self, Bank};

const BANKS_WIDTH: f32 = 150.0;
const BAR_HEIGHT: f32 = 26.0;
const LINE_HEIGHT: f32 = 22.0;
const COLUMNS: usize = 4;
const ADD_WIDTH: f32 = 24.0;
const DELETE_WIDTH: f32 = 50.0;
pub const STAR_WIDTH: f32 = 22.0;

/// What a click asks for, done once the frame no longer borrows the sounds.
pub enum Request {
    /// The sounds by their index in the library.
    Load(usize),
    Add(usize),
    SetEffect(Link, Targets),
    /// Puts a sound among the favourites, or takes it out.
    Star(usize),
    /// Makes a button the last thing touched, for the host to teach it to a pedal.
    Teach(Press),
    /// A whole sound, or one effect's.
    Save(Option<Link>, String),
    Delete(Option<Stage>, String),
    /// Reads the saved sounds again.
    Refresh,
    /// Shows the files to choose from for a slot, by the name of what it is for.
    PickFile(Arc<FileSlot>, String),
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Shelf {
    #[default]
    All,
    Favourites,
    Yours,
    Bank(Bank),
}

impl Shelf {
    fn all() -> impl Iterator<Item = Self> {
        [Self::All, Self::Favourites, Self::Yours].into_iter().chain(Bank::ALL.map(Self::Bank))
    }

    fn name(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Favourites => "Favourites",
            Self::Yours => "Yours",
            Self::Bank(bank) => bank.name(),
        }
    }

    fn holds(self, bank: Option<Bank>) -> bool {
        match self {
            // Those go by name instead.
            Self::All | Self::Favourites => true,
            Self::Yours => bank.is_none(),
            Self::Bank(shown) => bank == Some(shown),
        }
    }
}

/// The names of the sounds with a star, or the paths of files, in the order they got it. Every
/// window shares them.
#[derive(Default)]
pub struct Favourites {
    names: Vec<String>,
    /// Whether they were what was listed last.
    are_listed: bool,
    /// Not in tests, which must leave those of the user alone.
    file: Option<PathBuf>,
}

impl Favourites {
    /// Those that were kept in a file beside the saved sounds.
    pub fn load(&mut self, name: &str) {
        self.file = library::default_folder().map(|folder| folder.with_file_name(name));
        self.change(|_| ());
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// Lines of a word and what it stands for.
    fn read(&mut self, text: &str) {
        self.names.clear();
        for (word, value) in text.lines().filter_map(|line| line.split_once(' ')) {
            match word {
                "listed" => self.are_listed = value == "yes",
                "sound" => self.names.push(value.to_owned()),
                _ => {}
            }
        }
    }

    fn written(&self) -> String {
        let listed = if self.are_listed { "yes" } else { "no" };
        let names = self.names.iter().map(|name| format!("sound {name}\n"));
        std::iter::once(format!("listed {listed}\n")).chain(names).collect()
    }

    /// Changes them as they are now, since another window may have changed them, too. Without a
    /// file they are only forgotten with the window.
    fn change(&mut self, change: impl FnOnce(&mut Self)) {
        if let Some(text) = self.file.as_ref().and_then(|file| std::fs::read_to_string(file).ok()) {
            self.read(&text);
        }
        change(self);
        if let Some(file) = &self.file {
            let _ = file.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(file, self.written());
        }
    }

    pub fn has(&self, name: &str) -> bool {
        self.names.iter().any(|other| other == name)
    }

    /// Their places in the library, in their own order. Those that were deleted are left out.
    pub fn sounds(&self, library: &Library) -> impl Iterator<Item = usize> {
        let find = |name: &String| library.sounds.iter().position(|sound| sound.name == *name);
        self.names.iter().filter_map(find)
    }

    pub fn toggle(&mut self, name: &str) {
        self.change(|all| match all.names.iter().position(|other| other == name) {
            Some(index) => {
                all.names.remove(index);
            }
            None => all.names.push(name.to_owned()),
        });
    }
}

/// The page with every whole sound. What it lists is also what the arrows in the header go
/// through.
#[derive(Default)]
pub struct Browser {
    pub is_open: bool,
    shelf: Shelf,
    search: String,
    /// What the sound is to be saved as.
    pub name: String,
    pub favourites: Favourites,
}

impl Browser {
    /// What the arrows and a pedal go through: what is listed, or every sound while nothing is, as
    /// they would seem broken otherwise.
    pub fn stepped(&self, library: &Library) -> Vec<usize> {
        let listed = self.listed(library);
        if listed.is_empty() { (0..library.sounds.len()).collect() } else { listed }
    }

    /// Brings back the favourites, and lists them if they were what was listed last.
    pub fn load(&mut self) {
        self.favourites.load("favourites");
        if self.favourites.are_listed {
            self.shelf = Shelf::Favourites;
        }
    }

    /// The sounds that match the shelf and every word of the search.
    pub fn listed(&self, library: &Library) -> Vec<usize> {
        let words = self.search.to_lowercase();
        let matches = |name: &str| {
            let name = name.to_lowercase();
            words.split_whitespace().all(|word| name.contains(word))
        };
        if self.shelf == Shelf::Favourites {
            let sounds = self.favourites.sounds(library);
            return sounds.filter(|index| matches(&library.sounds[*index].name)).collect();
        }
        let sounds = library.sounds.iter().enumerate();
        sounds
            .filter(|(_, sound)| self.shelf.holds(sound.bank) && matches(&sound.name))
            .map(|(index, _)| index)
            .collect()
    }

    #[expect(clippy::too_many_arguments, reason = "the state of one frame")]
    pub fn draw(
        &mut self,
        ui: &mut Ui,
        library: &Library,
        params: &SuiteParams,
        layer: usize,
        bars: &Bars,
        notes: &Notes,
        notice: &str,
        top_left: Pos2,
    ) -> Option<Request> {
        let area = Rect::from_min_size(top_left, vec2(ROW_WIDTH, PAGE_HEIGHT));
        let mut request = self.draw_bar(ui, library, notes, area);
        let current = params.sound_name(layer);
        self.draw_shelves(ui, notes, area.min + vec2(0.0, BAR_HEIGHT + GAP));

        let listed = self.listed(library);
        let list = Rect::from_min_max(
            area.min + vec2(BANKS_WIDTH + GAP, BAR_HEIGHT + GAP),
            area.max - vec2(0.0, LINE_HEIGHT),
        );
        let mut hovered = None;
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                let bank = |index: &usize| library.sounds[*index].bank;
                let groups: Vec<_> = listed
                    .chunk_by(|a, b| self.shelf == Shelf::Favourites || bank(a) == bank(b))
                    .collect();
                for group in &groups {
                    if groups.len() > 1 {
                        let size = vec2(list.width(), LINE_HEIGHT + GAP);
                        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                        ui.painter().text(
                            rect.left_bottom() - vec2(0.0, 4.0),
                            Align2::LEFT_BOTTOM,
                            bank(&group[0]).map_or("Yours", Bank::name),
                            theme::small(),
                            theme::TEXT,
                        );
                    }
                    for line in group.chunks(COLUMNS) {
                        let size = vec2(list.width(), LINE_HEIGHT);
                        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                        for (column, index) in line.iter().enumerate() {
                            let width = rect.width() / COLUMNS as f32;
                            let left = rect.left() + column as f32 * width;
                            let tile = Rect::from_min_size(
                                pos2(left, rect.top()),
                                vec2(width - GAP, LINE_HEIGHT - 2.0),
                            );
                            if ui.rect_contains_pointer(tile) {
                                hovered = Some(*index);
                            }
                            let selected = library.sounds[*index].name == current;
                            let star = self.favourites.has(&library.sounds[*index].name);
                            let place = (self.shelf == Shelf::Favourites).then_some(*index);
                            let place = place.and_then(|index| {
                                let mut sounds = self.favourites.sounds(library);
                                sounds.position(|other| other == index)
                            });
                            let marks = Marks { selected, star, place };
                            request = draw_sound(ui, notes, library, *index, marks, tile)
                                .or(request.take());
                        }
                    }
                }
            });
        });

        let footer = match hovered {
            _ if !notice.is_empty() => notice.to_owned(),
            Some(index) => {
                let sound = &library.sounds[index];
                let effects: Vec<_> =
                    sound.effects(&params.layers[layer]).into_iter().map(stage_name).collect();
                let effects = effects.join(", ");
                let text = match sound.about() {
                    Some(about) => format!("{about} ({effects})"),
                    None => format!("{}: {effects}", sound.name),
                };
                let text = match sound.late_ms() {
                    0 => text,
                    late => format!("{text}. Plays {late} ms late"),
                };
                if bars.has_room_for(params, sound.cost(&params.layers[layer])) {
                    text
                } else {
                    format!("{text}. {TOO_HEAVY}")
                }
            }
            None if listed.is_empty() && self.shelf == Shelf::Favourites => {
                "Nothing here yet. Click the star before a sound to put it here. The arrows above, \
                 and a pedal, go through what is listed."
                    .to_owned()
            }
            None if listed.is_empty() => "Nothing here yet.".to_owned(),
            None => String::new(),
        };
        ui.painter().text(
            pos2(list.left(), area.bottom() - LINE_HEIGHT / 2.0),
            Align2::LEFT_CENTER,
            footer,
            theme::small(),
            if notice.is_empty() { theme::TEXT_WEAK } else { theme::WARNING },
        );
        request
    }

    fn draw_bar(
        &mut self,
        ui: &mut Ui,
        library: &Library,
        notes: &Notes,
        area: Rect,
    ) -> Option<Request> {
        let place = |left: f32, width: f32| {
            Rect::from_min_size(area.min + vec2(left, 0.0), vec2(width, BAR_HEIGHT))
        };
        let search =
            TextEdit::singleline(&mut self.search).hint_text("Search").align(Align2::LEFT_CENTER);
        let search = ui.put(place(0.0, BANKS_WIDTH), search);
        notes.point(&search, Kind::Button, "Search", "Lists only sounds with these words.");
        ui.painter().text(
            place(BANKS_WIDTH + GAP, 0.0).left_center(),
            Align2::LEFT_CENTER,
            "Click a sound to load it, or + to add its effects to those there.",
            theme::small(),
            theme::TEXT_WEAK,
        );

        let field = TextEdit::singleline(&mut self.name).hint_text("Name this sound");
        let field = ui.put(place(ROW_WIDTH - 290.0, 200.0), field);
        notes.point(&field, Kind::Button, "Name", "What your sound is saved as.");
        let name = clean_name(&self.name);
        let label = if library.replaces(None, &name) { "Replace" } else { "Save" };
        let button = place(ROW_WIDTH - 80.0, 80.0);
        let save = ui
            .add_enabled_ui(library.is_free(&name), |ui| ui.put(button, Button::new(label)))
            .inner;
        notes.point(&save, Kind::Button, "Save", "Keeps the sound as it is now for all projects.");
        save.clicked().then_some(Request::Save(None, name))
    }

    fn draw_shelves(&mut self, ui: &Ui, notes: &Notes, top_left: Pos2) {
        for (index, shelf) in Shelf::all().enumerate() {
            let top = top_left + vec2(0.0, index as f32 * (LINE_HEIGHT + 4.0));
            let rect = Rect::from_min_size(top, vec2(BANKS_WIDTH, LINE_HEIGHT));
            let response = ui.interact(rect, Id::unique(("shelf", index)), Sense::click());
            notes.point(&response, Kind::Button, shelf.name(), "Lists only the sounds in here.");
            if response.clicked() {
                self.shelf = shelf;
                self.favourites.change(|all| all.are_listed = shelf == Shelf::Favourites);
            }
            line(ui, rect, shelf.name(), self.shelf == shelf, response.hovered());
        }
    }
}

pub fn line(ui: &Ui, rect: Rect, text: &str, selected: bool, hovered: bool) {
    let body = if hovered { theme::RAISED } else { theme::CARD };
    ui.painter().rect_filled(rect, 4.0, body);
    if selected {
        let outline = Stroke::new(1.0, theme::ACCENT);
        ui.painter().rect_stroke(rect, 4.0, outline, StrokeKind::Inside);
    }
    // Names can be long, and must not run into the buttons beside them.
    ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())).text(
        rect.left_center() + vec2(8.0, 0.0),
        Align2::LEFT_CENTER,
        text,
        theme::small(),
        if selected || hovered { theme::TEXT } else { theme::TEXT_WEAK },
    );
}

struct Marks {
    selected: bool,
    star: bool,
    /// Among the favourites, while those are listed.
    place: Option<usize>,
}

pub fn draw_star(ui: &Ui, center: Pos2, is_full: bool, color: egui::Color32) {
    let corner = |index: usize| {
        let reach = if index.is_multiple_of(2) { 6.0 } else { 2.6 };
        center + reach * Vec2::angled(TAU * (index as f32 / 10.0 - 0.25))
    };
    let corners: Vec<Pos2> = (0..10).map(corner).collect();
    if is_full {
        // Shapes are only filled right when they bulge everywhere, so it is made of kites.
        for tip in (0..10).step_by(2) {
            let kite = vec![center, corners[(tip + 9) % 10], corners[tip], corners[tip + 1]];
            ui.painter().add(egui::Shape::convex_polygon(kite, color, Stroke::NONE));
        }
    } else {
        ui.painter().add(egui::Shape::closed_line(corners, Stroke::new(1.0, color)));
    }
}

fn draw_sound(
    ui: &Ui,
    notes: &Notes,
    library: &Library,
    index: usize,
    marks: Marks,
    tile: Rect,
) -> Option<Request> {
    let sound = &library.sounds[index];
    let mut request = None;
    let (star, tile) = tile.split_left_right_at_x(tile.left() + STAR_WIDTH);
    let response = ui.interact(star, Id::unique(("star", index)), Sense::click());
    let hint = "Puts it among your favourites, in the order you click, or takes it out.";
    notes.point(&response, Kind::Button, "Favourite", hint);
    let color = match (marks.star, response.hovered()) {
        (true, _) => theme::ACCENT,
        (false, true) => theme::TEXT,
        (false, false) => theme::TRACK,
    };
    draw_star(ui, star.center(), marks.star, color);
    if response.clicked() {
        request = Some(Request::Star(index));
    }
    let (mut body, add) = tile.split_left_right_at_x(tile.right() - ADD_WIDTH);
    if sound.bank.is_none() {
        let (rest, delete) = body.split_left_right_at_x(body.right() - DELETE_WIDTH);
        body = rest;
        if delete_button(ui, delete, Id::unique(("delete sound", &sound.name))) {
            request = Some(Request::Delete(None, sound.name.clone()));
        }
    }
    let response = ui.interact(body, Id::unique(("sound", index)), Sense::click());
    let button = marks.place.filter(|place| *place < FAVOURITES);
    let hint = match button {
        Some(_) => {
            "Loads this sound. For a pedal of its own, right-click it, \
                    then choose Param > Learn in Reaper."
        }
        None => "Loads this sound.",
    };
    notes.point(&response, Kind::Button, "", hint);
    let name = match marks.place {
        Some(place) => &format!("{}. {}", place + 1, sound.name),
        None => &sound.name,
    };
    line(ui, body, name, marks.selected, response.hovered());
    if let Some(place) = button.filter(|_| response.secondary_clicked()) {
        request = Some(Request::Teach(Press::Favourite(place)));
    }
    if response.clicked() {
        request = Some(Request::Load(index));
    }
    let response = ui.interact(add, Id::unique(("add sound", index)), Sense::click());
    let hint = "Adds the effects of this sound to those already there.";
    notes.point(&response, Kind::Button, "Add sound", hint);
    let color = if response.hovered() { theme::ACCENT } else { theme::TEXT_WEAK };
    ui.painter().text(add.center(), Align2::CENTER_CENTER, "+", theme::heading(), color);
    if response.clicked() {
        request = Some(Request::Add(index));
    }
    request
}

/// Asks once more before it says yes. Moving away takes the first click back.
fn delete_button(ui: &Ui, rect: Rect, id: Id) -> bool {
    let response = ui.interact(rect, id, Sense::click());
    let asked = response.hovered() && ui.data(|data| data.get_temp(id).unwrap_or(false));
    ui.data_mut(|data| data.insert_temp(id, response.hovered() && (asked || response.clicked())));
    let (text, color) = match (asked, response.hovered()) {
        (true, _) => ("Delete?", theme::WARNING),
        (false, true) => ("Delete", theme::TEXT),
        (false, false) => ("Delete", theme::TEXT_WEAK),
    };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, theme::small(), color);
    asked && response.clicked()
}

/// The presets behind the button on each effect's card.
pub struct EffectMenus<'a> {
    pub library: &'a Library,
    pub layer: &'a LayerParams,
    pub notice: &'a str,
    pub request: RefCell<Option<Request>>,
}

impl EffectMenus<'_> {
    pub fn draw(&self, ui: &Ui, hand: Hand, rect: Rect, link: &Link) {
        let id = Id::unique(("effect presets", stage_name(link.stage())));
        let button = ui.interact(rect, id, Sense::click());
        let color = if button.hovered() { theme::TEXT } else { theme::TEXT_WEAK };
        let text = rect.left_center();
        ui.painter().text(text, Align2::LEFT_CENTER, "Presets", theme::small(), color);
        draw_arrow(ui, rect.right_center() - vec2(10.0, 0.0), Vec2::DOWN, color);
        hand.notes.point(
            &button,
            Kind::Button,
            "Effect presets",
            "Presets for this effect alone, and saving your own.",
        );
        if button.clicked() {
            self.request.replace(Some(Request::Refresh));
        }
        // It stays open after a choice, to try one after the other.
        Popup::menu(&button)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| self.draw_list(ui, link));
    }

    fn draw_list(&self, ui: &mut Ui, link: &Link) {
        let stage = link.stage();
        const WIDTH: f32 = 220.0;
        ui.set_width(WIDTH);
        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
        let entry = |ui: &mut Ui, name: &str, targets: Targets, own: bool| {
            let size = vec2(WIDTH - 12.0, LINE_HEIGHT);
            let (mut rect, _) = ui.allocate_exact_size(size, Sense::hover());
            if own {
                let (rest, delete) = rect.split_left_right_at_x(rect.right() - DELETE_WIDTH);
                rect = rest;
                if delete_button(ui, delete, Id::unique(("delete effect", name))) {
                    self.request.replace(Some(Request::Delete(Some(stage), name.to_owned())));
                }
            }
            let id = Id::unique(("effect preset", stage_name(stage), name, own));
            let response = ui.interact(rect, id, Sense::click());
            line(ui, rect, name, are_set(&targets), response.hovered());
            if response.clicked() {
                self.request.replace(Some(Request::SetEffect(link.clone(), targets)));
            }
        };
        ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            entry(ui, "Default knobs", default_effect(self.layer, link), false);
            let mut last = "";
            for (sound, targets) in self.library.for_effect(self.layer, link) {
                let own = self.library.is_saved(stage, sound);
                let heading = if own { "Yours" } else { presets::heading(stage, &sound.name) };
                if heading != last && !heading.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(heading).font(theme::small()).color(theme::TEXT_WEAK),
                    );
                }
                last = heading;
                entry(ui, &sound.name, targets, own);
            }
        });

        ui.separator();
        let id = Id::unique(("effect name", stage_name(stage)));
        let mut name: String = ui.data(|data| data.get_temp(id)).unwrap_or_default();
        ui.horizontal(|ui| {
            let hint = format!("Save this {}", stage_name(stage));
            ui.add(TextEdit::singleline(&mut name).hint_text(hint).desired_width(145.0));
            ui.add_space(6.0);
            let clean = clean_name(&name);
            let replaces = self.library.replaces(Some(stage), &clean);
            let label = if replaces { "Replace" } else { "Save" };
            if ui.add_enabled(!clean.is_empty(), Button::new(label)).clicked() {
                self.request.replace(Some(Request::Save(Some(link.clone()), clean)));
                name.clear();
            }
        });
        ui.data_mut(|data| data.insert_temp(id, name));
        if !self.notice.is_empty() {
            ui.colored_label(theme::WARNING, self.notice);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favourites_are_remembered_in_their_order_and_shared_between_windows() {
        let folder = std::env::temp_dir().join(format!("favourites-{}", std::process::id()));
        let file = Some(folder.join("favourites"));
        let mut one = Favourites { file: file.clone(), ..Default::default() };
        let mut other = Favourites { file, ..Default::default() };
        one.toggle("Glass Choir");
        other.toggle("A name with spaces");
        one.change(|all| all.are_listed = true);
        assert_eq!(one.names, ["Glass Choir", "A name with spaces"]);
        other.toggle("Glass Choir");
        assert!(other.are_listed && !other.has("Glass Choir") && other.has("A name with spaces"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
