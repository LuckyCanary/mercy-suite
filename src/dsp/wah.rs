use std::f32::consts::TAU;

use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{Coefficients, Glide, Svf};
use super::{Frame, keep, lerp};

/// What a pedal does to the resonance and the level of the peak from heel to toe, and how much of
/// the lows it lets through. Set by hand after the way such pedals are described.
const PEDAL_RESONANCE: [f32; 2] = [1.1, 2.2];
const PEDAL_LEVEL: [f32; 2] = [1.15, 0.8];
const PEDAL_LOWS: f32 = 0.12;

/// What moves the filter between Low and High.
#[derive(Clone, Copy, PartialEq)]
pub enum WahMover {
    /// It sweeps by itself.
    Sweep,
    /// It opens the harder something is played, or closes if `down`.
    Envelope { down: bool },
    /// It stays at this place, from 0 to 1, like a foot on the pedal.
    Position(f32),
}

#[derive(Clone)]
pub struct WahSettings {
    /// A peak that narrows and loses level on its way up and lets some lows through, like a
    /// pedal's, instead of a plain band of constant shape.
    pub pedal: bool,
    pub mover: WahMover,
    pub attack_ms: f32,
    pub release_ms: f32,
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
    /// How much of the pedal's behaviour is heard.
    pedal: Smooth,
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
            pedal: smooth(),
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
        let attack = keep(self.sample_rate, settings.attack_ms);
        let release = keep(self.sample_rate, settings.release_ms);
        for frame in frames.iter() {
            let level = 0.5 * (frame[0].abs() + frame[1].abs());
            let keep = if level > self.envelope { attack } else { release };
            self.envelope = level + (self.envelope - level) * keep;
        }
        self.phase = (self.phase + settings.rate_hz * count as f32 / self.sample_rate).fract();
        self.position.set(match settings.mover {
            WahMover::Sweep => 0.5 - 0.5 * (self.phase * TAU).cos(),
            WahMover::Envelope { down } => {
                let open = (self.envelope * 100f32.powf(settings.sensitivity)).min(1.0);
                if down { 1.0 - open } else { open }
            }
            WahMover::Position(position) => position,
        });
        self.pedal.set(if settings.pedal { 1.0 } else { 0.0 });
        self.low.set(settings.low_hz.log2());
        self.high.set(settings.high_hz.log2());
        self.resonance.set(settings.resonance);
        self.mix.set(settings.mix);

        let position = self.position.advance(count);
        let low = self.low.advance(count);
        let high = self.high.advance(count);
        let resonance = self.resonance.advance(count);
        let pedal = self.pedal.advance(count);
        let over_travel = |[heel, toe]: [f32; 2]| lerp(1.0, lerp(heel, toe, position), pedal);
        let resonance = resonance * over_travel(PEDAL_RESONANCE);
        let hz = (low + (high - low) * position).exp2();
        let lows = pedal * PEDAL_LOWS;
        let shape = Coefficients::band_and_lows(self.sample_rate, hz, resonance, lows);
        self.glide.aim(shape, count);
        // A narrower band passes less sound. Raising its peak along with the resonance keeps the
        // loudness about even.
        let target = resonance.sqrt() * over_travel(PEDAL_LEVEL);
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
        for smooth in [
            &mut self.position,
            &mut self.pedal,
            &mut self.low,
            &mut self.high,
            &mut self.resonance,
            &mut self.mix,
        ] {
            smooth.reset();
        }
        self.peak = None;
        self.glide.reset();
        self.filters = Default::default();
    }
}
