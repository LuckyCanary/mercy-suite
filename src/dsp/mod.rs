//! The effects themselves. Nothing here knows about the plugin framework, so it can be tested offline.

mod acoustic;
mod amp;
mod body;
mod cabinet;
mod capture;
pub mod chain;
mod chorus;
mod compressor;
mod convolver;
pub mod copies;
mod crusher;
mod delay;
mod delay_line;
mod doubler;
mod drive;
mod ducker;
mod eq;
mod fft;
mod filter;
mod flanger;
mod gate;
mod glitch;
mod handover;
mod layer;
mod limiter;
pub mod loudness;
pub mod modulation;
mod octaver;
mod onsets;
mod oversample;
mod phaser;
mod pitch;
mod pump;
mod resample;
mod response;
mod reverb;
mod ring_mod;
mod rotary;
mod run;
mod saturation;
mod sequencer;
mod shaper;
mod slot;
mod smooth;
mod split;
mod stages;
pub mod subchain;
mod sustainer;
mod svf;
mod swell;
mod synth_filter;
mod synth_voice;
#[cfg(test)]
mod tests;
mod trance_gate;
mod tremolo;
pub mod triggers;
pub mod tuner;
mod twins;
mod vocoder;
mod wah;
mod width;
mod wood;

pub use acoustic::{AcousticKind, AcousticSettings};
pub use amp::{AmpKind, AmpSettings};
pub use body::BodyKind;
pub use cabinet::{CabinetKind, CabinetSettings, HIGHEST_CUT, LOWEST_CUT, MOST_ALIGN_MS};
pub use capture::Capture;
#[cfg(test)]
pub use capture::tests as capture_files;
pub use chorus::ChorusSettings;
pub use compressor::CompressorSettings;
pub use convolver::Convolver;
pub use crusher::CrusherSettings;
pub use delay::{DelayKind, DelaySettings, MAX_DELAY_SECONDS};
pub use drive::{DriveKind, DriveSettings};
pub use eq::EqSettings;
pub use filter::FilterSettings;
pub use flanger::FlangerSettings;
pub use gate::GateSettings;
pub use glitch::{GlitchMode, GlitchSettings};
pub use handover::Handover;
pub use layer::{Cycles, LayerSettings, Reduction};
pub use limiter::LimiterSettings;
pub use octaver::OctaverSettings;
pub use phaser::PhaserSettings;
pub use pitch::{AutotuneSettings, PitchSettings, Scale, Voice};
pub use pump::PumpSettings;
pub use response::{Audio, convolver};
pub use reverb::{HIGHEST_CUT_HZ, ReverbKind, ReverbSettings};
pub use ring_mod::{RingModSettings, RingMode};
pub use rotary::RotarySettings;
pub use saturation::SaturationSettings;
pub use sequencer::SequencerSettings;
pub use split::{ReturnSettings, SplitSettings};
pub use stages::{EffectSettings, Stage};
pub use sustainer::{Harmonic, SustainerSettings};
pub use swell::SwellSettings;
pub use synth_filter::{FilterKind, SynthFilterSettings};
pub use synth_voice::{SynthVoiceSettings, Wave};
pub use trance_gate::{STEPS, TranceGateSettings};
pub use tremolo::TremoloSettings;
pub use vocoder::VocoderSettings;
pub use wah::{WahMover, WahSettings};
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

fn lerp(from: f32, to: f32, amount: f32) -> f32 {
    from + (to - from) * amount
}

/// How much of the distance to its target a one-pole follower keeps per sample, for a time
/// constant in milliseconds.
fn keep(sample_rate: f32, milliseconds: f32) -> f32 {
    (-1000.0 / (milliseconds * sample_rate)).exp()
}

/// Equal-power dry and wet gains, so the loudness holds steady across the Mix knob.
fn mix_gains(mix: f32) -> (f32, f32) {
    let (wet, dry) = (mix * std::f32::consts::FRAC_PI_2).sin_cos();
    (dry, wet)
}

/// Decaying feedback otherwise ends in denormal numbers, which are very slow on x86.
fn flush(value: f32) -> f32 {
    if value.abs() < 1e-15 { 0.0 } else { value }
}
