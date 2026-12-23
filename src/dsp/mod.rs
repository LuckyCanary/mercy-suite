//! The effects themselves. Nothing here knows about the plugin framework, so it can be tested offline.

pub mod chain;
mod chorus;
mod compressor;
mod delay;
mod delay_line;
mod eq;
mod filter;
mod limiter;
mod oversample;
mod reverb;
mod saturation;
mod slot;
mod smooth;
mod svf;
#[cfg(test)]
mod tests;

pub use chorus::ChorusSettings;
pub use compressor::CompressorSettings;
pub use delay::{DelaySettings, MAX_DELAY_SECONDS};
pub use eq::EqSettings;
pub use filter::FilterSettings;
pub use limiter::LimiterSettings;
pub use reverb::ReverbSettings;
pub use saturation::SaturationSettings;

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

/// Equal-power dry and wet gains, so the loudness holds steady across the Mix knob.
fn mix_gains(mix: f32) -> (f32, f32) {
    let (wet, dry) = (mix * std::f32::consts::FRAC_PI_2).sin_cos();
    (dry, wet)
}

/// Decaying feedback otherwise ends in denormal numbers, which are very slow on x86.
fn flush(value: f32) -> f32 {
    if value.abs() < 1e-15 { 0.0 } else { value }
}
