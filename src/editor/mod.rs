mod browser;
mod controls;
mod files;
mod meters;
mod order;
#[cfg(test)]
mod tests;
mod theme;
mod tuner;

use std::cell::RefCell;
use std::sync::Arc;

use egui::{self, Align2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, Visuals, pos2, vec2};
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    EguiEditor, EguiEditorState, EguiNiceSettings, Frame, NiceEguiApp, RepaintNotifier, baseview,
    create_egui_editor,
};

use crate::dsp::{LAYERS, Stage};
use crate::files::FileSlot;
use crate::library::{self, Library};
use crate::params::{EightfoldParams, LayerParams};
use browser::{Browser, EffectMenus, Request};
use controls::{KNOB_SIZE, Origin, arrow, chip, knob, light, power_switch, slider};
use files::{Picker, file_button};
pub use meters::Meters;
use meters::{Bars, draw_reduction};
use tuner::Needle;

const MARGIN: f32 = 12.0;
const GAP: f32 = 8.0;
const HEADER_HEIGHT: f32 = 36.0;
/// The strip with every layer's place in the mix, below the header.
const LAYERS_HEIGHT: f32 = 32.0;
const TITLE_HEIGHT: f32 = 28.0;
const CARD_HEIGHT: f32 = TITLE_HEIGHT + KNOB_SIZE.y;
/// Space inside a card around its knobs.
const CARD_PADDING: f32 = 10.0;
/// Wide enough that the fullest row still has a whole knob's width per place.
const ROW_WIDTH: f32 = 1120.0;
/// The most rows a page may have.
const ROWS: usize = 5;
/// Keeps the knobs of a sparse page from drifting apart.
const MAX_PLACE: f32 = 96.0;
const TAB_WIDTH: f32 = 86.0;

pub const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(
    2.0 * MARGIN + ROW_WIDTH,
    2.0 * MARGIN + HEADER_HEIGHT + LAYERS_HEIGHT + GAP + ROWS as f32 * (CARD_HEIGHT + GAP),
);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Dynamics,
    Drive,
    Modulation,
    Rhythm,
    Space,
    Synth,
    Order,
}

impl Page {
    const ALL: [Page; 7] = [
        Page::Dynamics,
        Page::Drive,
        Page::Modulation,
        Page::Rhythm,
        Page::Space,
        Page::Synth,
        Page::Order,
    ];

    fn name(self) -> &'static str {
        match self {
            Page::Dynamics => "Dynamics",
            Page::Drive => "Drive",
            Page::Modulation => "Modulation",
            Page::Rhythm => "Rhythm",
            Page::Space => "Space",
            Page::Synth => "Synth",
            Page::Order => "Order",
        }
    }

    /// Every card in the order the page draws them, row by row, as the number of knob places it
    /// takes. All rows of a page share one place width. Reading order is the default order of
    /// the sound.
    fn layout(self) -> &'static [&'static [usize]] {
        match self {
            Page::Dynamics => &[&[2, 5, 3, 7], &[6, 5, 4]],
            Page::Drive => &[&[4, 8], &[5, 5], &[11], &[8]],
            Page::Modulation => &[&[5, 3, 3, 4], &[5, 4, 2]],
            Page::Rhythm => &[&[4, 5, 3, 4]],
            Page::Space => &[&[5, 6, 3]],
            Page::Synth => &[&[9], &[14, 2], &[4, 8]],
            // Tiles of its own instead of cards.
            Page::Order => &[],
        }
    }

    /// Whether an effect on the page is switched on, so it can't be forgotten behind another tab.
    fn any_on(self, p: &LayerParams, limiter: &BoolParam) -> bool {
        let switches: &[&BoolParam] = match self {
            Page::Dynamics => {
                &[&p.gate.on, &p.filter.on, &p.eq.on, &p.compressor.on, &p.sustainer.on, limiter]
            }
            Page::Drive => &[
                &p.octaver.on,
                &p.drive.on,
                &p.saturation.on,
                &p.crusher.on,
                &p.amp.on,
                &p.cabinet.on,
            ],
            Page::Modulation => &[
                &p.wah.on,
                &p.ring_mod.on,
                &p.chorus.on,
                &p.flanger.on,
                &p.phaser.on,
                &p.tremolo.on,
                &p.rotary.on,
            ],
            Page::Rhythm => &[&p.sequencer.on, &p.trance_gate.on, &p.glitch.on, &p.pump.on],
            Page::Space => &[&p.delay.on, &p.reverb.on, &p.width.on],
            Page::Synth => {
                &[&p.pitch.on, &p.synth_voice.on, &p.swell.on, &p.vocoder.on, &p.synth_filter.on]
            }
            Page::Order => &[],
        };
        switches.iter().any(|switch| switch.value())
    }
}

pub struct EightfoldEditor {
    params: Arc<EightfoldParams>,
    meters: Arc<Meters>,
    bars: Bars,
    needle: Needle,
    page: Page,
    /// The layer whose effects the pages show.
    layer: usize,
    library: Library,
    browser: Browser,
    picker: Picker,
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
    let editor = EightfoldEditor {
        params,
        meters,
        bars: Bars::default(),
        needle: Needle::default(),
        page: Page::default(),
        layer: 0,
        library: Library::open(library::default_folder()),
        browser: Browser::default(),
        picker: Picker::default(),
        notice: String::new(),
        host: None,
    };
    create_egui_editor(state, repaint, EguiNiceSettings::new().with_tile("Eightfold"), editor)
}

impl NiceEguiApp for EightfoldEditor {
    fn build(
        &mut self,
        context: egui::Context,
        host: GuiContext,
        _frame: &mut Frame,
    ) -> Result<(), baseview::HandlerError> {
        context.set_visuals(Visuals::dark());
        self.host = Some(host);
        self.library.refresh();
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

    fn editor_closed(&mut self) {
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
        self.bars.update(&self.meters, seconds);
        self.needle.update(&self.meters, seconds);
        if self.bars.are_moving() || self.needle.is_showing() {
            ui.request_repaint();
        }

        let window = ui.max_rect();
        ui.painter().rect_filled(window, 0.0, theme::BACKGROUND);
        self.draw_header(ui, host, window.min + Vec2::splat(MARGIN));

        let strip = window.min + vec2(MARGIN, MARGIN + HEADER_HEIGHT);
        self.draw_layers(ui, &host.param_setter(), strip);

        let top_left = strip + vec2(0.0, LAYERS_HEIGHT + GAP);
        if self.browser.is_open {
            let (library, notice) = (&self.library, &self.notice);
            let request =
                self.browser.draw(ui, library, &self.params, self.layer, notice, top_left);
            self.handle(request, host);
            return;
        }
        if self.picker.is_open() {
            if self.picker.draw(ui, top_left) {
                self.params.load_files();
            }
            return;
        }

        let menus = EffectMenus {
            library: &self.library,
            layer: self.shown(),
            notice: &self.notice,
            request: RefCell::new(None),
        };
        let mut board = Board {
            ui,
            setter: &host.param_setter(),
            menus: &menus,
            cells: cells(top_left, self.page.layout()),
        };
        match self.page {
            Page::Dynamics => self.draw_dynamics(&mut board),
            Page::Drive => self.draw_drive(&mut board),
            Page::Modulation => self.draw_modulation(&mut board),
            Page::Rhythm => self.draw_rhythm(&mut board),
            Page::Space => self.draw_space(&mut board),
            Page::Synth => self.draw_synth(&mut board),
            Page::Order => {
                let limiter = &self.params.limiter;
                order::draw(board.ui, board.setter, self.shown(), limiter, top_left);
            }
        }
        debug_assert!(board.cells.next().is_none(), "a card for every place in the layout");
        let request = menus.request.into_inner();
        self.handle(request, host);
    }

    fn handle(&mut self, request: Option<Request>, host: &GuiContext) {
        let Some(request) = request else { return };
        self.notice.clear();
        match request {
            Request::Load(index) => {
                let sound = &self.library.sounds[index];
                library::apply(&sound.targets(&self.params, self.layer), host);
                self.params.set_copies(self.layer, sound.copies());
                let name = sound.name.clone();
                self.params.set_sound_name(self.layer, name);
            }
            Request::Add(index) => {
                let sound = &self.library.sounds[index];
                library::apply(&sound.added_targets(self.shown()), host);
                let mut copies = self.params.copies(self.layer);
                copies.extend(sound.copies());
                self.params.set_copies(self.layer, copies);
                let name = match self.params.sound_name(self.layer) {
                    before if before.is_empty() => sound.name.clone(),
                    before if before.split(" + ").any(|part| part == sound.name) => before,
                    before => format!("{before} + {}", sound.name),
                };
                self.params.set_sound_name(self.layer, name);
            }
            Request::SetEffect(targets) => library::apply(&targets, host),
            Request::Save(stage, name) => {
                match self.library.save(&self.params, self.layer, stage, &name) {
                    Ok(()) if stage.is_none() => {
                        self.browser.name.clear();
                        self.params.set_sound_name(self.layer, name);
                    }
                    Ok(()) => {}
                    Err(error) => self.notice = format!("Could not save {name}: {error}"),
                }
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

    /// Loads the sound before or after the current one among those the browser lists.
    fn step(&mut self, forward: bool, host: &GuiContext) {
        let listed = self.browser.listed(&self.library);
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
    fn draw_layers(&mut self, ui: &Ui, setter: &ParamSetter, top_left: egui::Pos2) {
        let width = (ROW_WIDTH - (LAYERS - 1) as f32 * GAP) / LAYERS as f32;
        for (index, layer) in self.params.layers.iter().enumerate() {
            let left = top_left.x + index as f32 * (width + GAP);
            let strip = Rect::from_min_size(pos2(left, top_left.y), vec2(width, LAYERS_HEIGHT));
            let response = ui.interact(strip, egui::Id::unique(("layer", index)), Sense::click());
            if response.clicked() {
                self.layer = index;
                self.picker.close();
            }
            let selected = self.layer == index;
            ui.painter().rect_filled(strip, 6.0, theme::CARD);
            if selected {
                let outline = Stroke::new(1.0, theme::ACCENT);
                ui.painter().rect_stroke(strip, 6.0, outline, StrokeKind::Inside);
            }

            let mix = &layer.mix;
            let on = mix.on.value();
            let at = |from: f32, width: f32, height: f32| {
                let top = strip.center().y - height / 2.0;
                Rect::from_min_size(pos2(strip.left() + from, top), vec2(width, height))
            };
            light(ui, setter, at(4.0, 20.0, 24.0), &mix.on);
            ui.painter().text(
                pos2(strip.left() + 28.0, strip.center().y),
                Align2::LEFT_CENTER,
                format!("Layer {}", index + 1),
                theme::heading(),
                if selected || response.hovered() { theme::TEXT } else { theme::TEXT_WEAK },
            );
            chip(ui, setter, at(92.0, 22.0, 18.0), "M", &mix.mute, on);
            chip(ui, setter, at(118.0, 22.0, 18.0), "S", &mix.solo, on);
            slider(ui, setter, at(150.0, 110.0, 20.0), "Level", &mix.level, Origin::Minimum, on);
            slider(ui, setter, at(268.0, 92.0, 20.0), "Pan", &mix.pan, Origin::Centre, on);
        }
    }

    fn draw_dynamics(&self, board: &mut Board<'_, impl Cells>) {
        let params = self.shown();
        let trim = &self.params.trim;
        board.plain_card("Trim").centred_knob("Input", &trim.input).knob("Output", &trim.output);

        let gate = &params.gate;
        board
            .card("Gate", &gate.on)
            .reduction(self.bars.layers[self.layer].gate_db)
            .knob("Threshold", &gate.threshold)
            .knob("Ratio", &gate.ratio)
            .knob("Range", &gate.range)
            .knob("Attack", &gate.attack)
            .knob("Release", &gate.release);

        let filter = &params.filter;
        board
            .card("Filter", &filter.on)
            .knob("Low cut", &filter.low_cut)
            .knob("High cut", &filter.high_cut)
            .knob("Resonance", &filter.resonance);

        let eq = &params.eq;
        board
            .card("EQ", &eq.on)
            .centred_knob("Low", &eq.low)
            .knob("Low freq", &eq.low_frequency)
            .centred_knob("Mid", &eq.mid)
            .knob("Mid freq", &eq.mid_frequency)
            .knob("Mid Q", &eq.mid_q)
            .centred_knob("High", &eq.high)
            .knob("High freq", &eq.high_frequency);

        let compressor = &params.compressor;
        board
            .card("Compressor", &compressor.on)
            .chip("HPF", 36.0, &compressor.sidechain_filter)
            .reduction(self.bars.layers[self.layer].compressor_db)
            .knob("Threshold", &compressor.threshold)
            .knob("Ratio", &compressor.ratio)
            .knob("Attack", &compressor.attack)
            .knob("Release", &compressor.release)
            .knob("Makeup", &compressor.makeup)
            .knob("Mix", &compressor.mix);

        let sustainer = &params.sustainer;
        board
            .card("Sustainer", &sustainer.on)
            .chip("Freeze", 50.0, &sustainer.freeze)
            .knob("Sustain", &sustainer.sustain)
            .knob("Bloom", &sustainer.bloom)
            .knob("Harmonic", &sustainer.harmonic)
            .knob("Bloom time", &sustainer.bloom_time)
            .knob("Freeze level", &sustainer.freeze_level);

        let limiter = &self.params.limiter;
        board
            .card("Limiter", &limiter.on)
            .reduction(self.bars.limiter_db)
            .knob("Gain", &limiter.gain)
            .knob("Ceiling", &limiter.ceiling)
            .knob("Release", &limiter.release);
    }

    fn draw_drive(&self, board: &mut Board<'_, impl Cells>) {
        let params = self.shown();
        // It divides single notes, as the pedals it copies do; chords make it sputter.
        let octaver = &params.octaver;
        board
            .card("Octaver", &octaver.on)
            .knob("1 down", &octaver.first)
            .knob("2 down", &octaver.second)
            .knob("Dry", &octaver.dry)
            .knob("Tone", &octaver.tone);

        let drive = &params.drive;
        board
            .card("Drive", &drive.on)
            .knob("Type", &drive.kind)
            .knob("Drive", &drive.drive)
            .centred_knob("Low cut", &drive.low_cut)
            .centred_knob("Bias", &drive.bias)
            .centred_knob("Mid", &drive.mid)
            .knob("Tone", &drive.tone)
            .centred_knob("Level", &drive.level)
            .knob("Mix", &drive.mix);

        let saturation = &params.saturation;
        board
            .card("Saturation", &saturation.on)
            .knob("Drive", &saturation.drive)
            .centred_knob("Lows", &saturation.lows)
            .knob("Even", &saturation.even)
            .knob("Tone", &saturation.tone)
            .knob("Mix", &saturation.mix);

        let crusher = &params.crusher;
        board
            .card("Crusher", &crusher.on)
            .knob("Bits", &crusher.bits)
            .knob("Downsample", &crusher.downsample)
            .knob("Follow", &crusher.follow)
            .knob("Tone", &crusher.tone)
            .knob("Mix", &crusher.mix);

        // A capture has all but the gain and the tone of the real amp built in.
        let amp = &params.amp;
        let built_in = !amp.capture.file.is_ready();
        board
            .card("Amp", &amp.on)
            .file("Capture", &amp.capture.file)
            .lit(built_in)
            .knob("Type", &amp.kind)
            .lit(true)
            .knob("Gain", &amp.gain)
            .lit(built_in)
            .centred_knob("Low cut", &amp.low_cut)
            .centred_knob("Bias", &amp.bias)
            .lit(true)
            .centred_knob("Bass", &amp.bass)
            .centred_knob("Mid", &amp.mid)
            .centred_knob("Treble", &amp.treble)
            .lit(built_in)
            .knob("Master", &amp.master)
            .knob("Sag", &amp.sag)
            .lit(true)
            .centred_knob("Level", &amp.level)
            .knob("Mix", &amp.mix);

        // After the amp, as a speaker would be.
        let cabinet = &params.cabinet;
        let [first, second] = cabinet.responses.each_ref().map(|response| &response.file);
        let recorded = [first, second].map(|file| file.is_ready());
        board
            .card("Cabinet", &cabinet.on)
            .file("Speaker 2", second)
            .file("Speaker 1", first)
            .lit(recorded == [false; 2])
            .knob("Type", &cabinet.kind)
            .lit(true)
            .centred_knob("Presence", &cabinet.presence)
            .knob("Low cut", &cabinet.low_cut)
            .knob("High cut", &cabinet.high_cut)
            .lit(recorded == [true; 2])
            .knob("Blend 1-2", &cabinet.blend)
            .centred_knob("Level 2", &cabinet.second)
            .centred_knob("Align 2", &cabinet.align)
            .lit(true)
            .knob("Mix", &cabinet.mix);
    }

    fn draw_modulation(&self, board: &mut Board<'_, impl Cells>) {
        let params = self.shown();
        let wah = &params.wah;
        let wah_card = board.card("Wah", &wah.on).chip("Envelope", 62.0, &wah.envelope);
        let wah_card = if wah.envelope.value() {
            wah_card.knob("Sensitivity", &wah.sensitivity)
        } else {
            wah_card.knob("Rate", &wah.rate)
        };
        wah_card
            .knob("Low", &wah.low)
            .knob("High", &wah.high)
            .knob("Resonance", &wah.resonance)
            .knob("Mix", &wah.mix);

        let ring = &params.ring_mod;
        board
            .card("Ring Mod", &ring.on)
            .knob("Mode", &ring.mode)
            .knob("Frequency", &ring.frequency)
            .knob("Mix", &ring.mix);

        let chorus = &params.chorus;
        board
            .card("Chorus", &chorus.on)
            .knob("Rate", &chorus.rate)
            .knob("Depth", &chorus.depth)
            .knob("Mix", &chorus.mix);

        let flanger = &params.flanger;
        board
            .card("Flanger", &flanger.on)
            .knob("Rate", &flanger.rate)
            .knob("Depth", &flanger.depth)
            .centred_knob("Feedback", &flanger.feedback)
            .knob("Mix", &flanger.mix);

        let phaser = &params.phaser;
        board
            .card("Phaser", &phaser.on)
            .knob("Rate", &phaser.rate)
            .knob("Depth", &phaser.depth)
            .knob("Centre", &phaser.centre)
            .knob("Feedback", &phaser.feedback)
            .knob("Mix", &phaser.mix);

        let tremolo = &params.tremolo;
        let tremolo_card = board.card("Tremolo", &tremolo.on).chip("Pan", 34.0, &tremolo.pan).chip(
            "Sync",
            38.0,
            &tremolo.sync,
        );
        let tremolo_card = if tremolo.sync.value() {
            tremolo_card.knob("Rate", &tremolo.division)
        } else {
            tremolo_card.knob("Rate", &tremolo.rate)
        };
        tremolo_card.knob("Depth", &tremolo.depth).knob("Shape", &tremolo.shape);

        let rotary = &params.rotary;
        board
            .card("Rotary", &rotary.on)
            .chip("Fast", 36.0, &rotary.fast)
            .knob("Depth", &rotary.depth)
            .knob("Mix", &rotary.mix);
    }

    fn draw_rhythm(&self, board: &mut Board<'_, impl Cells>) {
        let params = self.shown();
        let sequencer = &params.sequencer;
        board
            .card("Sequencer", &sequencer.on)
            .knob("Pattern", &sequencer.pattern)
            .knob("Rate", &sequencer.division)
            .knob("Glide", &sequencer.glide)
            .knob("Mix", &sequencer.mix);

        let trance_gate = &params.trance_gate;
        board
            .card("Trance Gate", &trance_gate.on)
            .knob("Pattern", &trance_gate.pattern)
            .knob("Rate", &trance_gate.division)
            .knob("Depth", &trance_gate.depth)
            .knob("Length", &trance_gate.length)
            .knob("Smooth", &trance_gate.smooth);

        // Hold plays it: map the switch to a footswitch or automate it.
        let glitch = &params.glitch;
        board
            .card("Glitch", &glitch.on)
            .chip("Hold", 40.0, &glitch.hold)
            .knob("Mode", &glitch.mode)
            .knob("Slice", &glitch.division)
            .knob("Stop time", &glitch.stop);

        let pump = &params.pump;
        board
            .card("Pump", &pump.on)
            .knob("Rate", &pump.division)
            .knob("Depth", &pump.depth)
            .knob("Release", &pump.release)
            .knob("Curve", &pump.curve);
    }

    fn draw_space(&self, board: &mut Board<'_, impl Cells>) {
        let params = self.shown();
        let delay = &params.delay;
        let delay_card = board
            .card("Delay", &delay.on)
            .chip("Ping-pong", 62.0, &delay.ping_pong)
            .chip("Sync", 38.0, &delay.sync);
        let delay_card = if delay.sync.value() {
            delay_card.knob("Time", &delay.division)
        } else {
            delay_card.knob("Time", &delay.time)
        };
        delay_card
            .knob("Feedback", &delay.feedback)
            .knob("Tone", &delay.tone)
            .knob("Modulation", &delay.modulation)
            .knob("Mix", &delay.mix);

        let reverb = &params.reverb;
        board
            .card("Reverb", &reverb.on)
            .chip("Freeze", 50.0, &reverb.freeze)
            .knob("Pre-delay", &reverb.pre_delay)
            .knob("Size", &reverb.size)
            .knob("Decay", &reverb.decay)
            .knob("Damping", &reverb.damping)
            .knob("Shimmer", &reverb.shimmer)
            .knob("Mix", &reverb.mix);

        let width = &params.width;
        board
            .card("Width", &width.on)
            .knob("Width", &width.width)
            .knob("Mono below", &width.mono_below);
    }

    fn draw_synth(&self, board: &mut Board<'_, impl Cells>) {
        let params = self.shown();
        let pitch = &params.pitch;
        board
            .card("Pitch", &pitch.on)
            .chip("Poly", 38.0, &pitch.poly)
            .centred_knob("Semitones", &pitch.semitones)
            .centred_knob("Fine", &pitch.fine)
            .centred_knob("Voice 2", &pitch.semitones_2)
            .knob("Level 2", &pitch.level_2)
            .centred_knob("Voice 3", &pitch.semitones_3)
            .knob("Level 3", &pitch.level_3)
            .knob("Key", &pitch.key)
            .knob("Scale", &pitch.scale)
            .knob("Mix", &pitch.mix);

        // It plays the note tracked in what you play, so it follows single notes, not chords.
        let voice = &params.synth_voice;
        board
            .card("Synth Voice", &voice.on)
            .knob("Wave", &voice.wave)
            .centred_knob("Octave", &voice.octave)
            .knob("Sub", &voice.sub)
            .knob("Detune", &voice.detune)
            .knob("Glide", &voice.glide)
            .knob("Vibrato", &voice.vibrato)
            .knob("Vib Rate", &voice.vibrato_rate)
            .knob("Scoop", &voice.scoop)
            .knob("Breath", &voice.breath)
            .knob("Chiff", &voice.chiff)
            .knob("Attack", &voice.attack)
            .knob("Decay", &voice.decay)
            .knob("Release", &voice.release)
            .knob("Mix", &voice.mix);

        let swell = &params.swell;
        board
            .card("Swell", &swell.on)
            .knob("Threshold", &swell.threshold)
            .knob("Attack", &swell.attack);

        // It talks with the voice sent to the plugin's sidechain, and is silent without one.
        let vocoder = &params.vocoder;
        board
            .card("Vocoder", &vocoder.on)
            .knob("Response", &vocoder.response)
            .knob("Hiss", &vocoder.hiss)
            .knob("Gate", &vocoder.gate)
            .knob("Mix", &vocoder.mix);

        let filter = &params.synth_filter;
        board
            .card("Synth Filter", &filter.on)
            .chip("24 dB", 44.0, &filter.steep)
            .knob("Type", &filter.kind)
            .knob("Cutoff", &filter.cutoff)
            .knob("Resonance", &filter.resonance)
            .centred_knob("Envelope", &filter.envelope)
            .knob("LFO", &filter.lfo_depth)
            .knob("Rate", &filter.division)
            .knob("Drive", &filter.drive)
            .knob("Mix", &filter.mix);
    }

    fn draw_header(&mut self, ui: &mut Ui, host: &GuiContext, top_left: egui::Pos2) {
        let header = Rect::from_min_size(top_left, vec2(ROW_WIDTH, HEADER_HEIGHT));
        ui.painter().text(
            header.left_center(),
            Align2::LEFT_CENTER,
            "Eightfold",
            theme::title(),
            theme::TEXT,
        );

        for (index, page) in Page::ALL.into_iter().enumerate() {
            let left = header.left() + 96.0 + index as f32 * (TAB_WIDTH + 2.0);
            let tab = Rect::from_min_size(pos2(left, header.top() + 4.0), vec2(TAB_WIDTH, 28.0));
            let response = ui.interact(tab, egui::Id::unique(("page", index)), Sense::click());
            if response.clicked() {
                self.page = page;
                self.browser.is_open = false;
                self.picker.close();
            }
            let selected = self.page == page && !self.browser.is_open;
            if selected || response.hovered() {
                ui.painter().rect_filled(tab, 6.0, theme::CARD);
            }
            if selected {
                let line = Rect::from_min_max(
                    tab.left_bottom() - vec2(-8.0, 2.0),
                    tab.right_bottom() - vec2(8.0, 0.0),
                );
                ui.painter().rect_filled(line, 1.0, theme::ACCENT);
            }
            if page.any_on(self.shown(), &self.params.limiter.on) {
                ui.painter().circle_filled(
                    pos2(tab.left() + 6.0, tab.center().y),
                    3.0,
                    theme::ACCENT,
                );
            }
            ui.painter().text(
                tab.center() + vec2(4.0, 0.0),
                Align2::CENTER_CENTER,
                page.name(),
                theme::heading(),
                if selected || response.hovered() { theme::TEXT } else { theme::TEXT_WEAK },
            );
        }

        let tuner = Rect::from_min_size(
            pos2(header.left() + 718.0, header.top()),
            vec2(88.0, HEADER_HEIGHT),
        );
        if ui.interact(tuner, egui::Id::unique("tuner"), Sense::click()).clicked() {
            self.meters.toggle_tuner();
        }
        if self.meters.is_tuning() {
            self.needle.draw(ui, tuner);
        } else {
            tuner::draw_button(ui, tuner);
        }

        let middle = header.center().y;
        let place = |left: f32, width: f32| {
            Rect::from_min_size(pos2(header.left() + left, middle - 12.0), vec2(width, 24.0))
        };
        if arrow(ui, place(810.0, 20.0), egui::Id::unique("previous sound"), Vec2::LEFT).clicked() {
            self.step(false, host);
        }
        if arrow(ui, place(954.0, 20.0), egui::Id::unique("next sound"), Vec2::RIGHT).clicked() {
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
        if ui.put(place(832.0, 120.0), button.frame_when_inactive(true)).clicked() {
            self.browser.is_open = !self.browser.is_open;
            self.library.refresh();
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
    }
}

/// Where each card goes, with the width of one knob place in it.
trait Cells: Iterator<Item = (Rect, f32)> {}

impl<T: Iterator<Item = (Rect, f32)>> Cells for T {}

/// Lays out a page's rows from the left, with the place width that fits its fullest row.
fn cells(top_left: egui::Pos2, layout: &'static [&'static [usize]]) -> impl Cells {
    debug_assert!(layout.len() <= ROWS, "a page fits the window");
    let place = layout
        .iter()
        .map(|places| {
            let total: usize = places.iter().sum();
            let spare =
                ROW_WIDTH - (places.len() - 1) as f32 * GAP - places.len() as f32 * CARD_PADDING;
            spare / total as f32
        })
        .fold(MAX_PLACE, f32::min);
    debug_assert!(place >= KNOB_SIZE.x, "a whole knob's width per place");
    layout.iter().enumerate().flat_map(move |(row, places)| {
        let mut left = top_left.x;
        let top = top_left.y + row as f32 * (CARD_HEIGHT + GAP);
        places.iter().map(move |count| {
            let width = *count as f32 * place + CARD_PADDING;
            let rect = Rect::from_min_size(pos2(left, top), vec2(width, CARD_HEIGHT));
            left += width + GAP;
            (rect, place)
        })
    })
}

/// Hands out the cells of the layout in order.
struct Board<'a, Cells> {
    ui: &'a Ui,
    setter: &'a ParamSetter<'a>,
    menus: &'a EffectMenus<'a>,
    cells: Cells,
}

impl<'a, C: Cells> Board<'a, C> {
    fn card(&mut self, name: &str, power: &BoolParam) -> Card<'a> {
        let (rect, place) = self.cells.next().expect("a place in the layout for every card");
        let mut card = Card::new(self, rect, place, name, Some(power));
        let layer = self.menus.layer;
        // The limiter is no layer's effect, and has no presets of its own.
        if let Some(stage) =
            Stage::ALL.into_iter().find(|stage| std::ptr::eq(layer.switch(*stage), power))
        {
            let button = card.extra(vec2(20.0, 20.0));
            self.menus.draw(self.ui, button, stage);
        }
        card
    }

    /// A card that is always on, so it has no switch.
    fn plain_card(&mut self, name: &str) -> Card<'a> {
        let (rect, place) = self.cells.next().expect("a place in the layout for every card");
        Card::new(self, rect, place, name, None)
    }
}

/// One effect's panel, filled from the left with knobs and from the right of the title with extras.
struct Card<'a> {
    ui: &'a Ui,
    setter: &'a ParamSetter<'a>,
    menus: &'a EffectMenus<'a>,
    rect: Rect,
    /// The width of one knob place.
    place: f32,
    on: bool,
    /// Whether the knobs that follow do anything as things are.
    is_lit: bool,
    knobs: usize,
    extras_left: f32,
}

impl<'a> Card<'a> {
    fn new<Cells>(
        board: &Board<'a, Cells>,
        rect: Rect,
        place: f32,
        name: &str,
        power: Option<&BoolParam>,
    ) -> Self {
        let Board { ui, setter, menus, .. } = *board;
        ui.painter().rect_filled(rect, 6.0, theme::CARD);
        let switch =
            Rect::from_min_size(rect.min + vec2(4.0, 2.0), vec2(120.0, TITLE_HEIGHT - 2.0));
        let on = match power {
            Some(power) => {
                power_switch(ui, setter, switch, name, power);
                power.value()
            }
            None => {
                ui.painter().text(
                    pos2(switch.left() + 6.0, switch.center().y),
                    Align2::LEFT_CENTER,
                    name,
                    theme::heading(),
                    theme::TEXT,
                );
                true
            }
        };
        Self {
            ui,
            setter,
            menus,
            rect,
            place,
            on,
            is_lit: true,
            knobs: 0,
            extras_left: rect.right() - 10.0,
        }
    }

    fn knob<P: Param>(self, label: &str, param: &P) -> Self {
        self.place_knob(label, param, Origin::Minimum)
    }

    fn centred_knob<P: Param>(self, label: &str, param: &P) -> Self {
        self.place_knob(label, param, Origin::Centre)
    }

    fn place_knob<P: Param>(mut self, label: &str, param: &P, origin: Origin) -> Self {
        let left = CARD_PADDING / 2.0 + (self.knobs as f32 + 0.5) * self.place - KNOB_SIZE.x / 2.0;
        let rect = Rect::from_min_size(self.rect.min + vec2(left, TITLE_HEIGHT), KNOB_SIZE);
        knob(self.ui, self.setter, rect, label, param, origin, self.on && self.is_lit);
        self.knobs += 1;
        self
    }

    fn lit(mut self, is_lit: bool) -> Self {
        self.is_lit = is_lit;
        self
    }

    /// A button that shows a file and lets the user choose another.
    fn file(mut self, purpose: &str, slot: &Arc<FileSlot>) -> Self {
        let rect = self.extra(vec2(190.0, 18.0));
        if file_button(self.ui, rect, purpose, slot, self.on) {
            let request = Request::PickFile(slot.clone(), purpose.to_owned());
            self.menus.request.replace(Some(request));
        }
        self
    }

    fn extra(&mut self, size: Vec2) -> Rect {
        let centre = self.rect.top() + 2.0 + TITLE_HEIGHT / 2.0;
        let right = self.extras_left;
        self.extras_left -= size.x + 6.0;
        Rect::from_min_size(pos2(right - size.x, centre - size.y / 2.0), size)
    }

    fn chip(mut self, name: &str, width: f32, param: &BoolParam) -> Self {
        let rect = self.extra(vec2(width, 18.0));
        chip(self.ui, self.setter, rect, name, param, self.on);
        self
    }

    fn reduction(mut self, db: f32) -> Self {
        let rect = self.extra(vec2(90.0, 18.0));
        draw_reduction(self.ui, rect, db);
        self
    }
}
