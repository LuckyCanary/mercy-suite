//! The effects themselves. Nothing here knows about the plugin framework, so it can be tested offline.

mod acoustic;
mod amp;
pub mod auto_level;
mod bands;
mod body;
mod cabinet;
mod capture;
pub mod catch;
pub mod chain;
mod compressor;
mod convolver;
pub mod copies;
mod crossover;
mod crusher;
mod delay;
mod delay_line;
pub mod double;
mod doubler;
mod drive;
mod ducker;
mod eq;
pub mod fft;
mod gate;
mod glitch;
pub mod handover;
mod ladder;
mod layer;
mod lift;
mod limiter;
pub mod looper;
pub mod loudness;
pub mod modulation;
mod modulator;
mod onsets;
mod oversample;
mod pitch;
pub mod report;
pub mod resample;
mod response;
mod reverb;
mod ring_mod;
mod run;
mod sequencer;
mod shaper;
mod slot;
pub mod smooth;
mod split;
mod stages;
pub mod subchain;
mod sustainer;
pub mod svf;
mod swell;
mod synth_voice;
pub mod tempo;
#[cfg(test)]
mod tests;
pub mod timing;
mod tremolo;
pub mod triggers;
pub mod tuner;
pub mod tuning;
mod twins;
mod vocoder;
mod wah;
mod width;
mod wood;

pub use acoustic::{AcousticKind, AcousticSettings};
pub use amp::{AmpKind, AmpSettings};
pub use body::BodyKind;
pub use cabinet::{
    CabinetKind, CabinetSettings, HIGHEST_CUT, LOWEST_CUT, MOST_ALIGN_MS, Mic, MicKind,
};
pub use capture::Capture;
#[cfg(test)]
pub use capture::tests as capture_files;
pub use compressor::{CompressorKind, CompressorSettings, wanted_reduction};
pub use convolver::Convolver;
pub use crossover::Range;
pub use crusher::CrusherSettings;
pub use delay::{DelayKind, DelaySettings, MAX_DELAY_SECONDS};
pub use drive::{DriveKind, DriveSettings};
pub use eq::{Bell, Cut, EqSettings};
pub use gate::GateSettings;
pub use glitch::{GlitchMode, GlitchSettings};
pub use handover::{Handover, Received, Shared};
pub use layer::{Cycles, LayerSettings, Reduction};
pub use limiter::LimiterSettings;
pub use modulator::{
    ChorusKind, ChorusSettings, FlangerKind, FlangerSettings, ModulatorSettings, PhaserKind,
    PhaserSettings, RotarySettings, RotarySpeed,
};
pub use pitch::{
    AutotuneSettings, OctaveSettings, PitchKind, PitchSettings, Scale, Shifting, Voice, sung_pitch,
};
pub use response::{Audio, convolver};
pub use reverb::{HIGHEST_CUT_HZ, ReverbKind, ReverbSettings};
pub use ring_mod::{RingModSettings, RingMode};
pub use sequencer::{SequencerSettings, Steps};
pub use split::{ReturnSettings, SplitSettings};
pub use stages::{EffectSettings, Stage};
pub use sustainer::{Harmonic, SustainerSettings};
pub use swell::SwellSettings;
pub use synth_voice::{SynthVoiceSettings, Wave};
pub use tremolo::{Restart, STEPS, TremoloKind, TremoloSettings};
pub use vocoder::VocoderSettings;
pub use wah::{WahKind, WahMover, WahSettings};
pub use width::{LONGEST_DOUBLE_MS, WidthKind, WidthSettings};

/// The first of each effect in the order the sound runs through them, each exactly once.
pub type Order = [Stage; Stage::ALL.len()];

/// How many chains play side by side. More can be added, but projects may use every one there is.
pub const LAYERS: usize = 3;

/// One stereo sample.
pub type Frame = [f32; 2];

/// Longest run of frames an effect is handed at once. Filter coefficients are updated once per run.
pub const BLOCK: usize = 32;

pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

pub fn gain_to_db(gain: f32) -> f32 {
    20.0 * gain.max(1e-6).log10()
}

/// An array whose parts are made one by one on the heap. Hosts load plugins on threads with as
/// little as a megabyte of stack, which layers with all their effects would soon fill.
pub fn on_heap<T, const N: usize>(make: impl FnMut(usize) -> T) -> Box<[T; N]> {
    let parts: Vec<T> = (0..N).map(make).collect();
    parts.try_into().unwrap_or_else(|_| unreachable!("as many as there is room for"))
}

fn lerp(from: f32, to: f32, amount: f32) -> f32 {
    from + (to - from) * amount
}

/// How much of the distance to its target a one-pole follower keeps per sample, for a time
/// constant in milliseconds.
fn keep(sample_rate: f32, milliseconds: f32) -> f32 {
    (-1000.0 / (milliseconds * sample_rate)).exp()
}

/// Equal-power dry and wet gains, so the loudness holds steady across the Mix knob.
pub fn mix_gains(mix: f32) -> (f32, f32) {
    let (wet, dry) = (mix * std::f32::consts::FRAC_PI_2).sin_cos();
    (dry, wet)
}

/// Decaying feedback otherwise ends in denormal numbers, which are very slow on x86.
fn flush(value: f32) -> f32 {
    if value.abs() < 1e-15 { 0.0 } else { value }
}
