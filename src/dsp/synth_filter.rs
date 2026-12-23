use std::f32::consts::TAU;

use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::{Frame, db_to_gain, gain_to_db, keep, lerp};

const ENVELOPE_ATTACK_MS: f32 = 2.0;
const ENVELOPE_RELEASE_MS: f32 = 150.0;
/// Playing this loud or louder opens the envelope fully, and this quiet not at all.
const LOUD_DB: f32 = -10.0;
const QUIET_DB: f32 = -50.0;
/// How far the envelope and the wave can each move the cutoff, at full amount.
const SWEEP_OCTAVES: f32 = 4.0;
const LOWEST_HZ: f32 = 20.0;

#[derive(Clone, Copy, PartialEq)]
pub enum FilterKind {
    Low,
    Band,
    High,
}

#[derive(Clone)]
pub struct SynthFilterSettings {
    pub kind: FilterKind,
    /// 24 dB an octave instead of 12.
    pub steep: bool,
    pub cutoff_hz: f32,
    pub resonance: f32,
    /// How far playing harder moves the cutoff, from -1 (down) to 1 (up).
    pub envelope: f32,
    /// How far the wave moves the cutoff, from 0 to 1.
    pub lfo_depth: f32,
    pub lfo_rate_hz: f32,
    pub drive_db: f32,
    pub mix: f32,
}

/// A resonant filter like a synthesizer's, opened by how hard each note is picked and swept by a
/// wave in time with the song. Drive in front of it rounds the peaks the resonance raises.
pub struct SynthFilter {
    sample_rate: f32,
    phase: f32,
    envelope: f32,
    attack: f32,
    release: f32,
    /// In octaves.
    cutoff: Smooth,
    resonance: Smooth,
    drive: Smooth,
    mix: Smooth,
    first: Glide,
    second: Glide,
    filters: [[Svf; 2]; 2],
}

impl SynthFilter {
    pub fn new(sample_rate: f32) -> Self {
        let smooth = || Smooth::new(sample_rate, 20.0);
        Self {
            sample_rate,
            phase: 0.0,
            envelope: 0.0,
            attack: keep(sample_rate, ENVELOPE_ATTACK_MS),
            release: keep(sample_rate, ENVELOPE_RELEASE_MS),
            cutoff: smooth(),
            resonance: smooth(),
            drive: smooth(),
            mix: smooth(),
            first: Glide::default(),
            second: Glide::default(),
            filters: Default::default(),
        }
    }
}

fn coefficients(kind: FilterKind, sample_rate: f32, hz: f32, q: f32) -> Coefficients {
    match kind {
        FilterKind::Low => Coefficients::low_pass(sample_rate, hz, q),
        FilterKind::Band => Coefficients::band_pass(sample_rate, hz, q),
        FilterKind::High => Coefficients::high_pass(sample_rate, hz, q),
    }
}

impl Effect for SynthFilter {
    type Settings = SynthFilterSettings;

    fn mix(settings: &mut SynthFilterSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &SynthFilterSettings, frames: &mut [Frame]) {
        let count = frames.len();
        for frame in frames.iter() {
            let level = frame[0].abs().max(frame[1].abs());
            let keep = if level > self.envelope { self.attack } else { self.release };
            self.envelope = level + (self.envelope - level) * keep;
        }
        self.phase = (self.phase + settings.lfo_rate_hz * count as f32 / self.sample_rate).fract();
        let opened =
            ((gain_to_db(self.envelope) - QUIET_DB) / (LOUD_DB - QUIET_DB)).clamp(0.0, 1.0);
        let wave = (self.phase * TAU).sin();
        self.cutoff.set(
            settings.cutoff_hz.log2()
                + SWEEP_OCTAVES * (settings.envelope * opened + settings.lfo_depth * wave),
        );
        self.resonance.set(settings.resonance);
        self.drive.set(db_to_gain(settings.drive_db));
        self.mix.set(settings.mix);

        let highest = 0.45 * self.sample_rate;
        let hz = self.cutoff.advance(count).exp2().clamp(LOWEST_HZ, highest);
        let resonance = self.resonance.advance(count);
        // Steep, the first stage stays flat so the resonance comes from the second alone.
        let (first_q, second_q) =
            if settings.steep { (BUTTERWORTH_Q, resonance) } else { (resonance, resonance) };
        self.first.aim(coefficients(settings.kind, self.sample_rate, hz, first_q), count);
        self.second.aim(coefficients(settings.kind, self.sample_rate, hz, second_q), count);

        for frame in frames {
            let first = self.first.next();
            let second = self.second.next();
            let drive = self.drive.next();
            // Drive raises quiet sound by half as many dB as it is turned up and rounds off loud
            // peaks, so the level rises less than the drive does.
            let makeup = 1.0 / drive.sqrt();
            let mix = self.mix.next();
            for (sample, [one, two]) in frame.iter_mut().zip(&mut self.filters) {
                let driven = (drive * *sample).tanh() * makeup;
                let mut filtered = one.process(&first, driven);
                if settings.steep {
                    filtered = two.process(&second, filtered);
                }
                *sample = lerp(*sample, filtered, mix);
            }
        }
    }

    fn reset(&mut self) {
        self.envelope = 0.0;
        for smooth in [&mut self.cutoff, &mut self.resonance, &mut self.drive, &mut self.mix] {
            smooth.reset();
        }
        self.first.reset();
        self.second.reset();
        self.filters = Default::default();
    }

    fn align(&mut self, phase: f32) {
        self.phase = phase;
    }
}
