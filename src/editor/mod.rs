mod browser;
mod cards;
mod chain;
mod compare;
mod controls;
mod curve;
mod echoes;
mod faces;
mod files;
mod guide;
mod help;
mod keys;
mod lessons;
mod level;
mod looper;
mod manual;
mod meters;
pub mod mix;
mod modulation;
mod ranges;
mod shortcuts;
mod spectrum;
mod squeeze;
mod start;
mod steps;
mod tab_page;
pub mod takes;
#[cfg(test)]
mod tests;
mod theme;
mod threshold;
mod timing;
mod triggers;
mod tuner;
mod zoom;

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use egui::{self, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::TrackInfo;
use nice_plug_egui::{
    EguiEditor, EguiEditorState, EguiNiceSettings, Frame, NiceEguiApp, RepaintNotifier, baseview,
    create_egui_editor,
};

use crate::cost;
use crate::dsp::catch::News;
use crate::dsp::modulation::Source;
use crate::dsp::triggers::OnLayer;
use crate::dsp::{LAYERS, Stage};
use crate::library::{self, Library, Sound};
use crate::mix::Tracks;
use crate::modulation::source_name;
use crate::params::{EightfoldParams, LayerParams, Link};
use crate::pedal::Press;
use crate::takes::jam::Meter;
use browser::{Browser, EffectMenus, Request};
use cards::{CARD_HEIGHT, Card};
use chain::{Chain, color_of};
use compare::Compare;
use controls::{Control, Hand, Kind, Notes, Origin, Panel, arrow, cut_text, text_button};
use files::Picker;
use guide::Guide;
use meters::Bars;
pub use meters::Meters;
use mix::MixTable;
use start::Wish;
use tab_page::TabPage;
use timing::TimingPage;
use tuner::{Needle, TunerPage};

const MARGIN: f32 = 12.0;
const GAP: f32 = 10.0;
const HEADER_HEIGHT: f32 = 40.0;
/// The strip with every layer's place in the mix, below the header.
const LAYERS_HEIGHT: f32 = 34.0;
/// With the shortcuts below it.
const STRIPS_HEIGHT: f32 = LAYERS_HEIGHT + GAP / 2.0 + shortcuts::HEIGHT;
/// Explains what the pointer rests on, below the page.
const FOOTER_HEIGHT: f32 = 24.0;
const ROW_WIDTH: f32 = 1120.0;
/// The card for what was just played, below the looper.
const JAM_HEIGHT: f32 = 84.0;
/// How many sounds a pedal can go on by between two frames.
const MOST_STEPS: u32 = 8;
/// Room for three rows of cards.
const PAGE_HEIGHT: f32 = 3.0 * CARD_HEIGHT + 2.0 * GAP;
/// Around the name on a tab.
const TAB_SPACE: f32 = 16.0;

pub const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(
    2.0 * MARGIN + ROW_WIDTH,
    MARGIN + HEADER_HEIGHT + STRIPS_HEIGHT + GAP + PAGE_HEIGHT + GAP + FOOTER_HEIGHT,
);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Chain,
    Levels,
    Motion,
    Triggers,
}

/// What a card outside the chain can be about.
#[derive(Clone, Copy)]
enum Item {
    Trim,
    /// The frequencies each layer hears.
    Ranges,
    Limiter,
    AutoLevel,
    /// The first or second LFO.
    Lfo(usize),
    Envelope,
    Note,
    Macros,
    Trigger(usize),
}

impl Item {
    /// The one source it is about, if it is.
    fn source(self) -> Option<Source> {
        match self {
            Item::Lfo(0) => Some(Source::Lfo1),
            Item::Lfo(_) => Some(Source::Lfo2),
            Item::Envelope => Some(Source::Envelope),
            Item::Note => Some(Source::Note),
            Item::Trigger(index) => Some(Source::ALL[Source::Trigger1 as usize + index]),
            Item::Trim | Item::Ranges | Item::Limiter | Item::AutoLevel | Item::Macros => None,
        }
    }
}

impl Page {
    const ALL: [Page; 4] = [Page::Chain, Page::Levels, Page::Motion, Page::Triggers];

    fn name(self) -> &'static str {
        match self {
            Page::Chain => "Chain",
            Page::Levels => "Levels",
            Page::Motion => "Motion",
            Page::Triggers => "Triggers",
        }
    }

    fn color(self) -> Color32 {
        match self {
            Page::Chain => theme::ACCENT,
            Page::Levels => Group::Dynamics.color(),
            Page::Motion | Page::Triggers => theme::MOTION,
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Page::Chain => "The effects of the layer, in the order they play.",
            Page::Levels => {
                "Sets the gain for your guitar, what each layer hears of it, and the limiter at the end."
            }
            Page::Motion => "What moves knobs for you: waves, your playing and macros.",
            Page::Triggers => "Switch effects by how and what you play.",
        }
    }

    /// The page's cards, row by row.
    fn rows(self) -> &'static [&'static [Item]] {
        use Item::{AutoLevel, Envelope, Lfo, Limiter, Macros, Note, Ranges, Trigger, Trim};
        match self {
            // It has tiles of its own.
            Page::Chain => &[],
            Page::Levels => &[&[Trim], &[Ranges], &[AutoLevel, Limiter]],
            // What they move goes below them.
            Page::Motion => &[&[Lfo(0), Lfo(1), Envelope, Note], &[Macros]],
            Page::Triggers => &[&[Trigger(0)], &[Trigger(1)], &[Trigger(2)]],
        }
    }
}

/// How the effects are grouped in the list, each group in its own colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Dynamics,
    Drive,
    Modulation,
    Rhythm,
    Space,
    Synth,
    Routing,
}

impl Group {
    const ALL: [Group; 7] = [
        Group::Dynamics,
        Group::Drive,
        Group::Modulation,
        Group::Rhythm,
        Group::Space,
        Group::Synth,
        Group::Routing,
    ];

    fn name(self) -> &'static str {
        match self {
            Group::Dynamics => "Dynamics",
            Group::Drive => "Drive",
            Group::Modulation => "Modulation",
            Group::Rhythm => "Rhythm",
            Group::Space => "Space",
            Group::Synth => "Synth",
            Group::Routing => "Routing",
        }
    }

    fn color(self) -> Color32 {
        match self {
            Group::Dynamics => Color32::from_rgb(0x4f, 0xc8, 0xcc),
            Group::Drive => Color32::from_rgb(0xf5, 0x9e, 0x4c),
            Group::Modulation => Color32::from_rgb(0xb0, 0x8c, 0xf5),
            Group::Rhythm => Color32::from_rgb(0xec, 0xcb, 0x55),
            Group::Space => Color32::from_rgb(0x69, 0xa8, 0xf8),
            Group::Synth => Color32::from_rgb(0x73, 0xd1, 0x7e),
            Group::Routing => Color32::from_rgb(0xf0, 0x84, 0x9c),
        }
    }

    fn stages(self) -> &'static [Stage] {
        use Stage::*;
        match self {
            Group::Dynamics => &[Gate, Eq, Compressor, Sustainer],
            Group::Drive => &[Drive, Amp, Crusher, Cabinet],
            Group::Modulation => &[Wah, RingMod, Modulator, Tremolo],
            Group::Rhythm => &[Sequencer, Glitch],
            Group::Space => &[Delay, Reverb, Width],
            Group::Synth => &[Acoustic, Pitch, Autotune, Swell, SynthVoice, Vocoder],
            Group::Routing => &[Split, Return],
        }
    }
}

pub struct EightfoldEditor {
    params: Arc<EightfoldParams>,
    meters: Arc<Meters>,
    bars: Bars,
    needle: Needle,
    tuner: TunerPage,
    timing: TimingPage,
    tab: TabPage,
    start: start::StartPage,
    loop_saver: looper::Saver,
    /// Whether the looper is in place of a page.
    loops: bool,
    /// Whether the mix between tracks is.
    shows_tracks: bool,
    tracks: MixTable,
    page: Page,
    chain: Chain,
    notes: Notes,
    guide: Guide,
    /// The layer whose effects the pages show.
    layer: usize,
    library: Library,
    browser: Browser,
    compare: Compare,
    picker: Picker,
    /// Whether the warning that they need too much was hidden, until that is over.
    hides_strain: bool,
    /// Why the last sound could not be saved or deleted, or empty.
    notice: String,
    /// Only there while the window is open.
    host: Option<GuiContext>,
}

pub fn create(
    params: Arc<EightfoldParams>,
    meters: Arc<Meters>,
    state: Arc<EguiEditorState>,
    repaint: RepaintNotifier,
) -> Option<EguiEditor<EightfoldEditor>> {
    let track = params.track.clone();
    let editor = EightfoldEditor {
        params,
        meters,
        bars: Bars::default(),
        needle: Needle::default(),
        tuner: TunerPage::default(),
        timing: TimingPage::default(),
        tab: TabPage::default(),
        start: start::StartPage::default(),
        loop_saver: looper::Saver::default(),
        loops: false,
        shows_tracks: false,
        tracks: MixTable::new(track, Tracks::shared()),
        page: Page::default(),
        chain: Chain::default(),
        notes: Notes::default(),
        guide: Guide::default(),
        layer: 0,
        library: Library::open(library::default_folder()),
        browser: Browser::default(),
        compare: Compare::default(),
        picker: Picker::default(),
        hides_strain: false,
        notice: String::new(),
        host: None,
    };
    create_egui_editor(state, repaint, EguiNiceSettings::new().with_tile("Mercy Suite"), editor)
}

impl NiceEguiApp for EightfoldEditor {
    fn build(
        &mut self,
        context: egui::Context,
        host: GuiContext,
        _frame: &mut Frame,
    ) -> Result<(), baseview::HandlerError> {
        theme::apply(&context);
        // Only the sizes in the footer's menu fit the window to them.
        context.options_mut(|options| options.zoom_with_keyboard = false);
        context.set_zoom_factor(zoom::read());
        self.host = Some(host);
        self.library.refresh();
        self.guide.load();
        self.tuner.load();
        self.timing.load();
        self.tab.load();
        self.start.load();
        self.browser.load();
        Ok(())
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame) {
        if let Some(host) = self.host.clone() {
            self.draw(ui, &host);
        }
        if frame.baseview_window().has_focus()
            && !ui.input(|input| input.pointer.any_down())
            && !ui.ctx().egui_wants_keyboard_input()
        {
            return_keyboard_focus();
        }
    }

    fn track_info_changed(&mut self, info: TrackInfo) {
        self.params.track.tell_name(info.name());
    }

    fn editor_closed(&mut self) {
        self.meters.listen(false);
        self.meters.watch(None);
        self.meters.compare(None);
        self.meters.silence(false);
        self.host = None;
    }
}

/// The window framework takes the keyboard on every click and then swallows all keys, so the space
/// bar would no longer start and stop the DAW. Only the text fields need the keyboard, while in use.
#[cfg(windows)]
fn return_keyboard_focus() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
    use windows_sys::Win32::UI::WindowsAndMessaging::GetParent;

    // SAFETY: runs on the window's own thread, and only passes on handles Windows just returned.
    unsafe {
        let parent = GetParent(GetFocus());
        if !parent.is_null() {
            SetFocus(parent);
        }
    }
}

/// Elsewhere unused keys reach the DAW by themselves.
#[cfg(not(windows))]
fn return_keyboard_focus() {}

impl EightfoldEditor {
    fn draw(&mut self, ui: &mut Ui, host: &GuiContext) {
        let seconds = ui.input(|input| input.stable_dt);
        self.bars.update(&self.meters, &self.params, seconds);
        self.needle.update(&self.meters, seconds, self.tuner.reference as f32);
        self.params.report.reference.store(self.tuner.reference as f32, Ordering::Relaxed);
        // The browser and the guide cover the page, and a note is hard to miss while they do.
        self.tuner.is_open &= !self.browser.is_open && !self.guide.is_open;
        self.loops &= !self.browser.is_open && !self.guide.is_open && !self.tuner.is_open;
        self.shows_tracks &= !self.browser.is_open && !self.guide.is_open;
        self.shows_tracks &= !self.tuner.is_open && !self.loops;
        self.tab.is_open &= !self.browser.is_open && !self.guide.is_open && !self.shows_tracks;
        self.tab.is_open &= !self.tuner.is_open && !self.loops;
        self.meters.timing.delay_ms.store(self.timing.delay_ms.unwrap_or(0.0), Ordering::Relaxed);
        self.meters.silence(self.tuner.is_muting());
        let is_timing = self.tuner.is_open && self.tuner.shows_timing;
        self.meters.timing.want(is_timing);
        let click = if is_timing { self.timing.click_gain() } else { 0.0 };
        self.meters.timing.click.store(click, Ordering::Relaxed);
        self.hides_strain &= self.bars.is_strained;
        let steps = self.meters.take_steps();
        for _ in 0..steps.unsigned_abs().min(MOST_STEPS) {
            self.step(steps > 0, host);
        }
        let asked = self.meters.take_favourite();
        if let Some(index) =
            asked.and_then(|place| self.browser.favourites.sounds(&self.library).nth(place))
        {
            self.handle(Some(Request::Load(index)), host);
        }
        if self.bars.are_moving() || self.needle.is_showing() {
            ui.request_repaint();
        }
        let covered = self.is_covered();
        let shows_sources = matches!(self.page, Page::Motion | Page::Triggers) && !covered;
        self.meters.watch(shows_sources.then_some(self.layer));
        if covered {
            self.notes.connecting.set(None);
        }
        self.chain.track(&self.params, ui.input(|input| input.time));
        self.notes.start(self.guide.explains);

        let window = ui.max_rect();
        ui.painter().rect_filled(window, 0.0, theme::BACKGROUND);
        self.draw_header(ui, host, window.min + Vec2::splat(MARGIN));

        let strip = window.min + vec2(MARGIN, MARGIN + HEADER_HEIGHT);
        self.draw_layers(ui, host, strip);

        let top_left = strip + vec2(0.0, STRIPS_HEIGHT + GAP);
        let request = if self.guide.is_open {
            if let Some(wish) = manual::draw(ui, &mut self.guide, top_left) {
                self.guide.grant(wish);
            }
            None
        } else if self.browser.is_open {
            let (library, notice) = (&self.library, &self.notice);
            let bars = &self.bars;
            self.browser.draw(
                ui,
                library,
                &self.params,
                self.layer,
                bars,
                &self.notes,
                notice,
                top_left,
            )
        } else if self.tuner.is_open {
            let page = Rect::from_min_size(top_left, vec2(ROW_WIDTH, PAGE_HEIGHT));
            if self.tuner.shows_timing {
                self.timing.draw(ui, &self.notes, &self.meters.timing, page);
            } else {
                self.tuner.draw(ui, &self.notes, &self.needle, page);
            }
            self.tuner.draw_turn(ui, &self.notes, page);
            None
        } else if self.loops {
            let page = Rect::from_min_size(top_left, vec2(ROW_WIDTH, PAGE_HEIGHT));
            let hand = Hand { host, params: &self.params, notes: &self.notes, for_copy: false };
            let own = &self.params.looper;
            if self.picker.is_open() {
                let before = own.file.path();
                self.picker.draw(ui, hand, top_left);
                if own.file.path() != before {
                    own.control.play_opened();
                }
            } else {
                let panel = Panel { ui, hand, color: theme::ACCENT, on: true };
                let (looper, catch) = page.split_top_bottom_at_y(page.bottom() - JAM_HEIGHT);
                if looper::draw(
                    &panel,
                    looper.with_max_y(looper.bottom() - GAP),
                    own,
                    &mut self.loop_saver,
                ) {
                    looper::pick(&mut self.picker, own);
                }
                self.draw_catch(ui, host, catch);
            }
            None
        } else if self.tab.is_open {
            let page = Rect::from_min_size(top_left, vec2(ROW_WIDTH, PAGE_HEIGHT));
            let tuning = self.tuner.instrument();
            let wish = self.tab.draw(ui, &self.notes, &self.meters, tuning, page);
            if let Some(tab_page::Wish::Tuning(index)) = wish {
                self.tuner.choose_instrument(index);
            }
            None
        } else if self.shows_tracks {
            self.draw_tracks(ui, host, Rect::from_min_size(top_left, vec2(ROW_WIDTH, PAGE_HEIGHT)));
            None
        } else if self.is_starting() {
            let page = Rect::from_min_size(top_left, vec2(ROW_WIDTH, PAGE_HEIGHT));
            let hand = Hand { host, params: &self.params, notes: &self.notes, for_copy: false };
            let wish = self.start.draw(ui, hand, &self.meters, page);
            self.grant(wish)
        } else {
            self.draw_page(ui, host, top_left)
        };
        let is_starting = self.is_starting();
        let hand = Hand { host, params: &self.params, notes: &self.notes, for_copy: false };
        self.start.follow_gain(ui, hand, is_starting);
        if self.notes.edited.get() && !is_starting && !covered {
            self.params.is_new.store(false, Ordering::Relaxed);
        }
        if let Some(hint) = self.guide.hint() {
            self.notes.hint.set(hint);
        }
        self.draw_shortcuts(ui, host, strip + vec2(0.0, LAYERS_HEIGHT + GAP / 2.0));
        self.draw_footer(ui, host, top_left + vec2(0.0, PAGE_HEIGHT + GAP / 2.0));
        // It looks at the whole window, and may turn to another page.
        let mut guide = std::mem::take(&mut self.guide);
        guide.draw(self, ui);
        self.guide = guide;
        self.handle(request, host);
        self.meters.compare(self.compare.playing(self.layer));
    }

    /// Whether something shows in place of the page.
    fn is_covered(&self) -> bool {
        let is_open = self.browser.is_open || self.guide.is_open || self.tuner.is_open;
        is_open || self.loops || self.shows_tracks || self.tab.is_open
    }

    /// Whether the first page shows in place of the chain.
    fn is_starting(&self) -> bool {
        self.start.is_wanted
            && self.page == Page::Chain
            && self.params.is_new.load(Ordering::Relaxed)
    }

    fn grant(&mut self, wish: Option<Wish>) -> Option<Request> {
        match wish? {
            Wish::Tune => {
                if !self.meters.is_tuning() {
                    self.meters.toggle_tuner();
                }
                self.tuner.show(true);
                return None;
            }
            Wish::Never => self.start.never_again(),
            Wish::Skip | Wish::Sound(_) => {}
        }
        self.meters.listen(false);
        self.params.is_new.store(false, Ordering::Relaxed);
        let Some(Wish::Sound(name)) = wish else { return None };
        self.library.find(name).map(Request::Load)
    }

    /// Shows a page in place of anything else.
    fn go_to(&mut self, page: Page) {
        self.page = page;
        self.browser.is_open = false;
        self.tuner.is_open = false;
        self.loops = false;
        self.shows_tracks = false;
        self.tab.is_open = false;
        self.picker.close();
        self.chain.leave_subchain(self.layer);
    }

    fn draw_page(
        &mut self,
        ui: &mut Ui,
        host: &GuiContext,
        top_left: egui::Pos2,
    ) -> Option<Request> {
        let params = &*self.params;
        let hand = Hand { host, params, notes: &self.notes, for_copy: false };
        let menus = EffectMenus {
            library: &self.library,
            layer: &params.layers[self.layer],
            notice: &self.notice,
            request: RefCell::new(None),
        };
        if self.picker.is_open() {
            self.picker.draw(ui, hand, top_left);
            return None;
        }
        if self.page == Page::Chain {
            self.chain.draw(ui, hand, self.layer, &menus, &self.bars, top_left);
            return menus.request.into_inner();
        }

        // Another page ends it, and only a button on this one starts it again.
        self.notes.connecting.set(None);
        for (index, row) in self.page.rows().iter().enumerate() {
            let cards: Vec<Card> = row.iter().map(|item| self.card(*item)).collect();
            // Every row fills the page, shared out by how much each card has to show.
            let total: usize = cards.iter().map(Card::places).sum();
            let room = ROW_WIDTH - (cards.len() - 1) as f32 * GAP;
            let mut corner = top_left + vec2(0.0, index as f32 * (CARD_HEIGHT + GAP));
            for (item, card) in row.iter().zip(cards) {
                let width = room * card.places() as f32 / total as f32;
                let rect = Rect::from_min_size(corner, vec2(width, CARD_HEIGHT));
                let room = card.draw(ui, hand, rect, 1);
                if matches!(item, Item::Macros) {
                    modulation::draw_macros(ui, hand, room);
                } else if let Some(source) = item.source() {
                    modulation::draw_source(ui, hand, room, source, self.meters.source(source));
                }
                if matches!(item, Item::Trim) {
                    if params.tempo.follow.value() {
                        let tempo = self.meters.tempo();
                        let text =
                            tempo.map_or("Listening...".to_owned(), |x| format!("{x:.0} BPM"));
                        let (align, font) = (Align2::RIGHT_CENTER, theme::value());
                        let place = room.right_center() - vec2(4.0, 0.0);
                        ui.painter().text(place, align, text, font, theme::TEXT);
                    }
                    level::draw(ui, hand, card.aside(rect), &self.meters, &params.trim.gain);
                }
                if let Item::Lfo(index) = item {
                    let sources = &self.shown().sources;
                    let lfo = [&sources.lfo1, &sources.lfo2][*index];
                    let panel = Panel { ui, hand, color: theme::MOTION, on: true };
                    steps::lfo(&panel, card.aside(rect), lfo);
                }
                if matches!(item, Item::AutoLevel) {
                    level::draw_found(ui, card.aside(rect), &params.auto_level);
                }
                if matches!(item, Item::Ranges) {
                    ranges::draw(ui, card.aside(rect), params);
                }
                if let Item::Trigger(index) = item {
                    let trigger = self.shown().triggers.all()[*index];
                    let sight = self.meters.trigger(*index);
                    triggers::draw(ui, hand, card.aside(rect), *index, trigger, sight);
                }
                corner.x += width + GAP;
            }
        }
        let request = menus.request.into_inner();
        if self.page == Page::Motion {
            let below = top_left + vec2(0.0, 2.0 * (CARD_HEIGHT + GAP));
            let pitch = self.meters.source(Source::Pitch);
            modulation::draw_list(ui, hand, self.layer, pitch, below);
        }
        if self.notes.connecting.get().is_some() {
            self.go_to(Page::Chain);
        }
        request
    }

    fn card(&self, item: Item) -> Card<'_> {
        let params = &*self.params;
        let color = self.page.color();
        match item {
            Item::Limiter => Card::limiter(&params.limiter, self.bars.limiter_db),
            _ => {
                let sources = &self.shown().sources;
                let (name, help, face) = match item {
                    Item::Lfo(0) => ("LFO 1", &help::LFO, faces::lfo(&sources.lfo1)),
                    Item::Lfo(_) => ("LFO 2", &help::LFO, faces::lfo(&sources.lfo2)),
                    Item::Envelope => {
                        ("Envelope", &help::ENVELOPE, faces::follower(&sources.follower))
                    }
                    Item::Note => ("Note", &help::NOTE, faces::note(&sources.note)),
                    Item::Macros => ("Macros", &help::MACROS, faces::macros(&params.macros)),
                    Item::Trigger(index) => {
                        let source = Source::ALL[Source::Trigger1 as usize + index];
                        let trigger = self.shown().triggers.all()[index];
                        (source_name(source), &help::TRIGGER, faces::trigger(trigger))
                    }
                    Item::AutoLevel => {
                        ("Auto level", &help::AUTO_LEVEL, faces::auto_level(&params.auto_level))
                    }
                    Item::Ranges => ("Layer ranges", &help::RANGES, faces::ranges(params)),
                    _ => ("Trim", &help::TRIM, faces::trim(params)),
                };
                Card {
                    name: name.to_owned(),
                    color,
                    help,
                    power: matches!(item, Item::AutoLevel).then_some(&params.auto_level.on),
                    face,
                    moves: Vec::new(),
                    reduction_db: None,
                    menu: None,
                }
            }
        }
    }

    fn draw_footer(&mut self, ui: &Ui, host: &GuiContext, top_left: egui::Pos2) {
        let footer = Rect::from_min_size(top_left, vec2(ROW_WIDTH, FOOTER_HEIGHT));
        let load = Rect::from_min_size(
            pos2(footer.right() - 190.0, footer.top()),
            vec2(110.0, FOOTER_HEIGHT),
        );
        let size = Rect::from_min_max(pos2(footer.right() - 70.0, footer.top()), footer.max);
        self.bars.draw_load(ui, load);
        self.notes.note(
            load,
            ui.rect_contains_pointer(load),
            Kind::Button,
            "CPU",
            "How much of the time it has the plugin needs to make its sound. Turns red when \
             it risks dropouts.",
            None,
        );
        zoom::draw(ui, &self.notes, size);
        let catch =
            Rect::from_min_size(pos2(load.left() - 96.0, footer.top()), vec2(84.0, FOOTER_HEIGHT));
        let control = &self.params.catch;
        let seconds = control.seconds();
        let caught = format!("Catch {}:{:02}", seconds as u32 / 60, seconds as u32 % 60);
        let response = text_button(ui, catch, egui::Id::unique("catch"), &caught);
        self.notes.point(&response, Kind::Button, "Catch", help::CATCH);
        self.offer_to_pedal(&response, Press::Catch, host);
        if response.clicked() {
            self.catch();
        }
        if self.bars.is_strained && !self.hides_strain {
            self.draw_strain(
                ui,
                Rect::from_min_max(footer.min, pos2(catch.left() - 12.0, footer.max.y)),
            );
            return;
        }
        if let Some(source) = self.notes.connecting.get() {
            self.draw_connecting(
                ui,
                Rect::from_min_max(footer.min, pos2(catch.left() - 12.0, footer.max.y)),
                source,
            );
            return;
        }
        let text = footer.min + vec2(2.0, 4.0);
        let room = catch.left() - text.x - 12.0;
        match control.news() {
            Some(news) => {
                let place = Rect::from_min_size(footer.min, vec2(room, FOOTER_HEIGHT));
                self.draw_catch_news(ui, place, news);
            }
            None => match self.params.report.news() {
                Some(news) => {
                    let place = Rect::from_min_size(footer.min, vec2(room, FOOTER_HEIGHT));
                    let response = ui.interact(place, egui::Id::unique("report"), Sense::click());
                    let hint = "What was wrong with the last recording. Click to hide it.";
                    self.notes.point(&response, Kind::Button, "Take report", hint);
                    if response.clicked() {
                        self.params.report.dismiss();
                    }
                    cut_text(ui, text, room, &news, theme::WARNING);
                }
                None => cut_text(ui, text, room, self.notes.hint.get(), theme::TEXT_WEAK),
            },
        }
    }

    fn catch(&self) {
        // It sets memory aside, which would hold up the window for a moment.
        let control = self.params.catch.clone();
        std::thread::spawn(move || control.ask());
    }

    /// Makes the tab of a jam, on the page for tabs.
    fn write_tab(&mut self, jam: &std::path::Path, meter: Option<Meter>) {
        self.go_to(self.page);
        self.guide.is_open = false;
        self.tab.is_open = true;
        let (meters, jam) = (self.meters.clone(), jam.to_owned());
        std::thread::spawn(move || meters.tab.open_jam(&jam, meter));
    }

    /// Saves what was just played, with all there is to choose about it in sight.
    fn draw_catch(&mut self, ui: &Ui, host: &GuiContext, rect: Rect) {
        let control = &self.params.catch;
        let painter = ui.painter();
        painter.rect_filled(rect, theme::CORNER, theme::CARD);
        let left = rect.left() + 24.0;
        let write = |x: f32, y: f32, text: &str, font, color| {
            painter.text(pos2(x, rect.top() + y), Align2::LEFT_CENTER, text, font, color);
        };
        write(left, 20.0, "Just played something good?", theme::heading(), theme::TEXT);
        let seconds = control.seconds();
        let place = |x: f32, width: f32| {
            Rect::from_min_size(pos2(left + x, rect.top() + 40.0), vec2(width, 30.0))
        };
        let name = format!("Save the last {}:{:02}", seconds as u32 / 60, seconds as u32 % 60);
        let response = text_button(ui, place(0.0, 170.0), egui::Id::unique("catch card"), &name);
        self.notes.point(&response, Kind::Button, "Save", help::CATCH);
        self.offer_to_pedal(&response, Press::Catch, host);
        if response.clicked() {
            self.catch();
        }

        write(left + 210.0, 20.0, "Save it as", theme::small(), theme::TEXT_WEAK);
        let choices =
            [("Guitar only", false, 210.0, 100.0), ("Guitar + effects", true, 316.0, 130.0)];
        for (name, has_effects, x, width) in choices {
            let place = place(x, width);
            if control.has_effects() == has_effects {
                painter.rect_filled(place, 4.0, theme::ACCENT.gamma_multiply(0.3));
            }
            let response = text_button(ui, place, egui::Id::unique(("catch as", name)), name);
            let hint = if has_effects {
                "Saves two files: the plain guitar, and the sound with all effects. From the next catch on."
            } else {
                "Saves only the plain guitar, which takes half the memory. From the next catch on."
            };
            self.notes.point(&response, Kind::Button, name, hint);
            if response.clicked() {
                control.choose_effects(has_effects);
            }
        }

        let x = 486.0;
        let last = control.jam();
        let file = last.as_ref().and_then(|jam| jam.file.as_deref());
        let title = match file.and_then(std::path::Path::file_name) {
            Some(name) => format!("Last one: {}", name.to_string_lossy()),
            None => "Nothing saved yet since the project was opened.".to_owned(),
        };
        let room = rect.right() - left - x - 20.0;
        cut_text(ui, pos2(left + x, rect.top() + 13.0), room, &title, theme::TEXT_WEAK);
        if let (Some(file), Some(jam)) = (file, &last) {
            let response =
                text_button(ui, place(x, 120.0), egui::Id::unique("jam tab"), "Make tab");
            let hint =
                "Shows its single notes as tab. The rhythm only fits if you played to the tempo.";
            self.notes.point(&response, Kind::Button, "Make tab", hint);
            if response.clicked() {
                self.write_tab(file, jam.jam.flatten());
            }
            let response = text_button(
                ui,
                place(x + 128.0, 120.0),
                egui::Id::unique("jam file"),
                "Show files",
            );
            let hint = "Shows it in its folder. Drag it into Reaper or Guitar Pro from there.";
            self.notes.point(&response, Kind::Button, "Show files", hint);
            if response.clicked() {
                crate::files::reveal(file);
            }
        }
        ui.request_repaint();
    }

    /// Says what became of a catch, with buttons for what comes next.
    fn draw_catch_news(&mut self, ui: &Ui, rect: Rect, news: News) {
        let mut right = rect.right();
        let mut button = |name: &'static str, hint: &'static str| {
            let place =
                Rect::from_min_size(pos2(right - 76.0, rect.top()), vec2(76.0, FOOTER_HEIGHT));
            right = place.left() - 6.0;
            let response = text_button(ui, place, egui::Id::unique(("catch news", name)), name);
            self.notes.point(&response, Kind::Button, name, hint);
            response.clicked()
        };
        if let Some(file) = &news.file {
            let hint = "Shows it in its folder. Drag it into Reaper or Guitar Pro from there.";
            if button("Show file", hint) {
                crate::files::reveal(file);
            }
            let hint =
                "Shows its single notes as tab. The rhythm only fits if you played to the tempo.";
            if let Some(meter) = news.jam
                && button("Make tab", hint)
            {
                self.write_tab(file, meter);
            }
        }
        let room = right - rect.left() - 14.0;
        cut_text(ui, rect.min + vec2(2.0, 4.0), room, &news.text, theme::ACCENT);
        ui.request_repaint();
    }

    /// Says what clicks do while a source is being connected, and ends it.
    fn draw_connecting(&self, ui: &Ui, rect: Rect, source: Source) {
        ui.painter().rect_filled(rect, 4.0, theme::MOTION.gamma_multiply(0.2));
        ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, theme::MOTION), StrokeKind::Inside);
        let text = format!(
            "Connecting {}: click a knob or switch to connect it or let it go, drag a knob to set how far.",
            source_name(source)
        );
        let done = Rect::from_min_max(pos2(rect.right() - 74.0, rect.top()), rect.max).shrink(2.0);
        let place = rect.min + vec2(8.0, 4.0);
        cut_text(ui, place, done.left() - place.x - 8.0, &text, theme::TEXT);
        if text_button(ui, done, egui::Id::unique("connected"), "Done").clicked() {
            self.notes.connecting.set(None);
        }
    }

    /// Warns that the effects need more than there is, and leaves it to the player what to do. Never
    /// says more than fits, and nothing is ever switched off for it.
    fn draw_strain(&mut self, ui: &Ui, rect: Rect) {
        ui.painter().rect_filled(rect, 4.0, theme::WARNING.gamma_multiply(0.15));
        let playing = cost::playing(&self.params);
        let name = |layer: usize, link: &Link| {
            let names = chain::all_names(&self.params, layer);
            names
                .into_iter()
                .find(|(other, _)| other == link)
                .map_or(String::new(), |(_, name)| name)
        };
        let heaviest = playing
            .iter()
            .take(2)
            .map(|(layer, link, _)| format!("{} (layer {})", name(*layer, link), layer + 1));
        let heaviest = heaviest.collect::<Vec<_>>().join(", ");
        let text =
            format!("Close to what this computer can do, so it may crackle. Heaviest: {heaviest}");
        let button = |index: f32| {
            let left = rect.right() - 74.0 * (index + 1.0);
            Rect::from_min_size(pos2(left, rect.top()), vec2(74.0, rect.height())).shrink(2.0)
        };
        let place = rect.min + vec2(8.0, 4.0);
        cut_text(ui, place, button(1.0).left() - place.x - 8.0, &text, theme::TEXT);
        let show = text_button(ui, button(1.0), egui::Id::unique("strain show"), "Show me");
        self.notes.point(
            &show,
            Kind::Button,
            "Show me",
            "Goes to the heaviest effect. Nothing is switched off.",
        );
        let hide = text_button(ui, button(0.0), egui::Id::unique("strain hide"), "Hide");
        self.notes.point(&hide, Kind::Button, "Hide", "Hides this until it gets too much again.");
        if hide.clicked() {
            self.hides_strain = true;
        }
        if let Some((layer, link, _)) = playing.into_iter().next().filter(|_| show.clicked()) {
            self.go_to(Page::Chain);
            self.guide.is_open = false;
            self.layer = layer;
            self.chain.select(&self.params, layer, link);
        }
    }

    fn handle(&mut self, request: Option<Request>, host: &GuiContext) {
        let Some(request) = request else { return };
        self.notes.edited.set(true);
        self.notice.clear();
        let params = &*self.params;
        let hand = Hand { host, params, notes: &self.notes, for_copy: false };
        let layer = &params.layers[self.layer];
        match request {
            Request::Load(index) => {
                let sound = &self.library.sounds[index];
                self.meters.change_sound(self.layer);
                play(&mut self.chain, hand, self.layer, sound, &sound.effects(layer));
            }
            Request::Add(index) => {
                let sound = &self.library.sounds[index];
                let sources = sound.added_sources(params, self.layer);
                let targets = sound.added_targets(params, self.layer);
                let copies = params.copies(self.layer).len();
                sound.add_chain(params, self.layer);
                let changes_chain = targets.changes_files()
                    || params.copies(self.layer).len() != copies
                    || !sound.assignments().is_empty();
                let name = match params.sound_name(self.layer) {
                    before if before.is_empty() => sound.name.clone(),
                    before if before.split(" + ").any(|part| part == sound.name) => before,
                    before => format!("{before} + {}", sound.name),
                };
                params.set_sound_name(self.layer, name);
                library::apply(&targets, host);
                library::apply(&sources, host);
                if changes_chain {
                    hand.mark_edit();
                }
            }
            Request::SetEffect(Link::First(_), targets) => {
                let changes_files = targets.changes_files();
                library::apply(&targets, host);
                if changes_files {
                    hand.mark_edit();
                }
            }
            Request::SetEffect(Link::Copy(_), targets) => hand.change_copy(&targets),
            Request::Save(link, name) => {
                match self.library.save(params, self.layer, link.as_ref(), &name) {
                    Ok(()) if link.is_none() => {
                        self.browser.name.clear();
                        params.set_sound_name(self.layer, name);
                    }
                    Ok(()) => {}
                    Err(error) => self.notice = format!("Could not save {name}: {error}"),
                }
            }
            Request::Teach(press) => {
                hand.change(self.params.pedal.button(press).into(), 0.0);
            }
            Request::Star(index) => {
                self.browser.favourites.toggle(&self.library.sounds[index].name);
            }
            Request::Delete(stage, name) => {
                if let Err(error) = self.library.delete(stage, &name) {
                    self.notice = format!("Could not delete {name}: {error}");
                }
            }
            Request::Refresh => self.library.refresh(),
            Request::PickFile(slot, purpose) => self.picker.open(slot, purpose),
        }
        self.params.load_files();
    }

    fn offer_to_pedal(&self, button: &egui::Response, press: Press, host: &GuiContext) {
        let hand = Hand { host, params: &self.params, notes: &self.notes, for_copy: false };
        hand.offer_to_pedal(button, press);
    }

    /// Loads the sound before or after the current one among those the browser lists.
    fn step(&mut self, forward: bool, host: &GuiContext) {
        let listed = self.browser.stepped(&self.library);
        let name = self.params.sound_name(self.layer);
        // A stack goes on from the sound it started with.
        let current = self
            .library
            .find(&name)
            .or_else(|| self.library.find(name.split(" + ").next()?))
            .and_then(|current| listed.iter().position(|index| *index == current));
        let count = listed.len();
        let next = match (current, forward) {
            _ if count == 0 => return,
            (Some(place), true) => (place + 1) % count,
            (Some(place), false) => (place + count - 1) % count,
            (None, true) => 0,
            (None, false) => count - 1,
        };
        self.handle(Some(Request::Load(listed[next])), host);
    }

    fn shown(&self) -> &LayerParams {
        &self.params.layers[self.layer]
    }

    /// Clicking a layer shows its effects on the pages below.
    fn draw_layers(&mut self, ui: &Ui, host: &GuiContext, top_left: egui::Pos2) {
        let hand = Hand { host, params: &self.params, notes: &self.notes, for_copy: false };
        let width = (ROW_WIDTH - (LAYERS - 1) as f32 * GAP) / LAYERS as f32;
        self.notes.mark(Rect::from_min_size(top_left, vec2(ROW_WIDTH, LAYERS_HEIGHT)), "Layers");
        for (index, layer) in self.params.layers.iter().enumerate() {
            let left = top_left.x + index as f32 * (width + GAP);
            let strip = Rect::from_min_size(pos2(left, top_left.y), vec2(width, LAYERS_HEIGHT));
            let response = ui.interact(strip, egui::Id::unique(("layer", index)), Sense::click());
            hand.explain(
                &response,
                "Layers are whole chains side by side. Click one to see its effects, its light to \
                 hear it. The line below shows how loud it is.",
            );
            if response.clicked() {
                self.layer = index;
                self.picker.close();
            }
            let selected = self.layer == index;
            let body = if selected { theme::RAISED } else { theme::CARD };
            ui.painter().rect_filled(strip, theme::CORNER, body);
            if selected {
                let outline = Stroke::new(1.0, theme::ACCENT);
                ui.painter().rect_stroke(strip, theme::CORNER, outline, StrokeKind::Inside);
            }

            let line = Rect::from_min_max(
                pos2(strip.left() + 10.0, strip.bottom() - 4.0),
                pos2(strip.right() - 10.0, strip.bottom() - 2.0),
            );
            self.bars.draw_layer(ui, line, index);

            let mix = &layer.mix;
            let on = mix.on.value();
            let at = |from: f32, width: f32, height: f32| {
                let top = strip.center().y - height / 2.0;
                Rect::from_min_size(pos2(strip.left() + from, top), vec2(width, height))
            };
            let panel = Panel { ui, hand, color: theme::ACCENT, on };
            let light = panel.light(at(6.0, 20.0, 24.0), (&mix.on).into(), None);
            hand.explain(&light, "Switches the whole layer on or off.");
            ui.painter().text(
                pos2(strip.left() + 32.0, strip.center().y),
                Align2::LEFT_CENTER,
                format!("Layer {}", index + 1),
                theme::heading(),
                if selected || response.hovered() { theme::TEXT } else { theme::TEXT_WEAK },
            );
            let minimum = Origin::Minimum;
            let mute = Control { label: "M", setting: (&mix.mute).into(), origin: minimum };
            let solo = Control { label: "S", setting: (&mix.solo).into(), origin: minimum };
            let level = Control { label: "Level", setting: (&mix.level).into(), origin: minimum };
            let pan = Control { label: "Pan", setting: (&mix.pan).into(), origin: Origin::Centre };
            panel.chip(at(98.0, 22.0, 20.0), mute, help::MUTE, None);
            panel.chip(at(124.0, 22.0, 20.0), solo, help::SOLO, None);
            panel.slider(level.setting.id(), at(156.0, 112.0, 22.0), level, help::LEVEL);
            panel.slider(pan.setting.id(), at(274.0, 86.0, 22.0), pan, help::PAN);
        }
    }

    fn draw_header(&mut self, ui: &mut Ui, host: &GuiContext, top_left: egui::Pos2) {
        let header = Rect::from_min_size(top_left, vec2(ROW_WIDTH, HEADER_HEIGHT));
        ui.painter().text(
            header.left_center(),
            Align2::LEFT_CENTER,
            "Mercy Suite",
            theme::title(),
            theme::TEXT,
        );

        let mut left = header.left() + 118.0;
        for (index, page) in Page::ALL.into_iter().enumerate() {
            let name = page.name().to_owned();
            let name = ui.painter().layout_no_wrap(name, theme::heading(), theme::TEXT);
            let size = vec2(name.size().x + TAB_SPACE, 30.0);
            let tab = Rect::from_min_size(pos2(left, header.top() + 4.0), size);
            left = tab.right() + 2.0;
            let response = ui.interact(tab, egui::Id::unique(("page", index)), Sense::click());
            self.notes.point(&response, Kind::Tab, page.name(), page.hint());
            if response.clicked() {
                self.page = page;
                self.browser.is_open = false;
                self.guide.is_open = false;
                self.tuner.is_open = false;
                self.loops = false;
                self.shows_tracks = false;
                self.tab.is_open = false;
                self.picker.close();
            }
            let covered = self.is_covered();
            let selected = self.page == page && !covered;
            if selected || response.hovered() {
                ui.painter().rect_filled(tab, 6.0, theme::CARD);
            }
            if selected {
                let line = Rect::from_min_max(
                    tab.left_bottom() - vec2(-8.0, 2.0),
                    tab.right_bottom() - vec2(8.0, 0.0),
                );
                ui.painter().rect_filled(line, 1.0, page.color());
            }
            let name = ui.painter().text(
                tab.center(),
                Align2::CENTER_CENTER,
                page.name(),
                theme::heading(),
                if selected || response.hovered() { theme::TEXT } else { theme::TEXT_WEAK },
            );
            // So that it can't be forgotten behind another tab.
            let in_use = match page {
                Page::Levels => {
                    let mut mixes = self.params.layers.iter().map(|layer| &layer.mix);
                    let is_ranged = |mix: &crate::params::MixParams| {
                        mix.on.value() && mix.range() != crate::dsp::Range::default()
                    };
                    self.params.limiter.on.value() || mixes.any(is_ranged)
                }
                Page::Motion => !self.params.assignments(self.layer).is_empty(),
                Page::Triggers => {
                    let mut own = self.params.assignments(self.layer).into_iter();
                    let layer = self.shown().triggers.settings();
                    own.any(|own| own.source.is_trigger())
                        || layer.iter().any(|trigger| trigger.layer != OnLayer::Nothing)
                }
                Page::Chain => false,
            };
            if in_use {
                ui.painter().circle_filled(name.right_top() + vec2(3.0, 3.0), 2.5, page.color());
            }
        }

        let button = Rect::from_min_size(pos2(left + 6.0, header.top() + 8.0), vec2(48.0, 22.0));
        let response = guide::draw_button(ui, button, self.guide.is_open);
        let hint = "Tutorials, a manual to search, and an explanation of anything you click.";
        self.notes.point(&response, Kind::Button, "Help", hint);
        if response.clicked() {
            self.guide.is_open = !self.guide.is_open;
            self.browser.is_open = false;
            self.picker.close();
        }

        let button = Rect::from_min_size(button.right_top() + vec2(6.0, 0.0), button.size());
        let response = looper::draw_button(ui, button, &self.params.looper.control, self.loops);
        let hint = "Loops a phrase for you to play over, and saves what you just played.";
        self.notes.point(&response, Kind::Button, "Rec", hint);
        if response.clicked() {
            self.loops = !self.loops;
            self.browser.is_open = false;
            self.guide.is_open = false;
            self.tuner.is_open = false;
            self.picker.close();
        }

        let tuner = Rect::from_min_size(
            pos2(header.left() + 480.0, header.top()),
            vec2(88.0, HEADER_HEIGHT),
        );
        let response = ui.interact(tuner, egui::Id::unique("tuner"), Sense::click());
        let drift = self.params.report.drift.load(Ordering::Relaxed);
        let hint = if drift != 0.0 && !self.meters.is_tuning() {
            "Your last notes were all off by about this much. Click to open the tuner."
        } else {
            "Opens the tuner. On another page it goes on here, small. Click again to stop it."
        };
        self.notes.point(&response, Kind::Button, "Tuner", hint);
        if response.clicked() {
            self.meters.toggle_tuner();
            self.tuner.show(self.meters.is_tuning());
            self.loops = false;
            self.browser.is_open = false;
            self.guide.is_open = false;
            self.picker.close();
        }
        if self.meters.is_tuning() {
            self.needle.draw(ui, tuner);
        } else {
            tuner::draw_button(ui, tuner, drift);
        }

        let middle = header.center().y;
        let place = |left: f32, width: f32| {
            Rect::from_min_size(pos2(header.left() + left, middle - 12.0), vec2(width, 24.0))
        };
        let previous =
            arrow(ui, place(590.0, 20.0), egui::Id::unique("previous sound"), Vec2::LEFT);
        self.notes.point(
            &previous,
            Kind::Button,
            "Previous sound",
            "Loads the sound before. For a pedal, right-click here, then Param > Learn in Reaper. This window must be open.",
        );
        self.offer_to_pedal(&previous, Press::Sound { forward: false }, host);
        if previous.clicked() {
            self.step(false, host);
        }
        let next = arrow(ui, place(784.0, 20.0), egui::Id::unique("next sound"), Vec2::RIGHT);
        self.notes.point(
            &next,
            Kind::Button,
            "Next sound",
            "Loads the sound after. For a pedal, right-click here, then Param > Learn in Reaper. This window must be open.",
        );
        self.offer_to_pedal(&next, Press::Sound { forward: true }, host);
        if next.clicked() {
            self.step(true, host);
        }
        let name = self.params.sound_name(self.layer);
        let sound = self.library.find(&name).map(|index| &self.library.sounds[index]);
        let changed = sound.is_some_and(|sound| !sound.is_set(&self.params, self.layer));
        let label = match (name.is_empty(), changed) {
            (true, _) => "Presets".to_owned(),
            (false, true) => format!("* {name}"),
            (false, false) => name,
        };
        let button = egui::Button::selectable(self.browser.is_open, label).truncate();
        let response = ui.put(place(614.0, 166.0), button.frame_when_inactive(true));
        let hint = "The sound of this layer. Click to choose another or save your own.";
        self.notes.point(&response, Kind::Button, "Presets", hint);
        if response.clicked() {
            self.browser.is_open = !self.browser.is_open;
            self.guide.is_open = false;
            self.library.refresh();
        }
        let version = self.compare.draw(
            ui,
            &self.notes,
            place(810.0, 148.0).shrink2(vec2(0.0, 1.0)),
            &self.params,
            self.layer,
            self.meters.is_matched(),
        );
        if let Some(version) = version {
            self.notes.edited.set(true);
            let params = &*self.params;
            let hand = Hand { host, params, notes: &self.notes, for_copy: false };
            self.meters.change_sound(self.layer);
            play(&mut self.chain, hand, self.layer, &version.sound, &version.shown);
            for stage in version.shown {
                params.show(self.layer, stage, true);
            }
            params.load_files();
        }

        let output = Rect::from_min_max(
            pos2(header.right() - 100.0, header.center().y - 6.0),
            pos2(header.right(), header.center().y + 6.0),
        );
        ui.painter().text(
            pos2(output.left() - 8.0, output.center().y),
            Align2::RIGHT_CENTER,
            "Output",
            theme::small(),
            theme::TEXT_WEAK,
        );
        self.bars.draw_output(ui, output);
        let hint = "How loud the plugin plays, left and right. Red means it is too loud.";
        let over = ui.rect_contains_pointer(output);
        self.notes.note(output, over, Kind::Button, "Output", hint, None);
    }
}

/// Puts a sound in place of what a layer plays. Only the tiles of the effects `shown` stay.
fn play(chain: &mut Chain, hand: Hand, layer: usize, sound: &Sound, shown: &[Stage]) {
    let params = hand.params;
    chain.keep_only(params, layer, shown);
    let (copies, assignments) = (sound.copies(), sound.assignments());
    let targets = sound.targets(params, layer);
    let changes_chain = targets.changes_files()
        || !(copies.is_empty()
            && assignments.is_empty()
            && params.copies(layer).is_empty()
            && params.assignments(layer).is_empty());
    params.set_chain(layer, copies, assignments);
    params.set_sound_name(layer, sound.name.clone());
    library::apply(&targets, hand.host);
    if changes_chain {
        hand.mark_edit();
    }
}
