use std::f32::consts::TAU;

use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{Coefficients, Glide, Svf};
use super::{Frame, keep, lerp};

const ENVELOPE_ATTACK_MS: f32 = 4.0;
const ENVELOPE_RELEASE_MS: f32 = 80.0;

#[derive(Clone)]
pub struct WahSettings {
    /// Follows the playing level instead of sweeping by itself.
    pub envelope: bool,
    pub rate_hz: f32,
    /// At 0 only full-scale sound opens the filter all the way, at 1 sound at -40 dB does.
    pub sensitivity: f32,
    pub low_hz: f32,
    pub high_hz: f32,
    pub resonance: f32,
    pub mix: f32,
}

/// A band-pass filter swept between two frequencies, by a slow wave or by how hard you play.
pub struct Wah {
    sample_rate: f32,
    phase: f32,
    envelope: f32,
    attack: f32,
    release: f32,
    /// Where the filter sits between Low and High, from 0 to 1.
    position: Smooth,
    /// In octaves.
    low: Smooth,
    high: Smooth,
    resonance: Smooth,
    /// The gain at the end of the last block.
    peak: Option<f32>,
    mix: Smooth,
    glide: Glide,
    filters: [Svf; 2],
}

impl Wah {
    pub fn new(sample_rate: f32) -> Self {
        let smooth = || Smooth::new(sample_rate, 20.0);
        Self {
            sample_rate,
            phase: 0.0,
            envelope: 0.0,
            attack: keep(sample_rate, ENVELOPE_ATTACK_MS),
            release: keep(sample_rate, ENVELOPE_RELEASE_MS),
            position: Smooth::new(sample_rate, 10.0),
            low: smooth(),
            high: smooth(),
            resonance: smooth(),
            peak: None,
            mix: smooth(),
            glide: Glide::default(),
            filters: Default::default(),
        }
    }
}

impl Effect for Wah {
    type Settings = WahSettings;

    fn mix(settings: &mut WahSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &WahSettings, frames: &mut [Frame]) {
        let count = frames.len();
        for frame in frames.iter() {
            let level = 0.5 * (frame[0].abs() + frame[1].abs());
            let keep = if level > self.envelope { self.attack } else { self.release };
            self.envelope = level + (self.envelope - level) * keep;
        }
        self.phase = (self.phase + settings.rate_hz * count as f32 / self.sample_rate).fract();
        self.position.set(if settings.envelope {
            (self.envelope * 100f32.powf(settings.sensitivity)).min(1.0)
        } else {
            0.5 - 0.5 * (self.phase * TAU).cos()
        });
        self.low.set(settings.low_hz.log2());
        self.high.set(settings.high_hz.log2());
        self.resonance.set(settings.resonance);
        self.mix.set(settings.mix);

        let position = self.position.advance(count);
        let low = self.low.advance(count);
        let high = self.high.advance(count);
        let resonance = self.resonance.advance(count);
        let hz = (low + (high - low) * position).exp2();
        self.glide.aim(Coefficients::band_pass(self.sample_rate, hz, resonance), count);
        // A narrower band passes less sound. Raising its peak along with the resonance keeps the
        // loudness about even.
        let target = resonance.sqrt();
        let mut peak = self.peak.replace(target).unwrap_or(target);
        let step = (target - peak) / count as f32;

        for frame in frames {
            let band = self.glide.next();
            let mix = self.mix.next();
            peak += step;
            for (sample, filter) in frame.iter_mut().zip(&mut self.filters) {
                *sample = lerp(*sample, peak * filter.process(&band, *sample), mix);
            }
        }
    }

    fn reset(&mut self) {
        self.envelope = 0.0;
        for smooth in
            [&mut self.position, &mut self.low, &mut self.high, &mut self.resonance, &mut self.mix]
        {
            smooth.reset();
        }
        self.peak = None;
        self.glide.reset();
        self.filters = Default::default();
    }
}
