mod controls;
mod meters;
#[cfg(test)]
mod tests;
mod theme;

use std::sync::Arc;

use egui::{self, Align2, Rect, Ui, UiBuilder, Vec2, Visuals, pos2, vec2};
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::*;
use nice_plug_egui::{
    EguiEditor, EguiEditorState, EguiNiceSettings, Frame, NiceEguiApp, RepaintNotifier, baseview,
    create_egui_editor,
};

use crate::params::EightfoldParams;
use crate::presets::PRESETS;
use controls::{KNOB_SIZE, Origin, chip, knob, power_switch};
pub use meters::Meters;
use meters::{Bars, draw_reduction};

const MARGIN: f32 = 12.0;
const GAP: f32 = 8.0;
const HEADER_HEIGHT: f32 = 36.0;
const TITLE_HEIGHT: f32 = 28.0;
const CARD_HEIGHT: f32 = TITLE_HEIGHT + KNOB_SIZE.y;
/// Space inside a card around its knobs.
const CARD_PADDING: f32 = 10.0;
/// Every card in the order `draw` draws them, row by row, as the number of knob places it takes.
/// The cards of a row share its width in proportion. Reading order is the order of the sound.
const LAYOUT: &[&[usize]] = &[&[2, 5, 3, 7], &[6, 5, 5], &[3, 3, 3, 3, 4], &[5, 4, 5], &[5, 3, 4]];
/// Wide enough that the fullest row still has a whole knob's width per place.
const ROW_WIDTH: f32 = 1120.0;

pub const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(
    2.0 * MARGIN + ROW_WIDTH,
    2.0 * MARGIN + HEADER_HEIGHT + LAYOUT.len() as f32 * (CARD_HEIGHT + GAP),
);

pub struct EightfoldEditor {
    params: Arc<EightfoldParams>,
    meters: Arc<Meters>,
    bars: Bars,
    /// Only there while the window is open.
    host: Option<GuiContext>,
}

pub fn create(
    params: Arc<EightfoldParams>,
    meters: Arc<Meters>,
    state: Arc<EguiEditorState>,
    repaint: RepaintNotifier,
) -> Option<EguiEditor<EightfoldEditor>> {
    let editor = EightfoldEditor { params, meters, bars: Bars::default(), host: None };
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
        Ok(())
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame) {
        if let Some(host) = self.host.clone() {
            self.draw(ui, &host);
        }
        if frame.baseview_window().has_focus() && !ui.input(|input| input.pointer.any_down()) {
            return_keyboard_focus();
        }
    }

    fn editor_closed(&mut self) {
        self.host = None;
    }
}

/// The window framework takes the keyboard on every click and then swallows all keys, so the space
/// bar would no longer start and stop the DAW. Nothing here needs the keyboard.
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
        self.bars.update(&self.meters, ui.input(|input| input.stable_dt));
        if self.bars.are_moving() {
            ui.request_repaint();
        }

        let window = ui.max_rect();
        ui.painter().rect_filled(window, 0.0, theme::BACKGROUND);
        self.draw_header(ui, host, window.min + Vec2::splat(MARGIN));

        let setter = &host.param_setter();
        let params = &*self.params;
        let top_left = window.min + vec2(MARGIN, MARGIN + HEADER_HEIGHT + GAP);
        let mut board = Board { ui, setter, cells: cells(top_left) };

        let trim = &params.trim;
        board.plain_card("Trim").centred_knob("Input", &trim.input).knob("Output", &trim.output);

        let gate = &params.gate;
        board
            .card("Gate", &gate.on)
            .reduction(self.bars.gate_db)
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
            .reduction(self.bars.compressor_db)
            .knob("Threshold", &compressor.threshold)
            .knob("Ratio", &compressor.ratio)
            .knob("Attack", &compressor.attack)
            .knob("Release", &compressor.release)
            .knob("Makeup", &compressor.makeup)
            .knob("Mix", &compressor.mix);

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

        let drive = &params.drive;
        board
            .card("Drive", &drive.on)
            .knob("Type", &drive.kind)
            .knob("Drive", &drive.drive)
            .knob("Tone", &drive.tone)
            .centred_knob("Level", &drive.level)
            .knob("Mix", &drive.mix);

        let saturation = &params.saturation;
        board
            .card("Saturation", &saturation.on)
            .knob("Drive", &saturation.drive)
            .knob("Tone", &saturation.tone)
            .knob("Mix", &saturation.mix);

        let crusher = &params.crusher;
        board
            .card("Crusher", &crusher.on)
            .knob("Bits", &crusher.bits)
            .knob("Downsample", &crusher.downsample)
            .knob("Mix", &crusher.mix);

        let pitch = &params.pitch;
        board
            .card("Pitch", &pitch.on)
            .centred_knob("Semitones", &pitch.semitones)
            .centred_knob("Fine", &pitch.fine)
            .knob("Mix", &pitch.mix);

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
            .knob("Pre-delay", &reverb.pre_delay)
            .knob("Size", &reverb.size)
            .knob("Decay", &reverb.decay)
            .knob("Damping", &reverb.damping)
            .knob("Mix", &reverb.mix);

        let width = &params.width;
        board
            .card("Width", &width.on)
            .knob("Width", &width.width)
            .knob("Mono below", &width.mono_below);

        let limiter = &params.limiter;
        board
            .card("Limiter", &limiter.on)
            .reduction(self.bars.limiter_db)
            .knob("Gain", &limiter.gain)
            .knob("Ceiling", &limiter.ceiling)
            .knob("Release", &limiter.release);

        debug_assert!(board.cells.next().is_none(), "a card for every place in the layout");
    }

    fn draw_header(&self, ui: &mut Ui, host: &GuiContext, top_left: egui::Pos2) {
        let header = Rect::from_min_size(top_left, vec2(ROW_WIDTH, HEADER_HEIGHT));
        ui.painter().text(
            header.left_center(),
            Align2::LEFT_CENTER,
            "Eightfold",
            theme::title(),
            theme::TEXT,
        );

        let menu = Rect::from_center_size(header.center(), vec2(80.0, 24.0));
        ui.scope_builder(UiBuilder::new().max_rect(menu), |ui| {
            ui.menu_button("Presets", |ui| {
                for preset in PRESETS {
                    if ui.button(preset.name).clicked() {
                        preset.apply(&self.params, host);
                        ui.close();
                    }
                }
            });
        });

        let output = Rect::from_min_max(
            pos2(header.right() - 160.0, header.center().y - 6.0),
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
fn cells(top_left: egui::Pos2) -> impl Iterator<Item = (Rect, f32)> {
    LAYOUT.iter().enumerate().flat_map(move |(row, places)| {
        let total: usize = places.iter().sum();
        let spare =
            ROW_WIDTH - (places.len() - 1) as f32 * GAP - places.len() as f32 * CARD_PADDING;
        let place = spare / total as f32;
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
    cells: Cells,
}

impl<'a, Cells: Iterator<Item = (Rect, f32)>> Board<'a, Cells> {
    fn card(&mut self, name: &str, power: &BoolParam) -> Card<'a> {
        let (rect, place) = self.cells.next().expect("a place in the layout for every card");
        Card::new(self.ui, self.setter, rect, place, name, Some(power))
    }

    /// A card that is always on, so it has no switch.
    fn plain_card(&mut self, name: &str) -> Card<'a> {
        let (rect, place) = self.cells.next().expect("a place in the layout for every card");
        Card::new(self.ui, self.setter, rect, place, name, None)
    }
}

/// One effect's panel, filled from the left with knobs and from the right of the title with extras.
struct Card<'a> {
    ui: &'a Ui,
    setter: &'a ParamSetter<'a>,
    rect: Rect,
    /// The width of one knob place.
    place: f32,
    on: bool,
    knobs: usize,
    extras_left: f32,
}

impl<'a> Card<'a> {
    fn new(
        ui: &'a Ui,
        setter: &'a ParamSetter<'a>,
        rect: Rect,
        place: f32,
        name: &str,
        power: Option<&BoolParam>,
    ) -> Self {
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
        Self { ui, setter, rect, place, on, knobs: 0, extras_left: rect.right() - 10.0 }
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
        knob(self.ui, self.setter, rect, label, param, origin, self.on);
        self.knobs += 1;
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
