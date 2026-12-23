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
const COLUMNS: usize = 2;
const ROWS: usize = 4;
/// The largest effects have five knobs.
const CARD: Vec2 = vec2(5.0 * KNOB_SIZE.x + 10.0, TITLE_HEIGHT + KNOB_SIZE.y);

pub const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(
    2.0 * MARGIN + COLUMNS as f32 * CARD.x + (COLUMNS - 1) as f32 * GAP,
    2.0 * MARGIN + HEADER_HEIGHT + ROWS as f32 * (CARD.y + GAP),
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
        let mut cards = (0..COLUMNS * ROWS).map(|index| {
            let cell = vec2((index % COLUMNS) as f32, (index / COLUMNS) as f32);
            Rect::from_min_size(top_left + cell * (CARD + Vec2::splat(GAP)), CARD)
        });
        let mut card = |name, power: &BoolParam| {
            Card::new(ui, setter, cards.next().expect("a cell for every effect"), name, power)
        };

        let filter = &params.filter;
        card("Filter", &filter.on)
            .knob("Low cut", &filter.low_cut)
            .knob("High cut", &filter.high_cut)
            .knob("Resonance", &filter.resonance);

        let eq = &params.eq;
        card("EQ", &eq.on)
            .centred_knob("Low", &eq.low)
            .centred_knob("Mid", &eq.mid)
            .knob("Mid freq", &eq.mid_frequency)
            .centred_knob("High", &eq.high);

        let compressor = &params.compressor;
        card("Compressor", &compressor.on)
            .reduction(self.bars.compressor_db)
            .knob("Threshold", &compressor.threshold)
            .knob("Ratio", &compressor.ratio)
            .knob("Attack", &compressor.attack)
            .knob("Release", &compressor.release)
            .knob("Makeup", &compressor.makeup);

        let saturation = &params.saturation;
        card("Saturation", &saturation.on)
            .knob("Drive", &saturation.drive)
            .knob("Tone", &saturation.tone)
            .knob("Mix", &saturation.mix);

        let chorus = &params.chorus;
        card("Chorus", &chorus.on)
            .knob("Rate", &chorus.rate)
            .knob("Depth", &chorus.depth)
            .knob("Mix", &chorus.mix);

        let delay = &params.delay;
        let delay_card = card("Delay", &delay.on).chip("Ping-pong", 62.0, &delay.ping_pong).chip(
            "Sync",
            38.0,
            &delay.sync,
        );
        let delay_card = if delay.sync.value() {
            delay_card.knob("Time", &delay.division)
        } else {
            delay_card.knob("Time", &delay.time)
        };
        delay_card
            .knob("Feedback", &delay.feedback)
            .knob("Tone", &delay.tone)
            .knob("Mix", &delay.mix);

        let reverb = &params.reverb;
        card("Reverb", &reverb.on)
            .knob("Pre-delay", &reverb.pre_delay)
            .knob("Size", &reverb.size)
            .knob("Decay", &reverb.decay)
            .knob("Damping", &reverb.damping)
            .knob("Mix", &reverb.mix);

        let limiter = &params.limiter;
        card("Limiter", &limiter.on)
            .reduction(self.bars.limiter_db)
            .knob("Gain", &limiter.gain)
            .knob("Ceiling", &limiter.ceiling)
            .knob("Release", &limiter.release);
    }

    fn draw_header(&self, ui: &mut Ui, host: &GuiContext, top_left: egui::Pos2) {
        let width = COLUMNS as f32 * CARD.x + (COLUMNS - 1) as f32 * GAP;
        let header = Rect::from_min_size(top_left, vec2(width, HEADER_HEIGHT));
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

/// One effect's panel, filled from the left with knobs and from the right of the title with extras.
struct Card<'a> {
    ui: &'a Ui,
    setter: &'a ParamSetter<'a>,
    rect: Rect,
    on: bool,
    knobs: usize,
    extras_left: f32,
}

impl<'a> Card<'a> {
    fn new(
        ui: &'a Ui,
        setter: &'a ParamSetter<'a>,
        rect: Rect,
        name: &str,
        power: &BoolParam,
    ) -> Self {
        ui.painter().rect_filled(rect, 6.0, theme::CARD);
        let switch =
            Rect::from_min_size(rect.min + vec2(4.0, 2.0), vec2(120.0, TITLE_HEIGHT - 2.0));
        power_switch(ui, setter, switch, name, power);
        Self { ui, setter, rect, on: power.value(), knobs: 0, extras_left: rect.right() - 10.0 }
    }

    fn knob<P: Param>(self, label: &str, param: &P) -> Self {
        self.place_knob(label, param, Origin::Minimum)
    }

    fn centred_knob<P: Param>(self, label: &str, param: &P) -> Self {
        self.place_knob(label, param, Origin::Centre)
    }

    fn place_knob<P: Param>(mut self, label: &str, param: &P, origin: Origin) -> Self {
        let offset = vec2(5.0 + self.knobs as f32 * KNOB_SIZE.x, TITLE_HEIGHT);
        let rect = Rect::from_min_size(self.rect.min + offset, KNOB_SIZE);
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
