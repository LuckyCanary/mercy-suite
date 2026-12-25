use std::collections::BTreeMap;
use std::sync::Arc;

use nice_plug::prelude::*;
use nice_plug_egui::{EguiEditor, EguiEditorState, RepaintNotifier};

use super::control::Rendered;
use super::{Grid, TakeControl};
use crate::dsp::{BLOCK, Frame, Received};
use crate::editor::takes::{self, TakeEditor};

/// How long it takes to go from the take to the track as it is.
const SWITCH_SECONDS: f32 = 0.02;
const TAKE_KEY: &str = "take";
/// How far the edits count before they start over.
pub const EDITS: i32 = 1_000_000;

pub struct TakeParams {
    /// Plays the track as it is.
    pub bypass: BoolParam,
    /// Moves with every change to the notes, as hosts save the project's state for their undo when a
    /// parameter does.
    pub edits: IntParam,
    pub control: Arc<TakeControl>,
}

impl Default for TakeParams {
    fn default() -> Self {
        Self::with(TakeControl::default())
    }
}

impl TakeParams {
    pub fn with(control: TakeControl) -> Self {
        Self {
            bypass: BoolParam::new("Bypass", false).make_bypass(),
            edits: IntParam::new("Note Edits", 0, IntRange::Linear { min: 0, max: EDITS })
                .non_automatable(),
            control: Arc::new(control),
        }
    }
}

// SAFETY: the pointers lead to this object's own parameters, which live as long as it does.
unsafe impl Params for TakeParams {
    fn param_map(&self) -> Vec<(String, ParamPtr, String)> {
        let entry = |id: &str, param| (id.to_owned(), param, String::new());
        vec![entry("bypass", self.bypass.as_ptr()), entry("edits", self.edits.as_ptr())]
    }

    fn serialize_fields(&self) -> BTreeMap<String, String> {
        BTreeMap::from([(TAKE_KEY.to_owned(), self.control.save())])
    }

    fn deserialize_fields(&self, saved: &BTreeMap<String, String>) {
        self.control.restore(saved.get(TAKE_KEY).map_or("", String::as_str));
    }
}

/// The audio thread's side of a take.
pub struct Player {
    rendered: Received<Rendered>,
    /// From 0, the track, to 1, the take.
    share: f32,
    step: f32,
}

impl Player {
    pub fn new(rate: f32) -> Self {
        Self { rendered: Received::new(rate), share: 1.0, step: 1.0 / (SWITCH_SECONDS * rate) }
    }

    pub fn reset(&mut self) {
        self.rendered.reset(|_| {});
    }

    /// Puts the take over the track, from this place in the song on. While it stands, or while a
    /// new take is recorded, the track is heard as it is.
    pub fn process(
        &mut self,
        control: &TakeControl,
        song: Option<i64>,
        plays: bool,
        left: &mut [f32],
        right: &mut [f32],
    ) {
        let mut place = song;
        for (left, right) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)) {
            self.rendered.update(&control.rendered);
            let mut track = [[0.0; 2]; BLOCK];
            let track = &mut track[..left.len()];
            for ((frame, left), right) in track.iter_mut().zip(&*left).zip(&*right) {
                *frame = [*left, *right];
            }
            let mut take = [[0.0; 2]; BLOCK];
            let take = &mut take[..left.len()];
            take.copy_from_slice(track);
            if let Some(place) = &mut place {
                let from = *place;
                // Without anything there it would be silent.
                if self.rendered.now().is_some() {
                    self.rendered.play(take, |rendered, output: &mut [Frame]| {
                        output.copy_from_slice(track);
                        rendered.play(from, output);
                    });
                }
                *place += track.len() as i64;
            }
            for (at, (left, right)) in left.iter_mut().zip(right).enumerate() {
                let step = if plays { self.step } else { -self.step };
                self.share = (self.share + step).clamp(0.0, 1.0);
                if self.share > 0.0 {
                    *left = track[at][0] + self.share * (take[at][0] - track[at][0]);
                    *right = track[at][1] + self.share * (take[at][1] - track[at][1]);
                }
            }
        }
    }
}

pub struct MercyNotes {
    params: Arc<TakeParams>,
    editor_state: Arc<EguiEditorState>,
    repaint: RepaintNotifier,
    player: Player,
    mono_input: bool,
}

impl Default for MercyNotes {
    fn default() -> Self {
        Self {
            params: Arc::default(),
            editor_state: EguiEditorState::from_size(takes::WINDOW_SIZE, 1.0),
            repaint: RepaintNotifier::new(),
            // The host's sample rate replaces this one in `activate`.
            player: Player::new(48_000.0),
            mono_input: false,
        }
    }
}

/// Where the song is, from the start of its bar.
fn grid(transport: &Transport) -> Option<Grid> {
    let (count, unit) = (transport.time_sig_numerator?, transport.time_sig_denominator?);
    let beats = transport.pos_beats()?;
    let bar = 4.0 * f64::from(count) / f64::from(unit);
    let beat = match transport.bar_start_pos_beats {
        // Some hosts are a bar behind here at the bar line itself.
        Some(start) => (beats - start).rem_euclid(bar),
        None => beats.rem_euclid(bar),
    };
    Grid::new(transport.tempo?, beat, count, unit)
}

pub enum Task {
    /// Goes through what was just recorded.
    Finish,
}

impl Plugin for MercyNotes {
    const NAME: &'static str = "Mercy Notes";
    const VENDOR: &'static str = "Mercy";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
    ];

    type Editor = EguiEditor<TakeEditor>;
    type SysExMessage = ();
    type BackgroundTask = Task;

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn task_executor(&mut self) -> TaskExecutor<Self> {
        let control = self.params.control.clone();
        Box::new(move |Task::Finish| control.finish())
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        takes::create(self.params.clone(), self.editor_state.clone(), self.repaint.clone())
    }

    fn activate(
        &mut self,
        audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.mono_input = audio_io_layout.main_input_channels == NonZeroU32::new(1);
        self.player = Player::new(buffer_config.sample_rate);
        self.params.control.activate(buffer_config.sample_rate);
        true
    }

    fn reset(&mut self) {
        self.player.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let transport = context.transport();
        let rate = transport.sample_rate;
        let song = transport.pos_samples().filter(|_| transport.playing);
        let grid = grid(transport);
        let [left, right] = buffer.as_slice() else {
            return ProcessStatus::Error("Mercy Notes needs a stereo output");
        };
        // The host only fills the first channel.
        if self.mono_input {
            right.copy_from_slice(left);
        }
        let control = &self.params.control;
        if control.hear(song, grid, left, right, rate) {
            context.execute_background(Task::Finish);
        }
        let plays = !self.params.bypass.value() && control.stage() == super::Stage::Idle;
        self.player.process(control, song, plays, left, right);
        if self.editor_state.is_open() {
            self.repaint.request_repaint();
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for MercyNotes {
    const CLAP_ID: &'static str = "eightfold.note-editor";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Moves single notes of a recorded take");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::PitchCorrection];
}

impl Vst3Plugin for MercyNotes {
    // Projects find the plugin by this id, so it must never change.
    const VST3_CLASS_ID: [u8; 16] = *b"MercyNotesEditor";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::PitchShift];
}
