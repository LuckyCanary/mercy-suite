use std::f32::consts::{FRAC_2_PI, FRAC_PI_2};

use super::lift::Lift;
use super::oversample::Times4;
use super::shaper::{Curve, Shape};
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::twins::Twins;
use super::{BLOCK, Frame, db_to_gain, keep, lerp};

/// The level at which Drive leaves the loudness alone, about -16 dB. That is near the average
/// level of playing, so turning Drive up changes the sound more than its loudness.
const REFERENCE: f32 = 0.15;
/// Gain into the second clipping stage of Distortion and Fuzz.
const SECOND_STAGE: f32 = 3.0;
/// Below this the Lows knob works.
const LOWS_HZ: f32 = 200.0;
/// Lopsided clipping leaves an offset that would eat headroom further on.
const DC_HZ: f32 = 10.0;
/// Long enough that the shift follows the notes, not the single waves.
const LEVEL_MS: f32 = 15.0;
/// How far the Bias knob goes: how much lower the negative half clips, and how far the wave is
/// shifted. Any more shift and quiet notes behind loud ones start to choke.
const MOST_LOPSIDED: f32 = 0.25;
const MOST_BIAS: f32 = 0.7;
/// Turned up to its octave, a note is a wave that only touches zero, so its middle has to be
/// found before it can clip on both sides.
const OCTAVE_LOW_CUT_HZ: f32 = 60.0;

#[derive(Clone, Copy, PartialEq)]
pub enum DriveKind {
    Overdrive,
    Distortion,
    Fuzz,
    /// Little bass, much mid and even clipping, made to push an amp.
    Screamer,
    /// Hard-edged and buzzy.
    Hard,
    /// Smooth and endless, with a hollow in the mids.
    BigFuzz,
    /// Folds the wave over so that it sounds an octave up. Clearest on single high notes.
    Octave,
    /// Peaks turn back down instead of flattening, which rings like metal and moves with the
    /// playing.
    Folder,
    /// Even, gentle clipping of the whole range, for density more than dirt.
    Warm,
    /// Bends early and flattens late, with rounded highs and a lift in the lows.
    Tape,
    /// Lopsided and gentle, with all the bass.
    Tube,
}

#[derive(Clone)]
pub struct DriveSettings {
    pub kind: DriveKind,
    pub drive_db: f32,
    /// How much harder the lows are driven than the rest. Their level stays.
    pub lows_db: f32,
    /// Moves the bass cut before the clipping, in octaves from where the kind has it.
    pub low_cut_octaves: f32,
    /// From -1, both halves of the wave clipped alike, over 0, as the kind has it, to 1, as
    /// lopsided as it gets.
    pub bias: f32,
    /// After the clipping.
    pub mid_db: f32,
    pub tone_hz: f32,
    pub level_db: f32,
    /// How much louder softly played notes come out, no dirtier than they are.
    pub quiet_db: f32,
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
    /// Of the first stage. The second always rounds.
    shape: Shape,
    /// The share of the wave folded up to its octave before it clips.
    octave: f32,
    /// The bass cut between two stages. It also takes out the offset that lopsided clipping leaves,
    /// so the second stage clips around the middle again.
    coupling_hz: f32,
    /// How much louder the lows come out.
    lift_db: f32,
    /// The highs lost behind each stage, which keeps the second from clipping fizz.
    stage_top_hz: f32,
    /// The share of the sound that passes beside the clipping, with all its bass.
    clean: f32,
    /// Where the Mid knob works, and the mids with it in the middle.
    mid_hz: f32,
    mid_db: f32,
    /// Makes up for what the filters take away, as `drive_report` measures it.
    trim_db: f32,
}

impl DriveKind {
    fn voicing(self) -> Voicing {
        let plain = Voicing {
            gain: 1.0,
            lopsided: 1.0,
            bias: 0.0,
            low_cut_hz: 100.0,
            stages: 1,
            shape: Shape::Soft,
            octave: 0.0,
            coupling_hz: 50.0,
            lift_db: 0.0,
            stage_top_hz: 9_000.0,
            clean: 0.0,
            mid_hz: 700.0,
            mid_db: 0.0,
            trim_db: 0.0,
        };
        match self {
            Self::Overdrive => {
                Voicing { lopsided: 0.6, bias: 0.3, mid_db: 1.0, trim_db: -0.5, ..plain }
            }
            Self::Distortion => Voicing {
                gain: 4.0,
                low_cut_hz: 90.0,
                stages: 2,
                coupling_hz: 70.0,
                stage_top_hz: 7_500.0,
                mid_hz: 550.0,
                mid_db: -3.0,
                trim_db: 1.9,
                ..plain
            },
            Self::Fuzz => Voicing {
                gain: 12.0,
                lopsided: 0.35,
                bias: 0.5,
                low_cut_hz: 40.0,
                stages: 2,
                coupling_hz: 30.0,
                stage_top_hz: 6_500.0,
                mid_hz: 500.0,
                mid_db: 2.0,
                trim_db: -0.7,
                ..plain
            },
            Self::Screamer => Voicing {
                gain: 2.0,
                low_cut_hz: 300.0,
                stage_top_hz: 5_000.0,
                clean: 0.25,
                mid_hz: 720.0,
                mid_db: 4.0,
                trim_db: 1.5,
                ..plain
            },
            Self::Hard => Voicing {
                gain: 3.0,
                low_cut_hz: 120.0,
                shape: Shape::Hard,
                stage_top_hz: 7_000.0,
                mid_hz: 1_000.0,
                mid_db: 2.0,
                trim_db: -0.8,
                ..plain
            },
            Self::BigFuzz => Voicing {
                gain: 10.0,
                low_cut_hz: 50.0,
                stages: 2,
                coupling_hz: 80.0,
                stage_top_hz: 5_000.0,
                mid_hz: 900.0,
                mid_db: -8.0,
                trim_db: 0.2,
                ..plain
            },
            Self::Octave => Voicing {
                gain: 8.0,
                stages: 2,
                octave: 0.85,
                coupling_hz: 80.0,
                stage_top_hz: 7_000.0,
                mid_hz: 1_000.0,
                mid_db: 2.0,
                trim_db: -0.1,
                ..plain
            },
            Self::Folder => {
                Voicing { shape: Shape::Fold, low_cut_hz: 60.0, stage_top_hz: 11_000.0, ..plain }
            }
            Self::Warm => Voicing { low_cut_hz: 15.0, stage_top_hz: 30_000.0, ..plain },
            Self::Tape => Voicing {
                low_cut_hz: 25.0,
                shape: Shape::Slow,
                lift_db: 2.5,
                stage_top_hz: 7_500.0,
                trim_db: -0.5,
                ..plain
            },
            Self::Tube => Voicing {
                lopsided: 0.45,
                bias: 0.15,
                low_cut_hz: 25.0,
                stage_top_hz: 13_000.0,
                trim_db: -0.5,
                ..plain
            },
        }
    }
}

impl Voicing {
    /// With the Bias knob turned.
    fn biased(self, amount: f32) -> Self {
        let (lopsided, bias) = if amount >= 0.0 { (MOST_LOPSIDED, MOST_BIAS) } else { (1.0, 0.0) };
        Self {
            lopsided: lerp(self.lopsided, lopsided, amount.abs()),
            bias: lerp(self.bias, bias, amount.abs()),
            ..self
        }
    }

    /// The first stage without the averaging, to work out levels.
    fn shape(&self, driven: f32, lopsided: f32) -> f32 {
        let bend = |x: f32| match self.shape {
            Shape::Soft => x.tanh(),
            Shape::Slow => x / (1.0 + x * x).sqrt(),
            Shape::Hard => x.clamp(-1.0, 1.0),
            // The furthest it swings on the way there, not where it ends up, which may be zero.
            Shape::Fold => x.clamp(-FRAC_PI_2, FRAC_PI_2).sin(),
        };
        if driven >= 0.0 { bend(driven) } else { lopsided * bend(driven / lopsided) }
    }

    /// Half the swing of a sine at the reference level, shifted as its level would shift it.
    fn size(&self, drive: f32, lopsided: f32, bias: f32) -> f32 {
        let shift = bias * FRAC_2_PI * REFERENCE;
        // Folded up to its octave, a wave swings half as far.
        let swing = (1.0 - 0.5 * self.octave) * REFERENCE;
        let first = 0.5
            * (self.shape(drive * (shift + swing), lopsided)
                - self.shape(drive * (shift - swing), lopsided));
        if self.stages == 2 { (SECOND_STAGE * first).tanh() } else { first }
    }
}

/// Clipping with a choice of character, from a warm channel to fuzz pedals.
///
/// Clipping makes tones above what the sample rate can hold, which fold back as harsh noise.
/// Running at four times the sample rate and averaging the curve between samples both hold that
/// down. Dry and wet are mixed at the higher rate too, which keeps them in phase.
pub struct Drive {
    sample_rate: f32,
    drive: Smooth,
    level: Smooth,
    /// In octaves.
    tone: Smooth,
    mix: Smooth,
    lopsided: Smooth,
    bias: Smooth,
    clean: Smooth,
    /// In octaves.
    mid_pitch: Smooth,
    mid_db: Smooth,
    lows: Smooth,
    lift: Smooth,
    /// Raises the lows before the clipping, then lowers them again.
    shelves: [Glide; 2],
    low_cut: Glide,
    coupling: Glide,
    stage_top: Glide,
    mid_filter: Glide,
    tone_filter: Glide,
    octave_low_cut: Coefficients,
    dc: Coefficients,
    level_keep: f32,
    channels: [Channel; 2],
    twins: Twins,
    quiet: Lift,
    /// Whether the lift has heard the sound just before.
    is_lifting: bool,
}

#[derive(Clone)]
struct Channel {
    /// The average size of the input, which sets its shift.
    level: f32,
    oversampled: Times4,
    low_cut: Svf,
    shelves: [Svf; 2],
    octave: Svf,
    curves: [Curve; 2],
    coupling: Svf,
    tops: [Svf; 2],
    mid: Svf,
    tone: Svf,
    dc: Svf,
}

impl Drive {
    pub fn new(sample_rate: f32) -> Self {
        let channel = Channel {
            level: 0.0,
            oversampled: Times4::new(sample_rate),
            low_cut: Svf::default(),
            shelves: Default::default(),
            octave: Svf::default(),
            curves: Default::default(),
            coupling: Svf::default(),
            tops: Default::default(),
            mid: Svf::default(),
            tone: Svf::default(),
            dc: Svf::default(),
        };
        Self {
            sample_rate,
            drive: Smooth::new(sample_rate, 20.0),
            level: Smooth::new(sample_rate, 20.0),
            tone: Smooth::new(sample_rate, 20.0),
            mix: Smooth::new(sample_rate, 20.0),
            lopsided: Smooth::new(sample_rate, 20.0),
            bias: Smooth::new(sample_rate, 20.0),
            clean: Smooth::new(sample_rate, 20.0),
            mid_pitch: Smooth::new(sample_rate, 20.0),
            mid_db: Smooth::new(sample_rate, 20.0),
            lows: Smooth::new(sample_rate, 20.0),
            lift: Smooth::new(sample_rate, 20.0),
            shelves: Default::default(),
            low_cut: Glide::default(),
            coupling: Glide::default(),
            stage_top: Glide::default(),
            mid_filter: Glide::default(),
            tone_filter: Glide::default(),
            octave_low_cut: Coefficients::high_pass(
                4.0 * sample_rate,
                OCTAVE_LOW_CUT_HZ,
                BUTTERWORTH_Q,
            ),
            dc: Coefficients::high_pass(4.0 * sample_rate, DC_HZ, BUTTERWORTH_Q),
            level_keep: keep(sample_rate, LEVEL_MS),
            channels: [channel.clone(), channel],
            twins: Twins::new(sample_rate),
            quiet: Lift::new(sample_rate),
            is_lifting: false,
        }
    }
}

impl Effect for Drive {
    type Settings = DriveSettings;

    fn mix(settings: &mut DriveSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &DriveSettings, frames: &mut [Frame]) {
        let voicing = settings.kind.voicing().biased(settings.bias);
        // The kind's own gain glides along with the knob, so switching kinds doesn't jump as much.
        self.drive.set(voicing.gain * db_to_gain(settings.drive_db));
        self.level.set(db_to_gain(settings.level_db + voicing.trim_db));
        self.tone.set(settings.tone_hz.log2());
        self.mix.set(settings.mix);
        self.lopsided.set(voicing.lopsided);
        self.bias.set(voicing.bias);
        self.clean.set(voicing.clean);
        self.mid_pitch.set(voicing.mid_hz.log2());
        self.mid_db.set(voicing.mid_db + settings.mid_db);
        self.lows.set(settings.lows_db);
        self.lift.set(voicing.lift_db);
        let rate = 4.0 * self.sample_rate;
        let lows_db = self.lows.advance(frames.len());
        let lift_db = self.lift.advance(frames.len());
        for (glide, db) in self.shelves.iter_mut().zip([lows_db, lift_db - lows_db]) {
            let shelf = Coefficients::low_shelf(rate, LOWS_HZ, BUTTERWORTH_Q, db);
            glide.aim(shelf, frames.len());
        }
        let tone_hz = self.tone.advance(frames.len()).exp2();
        let low_cut_hz = voicing.low_cut_hz * settings.low_cut_octaves.exp2();
        self.low_cut.aim(Coefficients::high_pass(rate, low_cut_hz, BUTTERWORTH_Q), frames.len());
        let coupling = Coefficients::high_pass(rate, voicing.coupling_hz, BUTTERWORTH_Q);
        self.coupling.aim(coupling, frames.len());
        let stage_top = Coefficients::low_pass(rate, voicing.stage_top_hz, BUTTERWORTH_Q);
        self.stage_top.aim(stage_top, frames.len());
        let mid_hz = self.mid_pitch.advance(frames.len()).exp2();
        let mid_db = self.mid_db.advance(frames.len());
        self.mid_filter.aim(Coefficients::bell(rate, mid_hz, 0.7, mid_db), frames.len());
        self.tone_filter.aim(Coefficients::low_pass(rate, tone_hz, BUTTERWORTH_Q), frames.len());
        let (octave_low_cut, dc) = (self.octave_low_cut, self.dc);

        // At rest it costs nothing, and the sound stays as it was before there was one.
        let mut gains = [1.0; BLOCK];
        let is_lifting = settings.quiet_db > 0.0;
        if is_lifting || self.is_lifting {
            self.quiet.hear(settings.quiet_db, frames, &mut gains[..frames.len()]);
        }
        self.is_lifting = is_lifting;

        let count = self.twins.count(frames, &mut self.channels);
        for (frame, gain) in frames.iter_mut().zip(gains) {
            let low_cut = self.low_cut.next();
            let [raise, lower] = self.shelves.each_mut().map(Glide::next);
            let coupling = self.coupling.next();
            let stage_top = self.stage_top.next();
            let mid = self.mid_filter.next();
            let tone = self.tone_filter.next();
            let drive = self.drive.next();
            let mix = self.mix.next();
            let lopsided = self.lopsided.next();
            let bias = self.bias.next();
            let level = self.level.next();
            let even = REFERENCE / voicing.size(drive, lopsided, bias);
            let clean = self.clean.next();
            for (sample, channel) in frame.iter_mut().zip(&mut self.channels[..count]) {
                let Channel {
                    level: size,
                    oversampled,
                    low_cut: bass,
                    shelves,
                    octave,
                    curves,
                    coupling: gap,
                    tops,
                    mid: middle,
                    tone: treble,
                    dc: offsets,
                } = channel;
                *size = sample.abs() + (*size - sample.abs()) * self.level_keep;
                let shift = bias * *size;
                *sample = oversampled.process(*sample, |dry| {
                    let mut played = shelves[0].process(&raise, bass.process(&low_cut, dry));
                    if voicing.octave > 0.0 {
                        let folded = octave.process(&octave_low_cut, played.abs());
                        played = lerp(played, folded, voicing.octave);
                    }
                    let input = drive * (played + shift);
                    let mut wet = curves[0].process_lopsided(voicing.shape, input, lopsided);
                    wet = tops[0].process(&stage_top, wet);
                    if voicing.stages == 2 {
                        wet = curves[1].process(SECOND_STAGE * gap.process(&coupling, wet));
                        wet = tops[1].process(&stage_top, wet);
                    }
                    let wet = shelves[1].process(&lower, wet);
                    let wet = level * lerp(even * wet, dry, clean);
                    let wet = treble.process(&tone, middle.process(&mid, wet));
                    lerp(dry, offsets.process(&dc, wet), mix)
                });
                *sample *= gain;
            }
            if count == 1 {
                frame[1] = frame[0];
            }
        }
    }

    fn reset(&mut self) {
        for smooth in [
            &mut self.drive,
            &mut self.level,
            &mut self.tone,
            &mut self.mix,
            &mut self.lopsided,
            &mut self.bias,
            &mut self.clean,
            &mut self.mid_pitch,
            &mut self.mid_db,
            &mut self.lows,
            &mut self.lift,
        ] {
            smooth.reset();
        }
        self.shelves.iter_mut().for_each(Glide::reset);
        self.low_cut.reset();
        self.coupling.reset();
        self.stage_top.reset();
        self.mid_filter.reset();
        self.tone_filter.reset();
        self.twins.reset();
        self.quiet.reset();
        for channel in &mut self.channels {
            channel.level = 0.0;
            channel.oversampled.reset();
            channel.low_cut = Svf::default();
            channel.shelves = Default::default();
            channel.octave = Svf::default();
            channel.curves = Default::default();
            channel.coupling = Svf::default();
            channel.tops = Default::default();
            channel.mid = Svf::default();
            channel.tone = Svf::default();
            channel.dc = Svf::default();
        }
    }
}
