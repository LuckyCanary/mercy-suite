use super::oversample::Times4;
use super::shaper::Curve;
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::{Frame, db_to_gain, lerp};

/// The level at which Drive leaves the loudness alone, about -9 dB.
const REFERENCE: f32 = 0.35;

pub struct SaturationSettings {
    pub drive_db: f32,
    pub tone_hz: f32,
    pub mix: f32,
}

/// Distortion makes tones above what the sample rate can hold, which fold back as harsh noise.
/// Running at four times the sample rate and averaging the curve between samples both hold that
/// down. Dry and wet are mixed at the higher rate too, which keeps them in phase.
pub struct Saturation {
    sample_rate: f32,
    drive: Smooth,
    /// In octaves.
    tone: Smooth,
    tone_filter: Glide,
    mix: Smooth,
    channels: [Channel; 2],
}

#[derive(Clone)]
struct Channel {
    oversampled: Times4,
    tone: Svf,
    curve: Curve,
}

impl Saturation {
    pub fn new(sample_rate: f32) -> Self {
        let channel = Channel {
            oversampled: Times4::new(sample_rate),
            tone: Svf::default(),
            curve: Curve::default(),
        };
        Self {
            sample_rate,
            drive: Smooth::new(sample_rate, 20.0),
            tone: Smooth::new(sample_rate, 20.0),
            tone_filter: Glide::default(),
            mix: Smooth::new(sample_rate, 20.0),
            channels: [channel.clone(), channel],
        }
    }
}

impl Effect for Saturation {
    type Settings = SaturationSettings;

    fn process(&mut self, settings: &SaturationSettings, frames: &mut [Frame]) {
        self.drive.set(db_to_gain(settings.drive_db));
        self.tone.set(settings.tone_hz.log2());
        self.mix.set(settings.mix);
        let tone_hz = self.tone.advance(frames.len()).exp2();
        let tone = Coefficients::low_pass(4.0 * self.sample_rate, tone_hz, BUTTERWORTH_Q);

        self.tone_filter.aim(tone, frames.len());

        for frame in frames {
            let tone = self.tone_filter.next();
            let drive = self.drive.next();
            let mix = self.mix.next();
            let level = REFERENCE / (REFERENCE * drive).tanh();
            for (sample, channel) in frame.iter_mut().zip(&mut self.channels) {
                let Channel { oversampled, tone: filter, curve } = channel;
                *sample = oversampled.process(*sample, |dry| {
                    let wet = filter.process(&tone, level * curve.process(dry * drive));
                    lerp(dry, wet, mix)
                });
            }
        }
    }

    fn reset(&mut self) {
        self.drive.reset();
        self.tone.reset();
        self.tone_filter.reset();
        self.mix.reset();
        for channel in &mut self.channels {
            channel.oversampled.reset();
            channel.tone = Svf::default();
            channel.curve = Curve::default();
        }
    }
}
