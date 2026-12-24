use super::oversample::Times4;
use super::shaper::{Curve, Shape};
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::twins::Twins;
use super::{Frame, db_to_gain, lerp};

/// The level at which Drive leaves the loudness alone, about -9 dB.
const REFERENCE: f32 = 0.35;
/// Below this the Lows knob works.
const LOWS_HZ: f32 = 200.0;
/// How low the negative half clips with Even all the way up.
const MOST_LOPSIDED: f32 = 0.3;
/// Lopsided clipping leaves an offset that would eat headroom further on.
const DC_HZ: f32 = 10.0;

#[derive(Clone)]
pub struct SaturationSettings {
    pub drive_db: f32,
    /// How much harder the lows are driven than the rest. Their level stays.
    pub lows_db: f32,
    /// Even harmonics, from none to 1.
    pub even: f32,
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
    lows: Smooth,
    /// Raises the lows before the curve, then lowers them again.
    shelves: [Glide; 2],
    even: Smooth,
    dc: Coefficients,
    mix: Smooth,
    channels: [Channel; 2],
    twins: Twins,
}

#[derive(Clone)]
struct Channel {
    oversampled: Times4,
    tone: Svf,
    shelves: [Svf; 2],
    dc: Svf,
    curve: Curve,
}

impl Saturation {
    pub fn new(sample_rate: f32) -> Self {
        let channel = Channel {
            oversampled: Times4::new(sample_rate),
            tone: Svf::default(),
            shelves: Default::default(),
            dc: Svf::default(),
            curve: Curve::default(),
        };
        Self {
            sample_rate,
            drive: Smooth::new(sample_rate, 20.0),
            tone: Smooth::new(sample_rate, 20.0),
            tone_filter: Glide::default(),
            lows: Smooth::new(sample_rate, 20.0),
            shelves: Default::default(),
            even: Smooth::new(sample_rate, 20.0),
            dc: Coefficients::high_pass(4.0 * sample_rate, DC_HZ, BUTTERWORTH_Q),
            mix: Smooth::new(sample_rate, 20.0),
            channels: [channel.clone(), channel],
            twins: Twins::new(sample_rate),
        }
    }
}

impl Effect for Saturation {
    type Settings = SaturationSettings;

    fn mix(settings: &mut SaturationSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &SaturationSettings, frames: &mut [Frame]) {
        self.drive.set(db_to_gain(settings.drive_db));
        self.tone.set(settings.tone_hz.log2());
        self.lows.set(settings.lows_db);
        self.even.set(settings.even);
        self.mix.set(settings.mix);
        let tone_hz = self.tone.advance(frames.len()).exp2();
        let tone = Coefficients::low_pass(4.0 * self.sample_rate, tone_hz, BUTTERWORTH_Q);

        self.tone_filter.aim(tone, frames.len());
        let lows_db = self.lows.advance(frames.len());
        for (glide, db) in self.shelves.iter_mut().zip([lows_db, -lows_db]) {
            let shelf = Coefficients::low_shelf(4.0 * self.sample_rate, LOWS_HZ, BUTTERWORTH_Q, db);
            glide.aim(shelf, frames.len());
        }
        let dc = self.dc;

        let count = self.twins.count(frames, &mut self.channels);
        for frame in frames {
            let tone = self.tone_filter.next();
            let [raise, lower] = self.shelves.each_mut().map(Glide::next);
            let even = self.even.next();
            let lopsided = lerp(1.0, MOST_LOPSIDED, even);
            // Without even harmonics there is no offset, and the sound is left alone.
            let centred = (10.0 * even).min(1.0);
            let drive = self.drive.next();
            let mix = self.mix.next();
            let driven = REFERENCE * drive;
            let swing = 0.5 * (driven.tanh() + lopsided * (driven / lopsided).tanh());
            let level = REFERENCE / swing;
            for (sample, channel) in frame.iter_mut().zip(&mut self.channels[..count]) {
                let Channel { oversampled, tone: filter, shelves, dc: offsets, curve } = channel;
                *sample = oversampled.process(*sample, |dry| {
                    let input = shelves[0].process(&raise, dry) * drive;
                    let bent = level * curve.process_lopsided(Shape::Soft, input, lopsided);
                    let wet = filter.process(&tone, shelves[1].process(&lower, bent));
                    let wet = lerp(wet, offsets.process(&dc, wet), centred);
                    lerp(dry, wet, mix)
                });
            }
            if count == 1 {
                frame[1] = frame[0];
            }
        }
    }

    fn reset(&mut self) {
        self.drive.reset();
        self.tone.reset();
        self.tone_filter.reset();
        self.lows.reset();
        self.shelves.iter_mut().for_each(Glide::reset);
        self.even.reset();
        self.mix.reset();
        self.twins.reset();
        for channel in &mut self.channels {
            channel.oversampled.reset();
            channel.tone = Svf::default();
            channel.shelves = Default::default();
            channel.dc = Svf::default();
            channel.curve = Curve::default();
        }
    }
}
