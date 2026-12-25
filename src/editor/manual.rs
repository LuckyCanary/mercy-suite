//! The manual inside the window: articles to look through or search, with every effect and control.

use std::sync::OnceLock;

use egui::{
    CollapsingHeader, Id, Pos2, Rect, RichText, ScrollArea, Sense, TextEdit, Ui, UiBuilder,
};
use egui::{pos2, vec2};

use super::browser::line;
use super::controls::text_button;
use super::guide::{Guide, Wish};
use super::help::{self, Help};
use super::lessons::LESSONS;
use super::{GAP, Group, PAGE_HEIGHT, ROW_WIDTH, theme};
use crate::params::{EightfoldParams, Link, stage_name};

const SIDE_WIDTH: f32 = 190.0;
const FIELD_HEIGHT: f32 = 26.0;
const LINE_HEIGHT: f32 = 24.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Topic {
    #[default]
    Start,
    Tutorials,
    Chain,
    Sounds,
    Movement,
    Effects(Group),
    Problems,
}

impl Topic {
    fn all() -> impl Iterator<Item = Self> {
        [Self::Start, Self::Tutorials, Self::Chain, Self::Sounds, Self::Movement]
            .into_iter()
            .chain(Group::ALL.map(Self::Effects))
            .chain([Self::Problems])
    }

    fn name(self) -> String {
        match self {
            Self::Start => "Getting started".to_owned(),
            Self::Tutorials => "Tutorials".to_owned(),
            Self::Chain => "Chain and paths".to_owned(),
            Self::Sounds => "Sounds and files".to_owned(),
            Self::Movement => "Motion and triggers".to_owned(),
            Self::Effects(group) => format!("{} effects", group.name()),
            Self::Problems => "When something is off".to_owned(),
        }
    }
}

pub struct Article {
    pub topic: Topic,
    pub title: String,
    pub text: &'static str,
    pub help: Option<&'static Help>,
    /// By their labels, with what they do in short.
    pub controls: Vec<(&'static str, &'static str)>,
}

impl Article {
    /// Whether every word is somewhere in it.
    fn holds(&self, words: &str) -> bool {
        let mut all = format!("{} {} {}", self.topic.name(), self.title, self.text);
        for (label, hint) in &self.controls {
            all += &format!(" {label} {hint} {}", help::more(&self.title, label));
        }
        let all = all.to_lowercase();
        words.to_lowercase().split_whitespace().all(|word| all.contains(word))
    }
}

/// What isn't about a single card.
const ARTICLES: &[(Topic, &str, &str)] = &[
    (
        Topic::Start,
        "How the window is laid out",
        "Chain has your effects in the order the sound runs through them, with the list of all \
         effects on the left and the knobs of the selected one below. Levels sets how loud you go \
         in and out. Motion and Triggers move and switch things while you play. The three layers \
         above the page are whole chains side by side.",
    ),
    (
        Topic::Start,
        "Turning knobs",
        "Drag up or down, hold Shift for fine steps, or use the mouse wheel. Double-click goes back \
         to the start value. Click the value to type one or pick from a list. Right-click for a \
         menu, where other things can move the knob.",
    ),
    (
        Topic::Start,
        "Getting the level right",
        "Drives, amps, gates and everything that follows your playing react to how loud you come \
         in. On the Levels page, click Set gain by playing, play as hard as you ever do, and apply. \
         Do that once for each instrument.",
    ),
    (
        Topic::Start,
        "Finding help",
        "The line at the bottom explains what the mouse is on. Rest on something for a moment and \
         the same appears beside it, unless you switch Tooltips off here. Explain a control lets \
         you click anything for more without changing it.",
    ),
    (
        Topic::Chain,
        "Building a chain",
        "Click an effect on the left to add it behind the selected one, or drag it to its place. \
         Drag tiles to reorder, click a tile's light to switch it, and its x to remove it. Every \
         effect can be added as often as you like, up to 32 extra ones in a layer and 64 in all.",
    ),
    (
        Topic::Chain,
        "Why the order matters",
        "Each effect works on what the one before it made. Drive before reverb is a dirty guitar in \
         a clean room; reverb before drive distorts the room as well. A common order is gate, \
         compressor, drive, amp, cabinet, modulation, delay, reverb.",
    ),
    (
        Topic::Chain,
        "Splitting the sound",
        "A Split sends the sound two ways: on along the chain, and down a path of its own. \
         Double-click the Split to put effects on that path. A Return further along adds both up. \
         Add more Splits for more paths. The cables below the tiles show \
         where each path leaves and comes back, with its effects on it. Those work like tiles, and you can \
         drag effects onto a cable and off it.",
    ),
    (
        Topic::Chain,
        "Subchains",
        "Double-click any effect to give it a chain of its own, which works on nothing but its \
         sound. A chorus inside a reverb moves the room and leaves your notes alone. Mix then \
         blends the effect and its subchain with the sound before them.",
    ),
    (
        Topic::Chain,
        "Layers",
        "Three whole chains play the same input side by side, each with its own level and pan. Click \
         a layer to see its chain, and its light to hear it. M silences it, S leaves only those \
         with S on.",
    ),
    (
        Topic::Sounds,
        "Presets",
        "Click the name at the top to open all sounds. A click loads one into the layer shown, and \
         + adds its effects to those already there. The arrows step through what is listed. A * \
         means you have changed something since. Each effect has presets of its own at its title.",
    ),
    (
        Topic::Sounds,
        "Saving your own",
        "Open the sounds, type a name at the top right and click Save. It appears under Yours in \
         every project. Your project also remembers everything as it is, saved or not.",
    ),
    (
        Topic::Sounds,
        "Real amps and speakers from files",
        "The Amp plays captures of real amps, .nam files, and the Cabinet responses of real \
         speakers, WAV files. Click the button at the right of their title to choose one. Leave the \
         files where they are, as projects look for them there.",
    ),
    (
        Topic::Sounds,
        "Comparing two versions",
        "Click A / B at the top to keep the sound as A and change a copy of it, B. Click A and B to \
         go back and forth. The louder one usually seems better, so once you have played for a \
         second or two on both, the louder one is turned down to the other, and a line below both \
         shows it. Copy makes the other version the same as the one you hear. Keep stays with the one \
         you hear, at its own loudness again. Renders are never turned down.",
    ),
    (
        Topic::Movement,
        "Letting something move a knob",
        "Click Connect next to a source on the Motion page, then click or drag the knobs it should \
         move. Or right-click a knob or an effect's name and pick what moves it: a wave (LFO), how loud you \
         play (Envelope), each note (Note), how high it is (Pitch), a macro or a trigger. Drag the \
         amount to set how far and which way. The ring around the knob shows the range.",
    ),
    (
        Topic::Movement,
        "Macros and your DAW",
        "A macro does nothing by itself. Give it as many knobs as you like, then automate it in \
         your DAW to move them all with one line. That is also how to automate copies of effects, \
         which the DAW can't see.",
    ),
    (
        Topic::Movement,
        "Switching by playing",
        "A trigger waits for something in your playing, such as a hard pick, a high note or \
         silence. Set it up on the Triggers page, then right-click an effect's name and pick it. \
         Layers can come and go with a trigger too.",
    ),
    (
        Topic::Problems,
        "I hear nothing",
        "Check that a layer's light is on, that M is off, and that no other layer has S on. A \
         Vocoder is silent without a voice on the sidechain, and a Synth Voice at 100% Mix is \
         silent during chords. A closed gate also shuts out quiet playing.",
    ),
    (
        Topic::Problems,
        "The sound feels late",
        "Pitch with Poly on delays everything by 85 ms, or by 21 ms with Fast on too, and Swell by \
         5 ms. Switch Poly off for single notes. The rest is the buffer size of your audio interface, which you set in your \
         DAW.",
    ),
    (
        Topic::Problems,
        "It crackles or the effects stopped",
        "The computer runs out of time. CPU at the bottom turns red near the limit, and beyond it \
         the effects stop and your input passes. Remove the heaviest effects, usually captures and \
         amps, or raise the buffer size in your DAW. Then click Resume.",
    ),
    (
        Topic::Problems,
        "It is noisy between notes",
        "High gain lifts the noise of the guitar. Put a Gate first in the chain and raise its \
         Threshold until the noise goes but your notes stay. Check that the input gain isn't higher \
         than Set gain by playing suggests.",
    ),
    (
        Topic::Problems,
        "Knobs seem stuck",
        "The DAW may have bypassed the plugin, or automation holds the knob. A knob with a coloured \
         ring is moved by something: right-click it to see what.",
    ),
];

/// All of them, put together once.
pub fn articles() -> &'static [Article] {
    static ALL: OnceLock<Vec<Article>> = OnceLock::new();
    ALL.get_or_init(|| {
        let plain = ARTICLES.iter().map(|(topic, title, text)| Article {
            topic: *topic,
            title: (*title).to_owned(),
            text,
            help: None,
            controls: Vec::new(),
        });
        let card = |topic, title: &str, help: &'static Help| Article {
            topic,
            title: title.to_owned(),
            text: help.about,
            help: Some(help),
            controls: help.controls().to_vec(),
        };
        let cards = [
            card(Topic::Start, "Trim", &help::TRIM),
            card(Topic::Start, "Layer ranges", &help::RANGES),
            card(Topic::Start, "Limiter", &help::LIMITER),
            card(Topic::Start, "Auto level", &help::AUTO_LEVEL),
            card(Topic::Movement, "LFO", &help::LFO),
            card(Topic::Movement, "Envelope", &help::ENVELOPE),
            card(Topic::Movement, "Note", &help::NOTE),
            card(Topic::Movement, "Macros", &help::MACROS),
            card(Topic::Movement, "Trigger", &help::TRIGGER),
        ];
        let params = EightfoldParams::default();
        let mut all: Vec<Article> = plain.chain(cards).collect();
        for group in Group::ALL {
            for stage in group.stages() {
                let help = help::of(*stage);
                let mut article = card(Topic::Effects(group), stage_name(*stage), help);
                let has_mix = Link::First(*stage)
                    .face(&params.layers[0])
                    .knobs
                    .iter()
                    .any(|knob| knob.label == help::MIX.0);
                if has_mix && !article.controls.iter().any(|(label, _)| *label == help::MIX.0) {
                    article.controls.push(help::MIX);
                }
                all.push(article);
            }
        }
        all
    })
}

/// The title of the article about a card.
pub fn title_of(help: &'static Help) -> Option<&'static str> {
    let is_it = |article: &&Article| article.help.is_some_and(|own| own.about == help.about);
    articles().iter().find(is_it).map(|article| article.title.as_str())
}

/// Draws the page and says what was asked for.
pub fn draw(ui: &mut Ui, guide: &mut Guide, top_left: Pos2) -> Option<Wish> {
    let area = Rect::from_min_size(top_left, vec2(ROW_WIDTH, PAGE_HEIGHT));
    let mut wish = None;
    let side = |top: f32, height: f32| {
        Rect::from_min_size(area.min + vec2(0.0, top), vec2(SIDE_WIDTH, height))
    };
    let field = TextEdit::singleline(&mut guide.search)
        .hint_text("Search the help")
        .align(egui::Align2::LEFT_CENTER);
    if ui.put(side(0.0, FIELD_HEIGHT), field).changed() {
        guide.article = None;
    }
    let mut top = FIELD_HEIGHT + GAP;
    for topic in Topic::all() {
        let name = topic.name();
        let rect = side(top, LINE_HEIGHT - 2.0);
        top += LINE_HEIGHT;
        let response = ui.interact(rect, Id::unique(("help topic", &name)), Sense::click());
        let selected = guide.search.is_empty() && guide.topic == topic;
        line(ui, rect, &name, selected, response.hovered());
        if response.clicked() {
            guide.topic = topic;
            guide.article = None;
            guide.search.clear();
        }
    }
    let buttons = [("Take the tour", Wish::Lesson(0)), ("Explain a control", Wish::Explain)];
    top += GAP;
    for (text, asked) in buttons {
        let rect = side(top, 22.0);
        top += 28.0;
        if text_button(ui, rect, Id::unique(("help button", text)), text).clicked() {
            wish = Some(asked);
        }
    }
    let switches = side(top, 50.0);
    ui.scope_builder(UiBuilder::new().max_rect(switches), |ui| {
        let small = |text: &str| RichText::new(text).font(theme::small());
        let tips = ui.checkbox(&mut guide.settings.tooltips, small("Tooltips"));
        let marks = ui.checkbox(&mut guide.settings.highlights, small("Moving highlights"));
        if tips.changed() || marks.changed() {
            guide.save();
        }
    });

    let page = Rect::from_min_max(pos2(area.left() + SIDE_WIDTH + GAP, area.top()), area.max);
    ui.painter().rect_filled(page, theme::CORNER, theme::CARD);
    ui.scope_builder(UiBuilder::new().max_rect(page.shrink(14.0)), |ui| {
        ScrollArea::vertical().id_salt("help").auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let words = guide.search.trim();
            let heading = if words.is_empty() {
                guide.topic.name()
            } else {
                format!("Results for \"{words}\"")
            };
            ui.label(RichText::new(heading).font(theme::title()).color(theme::TEXT));
            let lessons = LESSONS.iter().enumerate().filter(|(_, lesson)| {
                let text = format!("tutorial {} {}", lesson.name, lesson.about).to_lowercase();
                match words {
                    "" => guide.topic == Topic::Tutorials,
                    _ => words.to_lowercase().split_whitespace().all(|word| text.contains(word)),
                }
            });
            let mut found = false;
            for (index, lesson) in lessons {
                found = true;
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let done = guide.settings.done.iter().any(|name| name == lesson.name);
                    if ui.button(if done { "Repeat" } else { "Start" }).clicked() {
                        wish = Some(Wish::Lesson(index));
                    }
                    let name = if done {
                        format!("{} (done)", lesson.name)
                    } else {
                        lesson.name.to_owned()
                    };
                    ui.label(RichText::new(name).font(theme::heading()).color(theme::TEXT));
                });
                paragraph(ui, lesson.about);
            }
            for article in articles() {
                let is_shown = if words.is_empty() {
                    article.topic == guide.topic
                } else {
                    article.holds(words)
                };
                if is_shown {
                    found = true;
                    draw_article(ui, article, guide.article.as_deref() == Some(&article.title));
                }
            }
            if !found {
                paragraph(ui, "Nothing found. Try a shorter word, or the name of a knob.");
            }
        });
    });
    wish
}

fn draw_article(ui: &mut Ui, article: &Article, is_open: bool) {
    let title = RichText::new(&article.title).font(theme::heading()).color(theme::TEXT);
    let salt = ("article", &article.title, is_open);
    CollapsingHeader::new(title).id_salt(salt).default_open(is_open).show(ui, |ui| {
        paragraph(ui, article.text);
        for (label, hint) in &article.controls {
            let name = RichText::new(*label).font(theme::value()).color(theme::ACCENT);
            CollapsingHeader::new(name).id_salt((&article.title, label)).show(ui, |ui| {
                paragraph(ui, hint);
                paragraph(ui, help::more(&article.title, label));
            });
        }
    });
}

pub fn paragraph(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::value()).color(theme::TEXT_WEAK));
}
