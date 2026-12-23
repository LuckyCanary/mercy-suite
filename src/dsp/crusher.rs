use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::{Frame, keep, lerp};

/// Tone above this, just short of the knob's end, is off, and the sound is left alone.
const OPEN_HZ: f32 = 19_900.0;
/// How long the steps take to follow a note as it dies.
const FOLLOW_MS: f32 = 60.0;
/// The quietest playing the steps shrink for, -60 dB, so noise isn't crushed as loud as notes.
const QUIETEST: f32 = 0.001;

#[derive(Clone)]
pub struct CrusherSettings {
    /// From 1 to 16, in fractions too.
    pub bits: f32,
    /// How many samples each held sample lasts, at least 1.
    pub downsample: f32,
    /// How far the steps shrink with the playing, up to 1. Fixed steps swallow quiet notes.
    pub follow: f32,
    pub tone_hz: f32,
    pub mix: f32,
}

/// Fewer bits and a lower sample rate, for lo-fi grit. The steps and the harsh tones they fold
/// back are the point, so nothing smooths them.
pub struct Crusher {
    /// Progress towards the next held sample.
    phase: f32,
    held: Frame,
    /// The peaks of the louder side.
    size: f32,
    size_keep: f32,
    follow: Smooth,
    sample_rate: f32,
    /// In octaves.
    tone: Smooth,
    tone_filter: Glide,
    filters: [Svf; 2],
    mix: Smooth,
}

impl Crusher {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            phase: 1.0,
            held: [0.0; 2],
            size: 0.0,
            size_keep: keep(sample_rate, FOLLOW_MS),
            follow: Smooth::new(sample_rate, 20.0),
            sample_rate,
            tone: Smooth::new(sample_rate, 20.0),
            tone_filter: Glide::default(),
            filters: Default::default(),
            mix: Smooth::new(sample_rate, 20.0),
        }
    }
}

impl Effect for Crusher {
    type Settings = CrusherSettings;

    fn mix(settings: &mut CrusherSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &CrusherSettings, frames: &mut [Frame]) {
        self.follow.set(settings.follow);
        self.tone.set(settings.tone_hz.log2());
        self.mix.set(settings.mix);
        let tone_hz = self.tone.advance(frames.len()).exp2();
        let tone = Coefficients::low_pass(self.sample_rate, tone_hz, BUTTERWORTH_Q);
        self.tone_filter.aim(tone, frames.len());
        let filtered = ((OPEN_HZ - tone_hz) / 2_000.0).clamp(0.0, 1.0);
        let steps = (settings.bits - 1.0).exp2();
        let advance = 1.0 / settings.downsample.max(1.0);

        for frame in frames {
            let loudest = frame[0].abs().max(frame[1].abs());
            self.size = loudest.max(self.size * self.size_keep);
            let follow = self.follow.next();
            let tone = self.tone_filter.next();
            self.phase += advance;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                let steps = steps * self.size.clamp(QUIETEST, 1.0).powf(-follow);
                self.held = frame.map(|sample| (sample * steps).round() / steps);
            }
            let mix = self.mix.next();
            for ((sample, held), filter) in frame.iter_mut().zip(self.held).zip(&mut self.filters) {
                let wet = lerp(held, filter.process(&tone, held), filtered);
                *sample = lerp(*sample, wet, mix);
            }
        }
    }

    fn reset(&mut self) {
        self.phase = 1.0;
        self.held = [0.0; 2];
        self.size = 0.0;
        self.follow.reset();
        self.tone.reset();
        self.tone_filter.reset();
        self.filters = Default::default();
        self.mix.reset();
    }
}
