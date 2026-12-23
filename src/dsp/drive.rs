use super::oversample::Times4;
use super::shaper::Curve;
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::{Frame, db_to_gain, keep, lerp};

/// The level at which Drive leaves the loudness alone, about -16 dB. That is near the average
/// level of playing, so turning Drive up changes the sound more than its loudness.
const REFERENCE: f32 = 0.15;
/// Gain into the second clipping stage of Distortion and Fuzz.
const SECOND_STAGE: f32 = 3.0;
/// Lopsided clipping leaves an offset that would eat headroom further on.
const DC_HZ: f32 = 10.0;
/// Long enough that the shift follows the notes, not the single waves.
const LEVEL_MS: f32 = 15.0;

#[derive(Clone, Copy, PartialEq)]
pub enum DriveKind {
    Overdrive,
    Distortion,
    Fuzz,
}

pub struct DriveSettings {
    pub kind: DriveKind,
    pub drive_db: f32,
    pub tone_hz: f32,
    pub level_db: f32,
    pub mix: f32,
}

/// How each kind is built: its gain, the bass it cuts before clipping so low notes don't turn to
/// mud, and its number of clipping stages.
///
/// Two things make the clipping lopsided, which adds even harmonics. Below 1, `lopsided` clips the
/// negative half lower than the positive one, which shows while a note is only partly clipped.
/// Fully clipped notes become squares, which only gain even harmonics when their two halves differ
/// in length, so `bias` also shifts the wave up by that share of its own level before clipping.
/// A fixed shift would do the same for loud notes, but at high gain it pins quiet ones to one
/// side, which silences them.
struct Voicing {
    gain: f32,
    lopsided: f32,
    bias: f32,
    low_cut_hz: f32,
    stages: usize,
}

impl DriveKind {
    fn voicing(self) -> Voicing {
        match self {
            Self::Overdrive => {
                Voicing { gain: 1.0, lopsided: 0.6, bias: 0.3, low_cut_hz: 100.0, stages: 1 }
            }
            Self::Distortion => {
                Voicing { gain: 4.0, lopsided: 1.0, bias: 0.0, low_cut_hz: 90.0, stages: 2 }
            }
            Self::Fuzz => {
                Voicing { gain: 12.0, lopsided: 0.35, bias: 0.5, low_cut_hz: 40.0, stages: 2 }
            }
        }
    }
}

impl Voicing {
    /// The clipping stages without the averaging, to work out levels.
    fn shape(&self, driven: f32) -> f32 {
        let first = if driven >= 0.0 {
            driven.tanh()
        } else {
            self.lopsided * (driven / self.lopsided).tanh()
        };
        if self.stages == 2 { (SECOND_STAGE * first).tanh() } else { first }
    }

    /// Half the swing of a sine at the reference level, shifted as its level would shift it.
    fn size(&self, drive: f32) -> f32 {
        let shift = self.bias * std::f32::consts::FRAC_2_PI * REFERENCE;
        0.5 * (self.shape(drive * (shift + REFERENCE)) - self.shape(drive * (shift - REFERENCE)))
    }
}

/// Pedal-style clipping at four times the sample rate, like [`Saturation`](super::saturation),
/// but harder and with a choice of character.
pub struct Drive {
    sample_rate: f32,
    drive: Smooth,
    level: Smooth,
    /// In octaves.
    tone: Smooth,
    mix: Smooth,
    low_cut: Glide,
    tone_filter: Glide,
    dc: Coefficients,
    level_keep: f32,
    channels: [Channel; 2],
}

#[derive(Clone)]
struct Channel {
    /// The average size of the input, which sets its shift.
    level: f32,
    oversampled: Times4,
    low_cut: Svf,
    curves: [Curve; 2],
    tone: Svf,
    dc: Svf,
}

impl Drive {
    pub fn new(sample_rate: f32) -> Self {
        let channel = Channel {
            level: 0.0,
            oversampled: Times4::new(sample_rate),
            low_cut: Svf::default(),
            curves: Default::default(),
            tone: Svf::default(),
            dc: Svf::default(),
        };
        Self {
            sample_rate,
            drive: Smooth::new(sample_rate, 20.0),
            level: Smooth::new(sample_rate, 20.0),
            tone: Smooth::new(sample_rate, 20.0),
            mix: Smooth::new(sample_rate, 20.0),
            low_cut: Glide::default(),
            tone_filter: Glide::default(),
            dc: Coefficients::high_pass(4.0 * sample_rate, DC_HZ, BUTTERWORTH_Q),
            level_keep: keep(sample_rate, LEVEL_MS),
            channels: [channel.clone(), channel],
        }
    }
}

impl Effect for Drive {
    type Settings = DriveSettings;

    fn process(&mut self, settings: &DriveSettings, frames: &mut [Frame]) {
        let voicing = settings.kind.voicing();
        // The kind's own gain glides along with the knob, so switching kinds doesn't jump as much.
        self.drive.set(voicing.gain * db_to_gain(settings.drive_db));
        self.level.set(db_to_gain(settings.level_db));
        self.tone.set(settings.tone_hz.log2());
        self.mix.set(settings.mix);
        let rate = 4.0 * self.sample_rate;
        let tone_hz = self.tone.advance(frames.len()).exp2();
        self.low_cut
            .aim(Coefficients::high_pass(rate, voicing.low_cut_hz, BUTTERWORTH_Q), frames.len());
        self.tone_filter.aim(Coefficients::low_pass(rate, tone_hz, BUTTERWORTH_Q), frames.len());
        let dc = self.dc;

        for frame in frames {
            let low_cut = self.low_cut.next();
            let tone = self.tone_filter.next();
            let drive = self.drive.next();
            let mix = self.mix.next();
            let level = self.level.next() * REFERENCE / voicing.size(drive);
            for (sample, channel) in frame.iter_mut().zip(&mut self.channels) {
                let Channel {
                    level: size,
                    oversampled,
                    low_cut: bass,
                    curves,
                    tone: treble,
                    dc: offsets,
                } = channel;
                *size = sample.abs() + (*size - sample.abs()) * self.level_keep;
                let shift = voicing.bias * *size;
                *sample = oversampled.process(*sample, |dry| {
                    let input = drive * (bass.process(&low_cut, dry) + shift);
                    let mut wet = curves[0].process_lopsided(input, voicing.lopsided);
                    if voicing.stages == 2 {
                        wet = curves[1].process(SECOND_STAGE * wet);
                    }
                    let wet = treble.process(&tone, level * wet);
                    lerp(dry, offsets.process(&dc, wet), mix)
                });
            }
        }
    }

    fn reset(&mut self) {
        for smooth in [&mut self.drive, &mut self.level, &mut self.tone, &mut self.mix] {
            smooth.reset();
        }
        self.low_cut.reset();
        self.tone_filter.reset();
        for channel in &mut self.channels {
            channel.level = 0.0;
            channel.oversampled.reset();
            channel.low_cut = Svf::default();
            channel.curves = Default::default();
            channel.tone = Svf::default();
            channel.dc = Svf::default();
        }
    }
}
