use std::collections::BTreeMap;
use std::sync::Arc;

use nice_plug::prelude::*;
use nice_plug_egui::{EguiEditor, EguiEditorState, RepaintNotifier};

use super::{Channel, Track, Tracks};
use crate::editor::mix::{self, MixEditor};

const TRACK_KEY: &str = "track";
/// How far the edits count before they start over.
pub const EDITS: i32 = 1_000_000;

pub struct MixParams {
    pub bypass: BoolParam,
    /// Moves with every change in the window, so that the host knows the project changed.
    pub edits: IntParam,
    pub track: Arc<Track>,
}

impl Default for MixParams {
    fn default() -> Self {
        Self {
            bypass: BoolParam::new("Bypass", false).make_bypass(),
            edits: IntParam::new("Mix Edits", 0, IntRange::Linear { min: 0, max: EDITS })
                .non_automatable(),
            track: Arc::default(),
        }
    }
}

// SAFETY: the pointers lead to this object's own parameters, which live as long as it does.
unsafe impl Params for MixParams {
    fn param_map(&self) -> Vec<(String, ParamPtr, String)> {
        let entry = |id: &str, param| (id.to_owned(), param, String::new());
        vec![entry("bypass", self.bypass.as_ptr()), entry("edits", self.edits.as_ptr())]
    }

    fn serialize_fields(&self) -> BTreeMap<String, String> {
        BTreeMap::from([(TRACK_KEY.to_owned(), self.track.save())])
    }

    fn deserialize_fields(&self, saved: &BTreeMap<String, String>) {
        self.track.restore(saved.get(TRACK_KEY).map_or("", String::as_str));
    }
}

/// Measures a track and sets its level, and shows those of all tracks in its window.
pub struct MercyMix {
    params: Arc<MixParams>,
    editor_state: Arc<EguiEditorState>,
    repaint: RepaintNotifier,
    channel: Channel,
    mono_input: bool,
}

impl Default for MercyMix {
    fn default() -> Self {
        Self {
            params: Arc::default(),
            editor_state: EguiEditorState::from_size(mix::WINDOW_SIZE, 1.0),
            repaint: RepaintNotifier::new(),
            // The host's sample rate replaces this one in `activate`.
            channel: Channel::new(48_000.0),
            mono_input: false,
        }
    }
}

impl Plugin for MercyMix {
    const NAME: &'static str = "Mercy Mix";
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

    type Editor = EguiEditor<MixEditor>;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        mix::create(self.params.clone(), self.editor_state.clone(), self.repaint.clone())
    }

    fn activate(
        &mut self,
        audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.mono_input = audio_io_layout.main_input_channels == NonZeroU32::new(1);
        self.channel = Channel::new(buffer_config.sample_rate);
        Tracks::shared().join(&self.params.track);
        true
    }

    fn reset(&mut self) {
        self.channel.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let [left, right] = buffer.as_slice() else {
            return ProcessStatus::Error("Mercy Mix needs a stereo output");
        };
        // The host only fills the first channel.
        if self.mono_input {
            right.copy_from_slice(left);
        }
        if !self.params.bypass.value() {
            self.channel.process(&self.params.track, context.transport().playing, left, right);
        }
        if self.editor_state.is_open() {
            self.repaint.request_repaint();
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for MercyMix {
    const CLAP_ID: &'static str = "eightfold.mix";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("The levels of all tracks in one window");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mixing];
}

impl Vst3Plugin for MercyMix {
    // Projects find the plugin by this id, so it must never change.
    const VST3_CLASS_ID: [u8; 16] = *b"MercyMixAllLevel";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}
