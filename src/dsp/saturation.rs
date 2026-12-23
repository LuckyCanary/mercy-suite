use super::oversample::Oversampler;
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
    outer: Oversampler<10>,
    inner: Oversampler<4>,
    tone: Svf,
    curve: Curve,
}

/// `tanh`, averaged over the straight line from the previous input to the current one.
#[derive(Clone, Default)]
struct Curve {
    previous: f64,
    previous_integral: f64,
}

impl Curve {
    fn process(&mut self, input: f32) -> f32 {
        let input = f64::from(input);
        let integral = input.abs() + (-2.0 * input.abs()).exp().ln_1p() - std::f64::consts::LN_2;
        let step = input - self.previous;
        let output = if step.abs() < 1e-6 {
            (0.5 * (input + self.previous)).tanh()
        } else {
            (integral - self.previous_integral) / step
        };
        (self.previous, self.previous_integral) = (input, integral);
        output as f32
    }
}

impl Saturation {
    pub fn new(sample_rate: f32) -> Self {
        // Only what lies above 20 kHz may be lost, which leaves the first doubling a narrow gap.
        let transition = f64::from((0.5 * sample_rate - 20_000.0) / (2.0 * sample_rate));
        let channel = Channel {
            outer: Oversampler::new(transition.clamp(0.01, 0.12)),
            inner: Oversampler::new(0.12),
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
                let doubled = channel.outer.up(*sample).map(|sample| {
                    let quadrupled = channel.inner.up(sample).map(|dry| {
                        let wet =
                            channel.tone.process(&tone, level * channel.curve.process(dry * drive));
                        lerp(dry, wet, mix)
                    });
                    channel.inner.down(quadrupled)
                });
                *sample = channel.outer.down(doubled);
            }
        }
    }

    fn reset(&mut self) {
        self.drive.reset();
        self.tone.reset();
        self.tone_filter.reset();
        self.mix.reset();
        for channel in &mut self.channels {
            channel.outer.reset();
            channel.inner.reset();
            channel.tone = Svf::default();
            channel.curve = Curve::default();
        }
    }
}
