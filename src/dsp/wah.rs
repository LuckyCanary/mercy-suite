use std::f32::consts::TAU;

use super::ladder::Ladder;
use super::shaper::{Curve, Shape};
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::{BLOCK, Frame, db_to_gain, gain_to_db, keep, lerp};

/// What a pedal does to the resonance and the level of the peak from heel to toe, and how much of
/// the lows it lets through. Set by hand after the way such pedals are described.
const PEDAL_RESONANCE: [f32; 2] = [1.1, 2.2];
const PEDAL_LEVEL: [f32; 2] = [1.15, 0.8];
const PEDAL_LOWS: f32 = 0.12;

/// How far apart, in dB, playing opens a low- or high-pass not at all and fully.
const PLAYED_DB: f32 = 40.0;
/// How far the wave moves the filter each way at full depth, on top of what else moves it.
const WAVE_OCTAVES: f32 = 4.0;
/// From here up the drive clips all of the sound, below it is mixed in.
const FULL_DRIVE_DB: f32 = 6.0;
const LOWEST_HZ: f32 = 20.0;

#[derive(Clone, Copy, PartialEq)]
pub enum WahKind {
    Band,
    /// A band that narrows and loses level on its way up and lets some lows through, like a
    /// pedal's.
    Pedal,
    LowPass,
    HighPass,
    /// A synthesizer's low-pass that clips inside its loop, 24 dB an octave.
    Ladder,
}

impl WahKind {
    fn is_band(self) -> bool {
        matches!(self, Self::Band | Self::Pedal)
    }
}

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
    pub kind: WahKind,
    /// 24 dB an octave instead of 12. The pedal has only the one slope.
    pub steep: bool,
    pub mover: WahMover,
    pub attack_ms: f32,
    pub release_ms: f32,
    /// Of the sweep or the wave.
    pub rate_hz: f32,
    /// How far a wave moves the filter while it doesn't sweep, from 0 to 1.
    pub wave: f32,
    /// At 0 only full-scale sound opens the filter all the way, at 1 sound at -40 dB does.
    pub sensitivity: f32,
    pub low_hz: f32,
    pub high_hz: f32,
    pub resonance: f32,
    /// Clips in front of the filter, which rounds the peaks the resonance raises. Off at 0.
    pub drive_db: f32,
    pub mix: f32,
}

/// A resonant filter moved between two frequencies, by a wave, by how hard you play or by hand.
pub struct Wah {
    sample_rate: f32,
    phase: f32,
    envelope: f32,
    /// How much of the pedal's behaviour is heard.
    pedal: Smooth,
    /// How much of the second stage is heard.
    steep: Smooth,
    /// Where the filter sits between Low and High, from 0 to 1.
    position: Smooth,
    /// In octaves.
    low: Smooth,
    high: Smooth,
    wave: Smooth,
    resonance: Smooth,
    drive: Smooth,
    /// How much of the sound the drive clips.
    driven: Smooth,
    /// The gain at the end of the last block.
    peak: Option<f32>,
    mix: Smooth,
    first: Glide,
    second: Glide,
    filters: [[Svf; 2]; 2],
    curves: [Curve; 2],
    ladder: Ladder,
    /// How much of the ladder is heard.
    ladder_share: Smooth,
}

impl Wah {
    pub fn new(sample_rate: f32) -> Self {
        let smooth = || Smooth::new(sample_rate, 20.0);
        Self {
            sample_rate,
            phase: 0.0,
            envelope: 0.0,
            pedal: smooth(),
            steep: smooth(),
            position: Smooth::new(sample_rate, 10.0),
            low: smooth(),
            high: smooth(),
            wave: smooth(),
            resonance: smooth(),
            drive: smooth(),
            driven: smooth(),
            peak: None,
            mix: smooth(),
            first: Glide::default(),
            second: Glide::default(),
            filters: Default::default(),
            curves: Default::default(),
            ladder: Ladder::new(sample_rate),
            ladder_share: smooth(),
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
                // A band reacts to the peaks of the notes. The others follow notes in dB all the
                // way down, so they close as evenly as notes fade.
                let open = if settings.kind.is_band() {
                    (self.envelope * 100f32.powf(settings.sensitivity)).min(1.0)
                } else {
                    let fully = 10.0 - 40.0 * settings.sensitivity;
                    (1.0 + (gain_to_db(self.envelope) - fully) / PLAYED_DB).clamp(0.0, 1.0)
                };
                if down { 1.0 - open } else { open }
            }
            WahMover::Position(position) => position,
        });
        let is_pedal = settings.kind == WahKind::Pedal;
        self.pedal.set(if is_pedal { 1.0 } else { 0.0 });
        self.steep.set(if settings.steep && !is_pedal { 1.0 } else { 0.0 });
        self.wave.set(if settings.mover == WahMover::Sweep { 0.0 } else { settings.wave });
        self.drive.set(db_to_gain(settings.drive_db));
        self.driven.set((settings.drive_db / FULL_DRIVE_DB).min(1.0));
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
        let wave = WAVE_OCTAVES * self.wave.advance(count) * (self.phase * TAU).sin();
        let highest = 0.45 * self.sample_rate;
        let hz = (low + (high - low) * position + wave).exp2().clamp(LOWEST_HZ, highest);
        let lows = pedal * PEDAL_LOWS;
        let steep = self.steep.advance(count);
        let shape = |q| match settings.kind {
            WahKind::Band | WahKind::Pedal => {
                Coefficients::band_and_lows(self.sample_rate, hz, q, lows)
            }
            WahKind::LowPass | WahKind::Ladder => Coefficients::low_pass(self.sample_rate, hz, q),
            WahKind::HighPass => Coefficients::high_pass(self.sample_rate, hz, q),
        };
        // Steep, the first stage stays flat so the resonance comes from the second alone.
        self.first.aim(shape(lerp(resonance, BUTTERWORTH_Q, steep)), count);
        self.second.aim(shape(resonance), count);
        // A narrower band passes less sound. Raising its peak along with the resonance keeps the
        // loudness about even.
        let target =
            if settings.kind.is_band() { resonance.sqrt() * over_travel(PEDAL_LEVEL) } else { 1.0 };
        let mut peak = self.peak.replace(target).unwrap_or(target);
        let step = (target - peak) / count as f32;

        let is_ladder = settings.kind == WahKind::Ladder;
        self.ladder_share.set(if is_ladder { 1.0 } else { 0.0 });
        let mut laddered = [[0.0; 2]; BLOCK];
        let plays_ladder = is_ladder || !self.ladder_share.is_settled();
        if plays_ladder {
            laddered[..count].copy_from_slice(frames);
            let drive = db_to_gain(settings.drive_db);
            self.ladder.process(hz, resonance, drive, &mut laddered[..count]);
        } else {
            self.ladder.reset();
        }

        for (frame, laddered) in frames.iter_mut().zip(laddered) {
            let first = self.first.next();
            let second = self.second.next();
            let drive = self.drive.next();
            let driven = self.driven.next();
            // Drive raises quiet sound by half as many dB as it is turned up and rounds off loud
            // peaks, so the level rises less than the drive does.
            let makeup = 1.0 / drive.sqrt();
            let mix = self.mix.next();
            peak += step;
            let ladder_share = self.ladder_share.next();
            let sides = self.filters.iter_mut().zip(&mut self.curves).zip(laddered);
            for (sample, (([one, two], curve), laddered)) in frame.iter_mut().zip(sides) {
                let mut input = *sample;
                if driven > 0.0 {
                    let pressed = drive * input;
                    let clipped = pressed + curve.added(Shape::Soft, pressed);
                    input = lerp(input, clipped * makeup, driven);
                }
                let mut filtered = one.process(&first, input);
                if steep > 0.0 {
                    filtered = lerp(filtered, two.process(&second, filtered), steep);
                }
                let wet = lerp(peak * filtered, laddered, ladder_share);
                *sample = lerp(*sample, wet, mix);
            }
        }
    }

    fn reset(&mut self) {
        self.envelope = 0.0;
        for smooth in [
            &mut self.position,
            &mut self.pedal,
            &mut self.steep,
            &mut self.low,
            &mut self.high,
            &mut self.wave,
            &mut self.resonance,
            &mut self.drive,
            &mut self.driven,
            &mut self.mix,
            &mut self.ladder_share,
        ] {
            smooth.reset();
        }
        self.peak = None;
        self.first.reset();
        self.second.reset();
        self.filters = Default::default();
        self.curves = Default::default();
        self.ladder.reset();
    }

    fn align(&mut self, phase: f32) {
        self.phase = phase;
    }
}
