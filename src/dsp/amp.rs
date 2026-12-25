use std::sync::Arc;

use super::capture::Capture;
use super::delay_line::{DelayLine, Tap};
use super::handover::{Handover, Received};
use super::oversample::Times4;
use super::shaper::{Curve, Shape};
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::twins::Twins;
use super::{BLOCK, Frame, db_to_gain, keep, lerp};

/// The level at which Gain and Master leave the loudness alone, as in the drive.
const REFERENCE: f32 = 0.15;
/// How far the wave shifts before the first stage, as a share of its own level, for how lopsided
/// the stage is. A fully clipped note is a square, which only gets the even harmonics of tubes
/// when its halves differ in length. See `Voicing` in the drive.
const SHIFT: f32 = 0.8;
/// Long enough that the shift follows the notes, not the single waves.
const SHIFT_MS: f32 = 15.0;
/// Above this the power stage and the speaker's coil lift the highs, where Presence works too.
const PRESENCE_HZ: f32 = 3_000.0;
const BASS_HZ: f32 = 120.0;
const TREBLE_HZ: f32 = 2_500.0;
/// How long the power supply takes to give way and to recover.
const SAG_MS: f32 = 60.0;
/// Where Gain leaves a capture as it was made: its default.
pub const CAPTURED_GAIN_DB: f32 = 18.0;
/// The mids of the tone knobs behind a capture.
const CAPTURE_MID_HZ: f32 = 650.0;
/// Takes out the offset a capture may add, far below anything it plays.
pub const OFFSET_HZ: f32 = 5.0;
const MOST_STAGES: usize = 3;
/// The bright switch of real amps lets highs past the gain knob, so it does the more the lower that
/// is, and nothing all the way up.
const BRIGHT_HZ: f32 = 1_600.0;
const MOST_BRIGHT_DB: f32 = 12.0;
const HIGHEST_GAIN_DB: f32 = 40.0;
/// How low one half clips with Bias all the way up.
const MOST_LOPSIDED: f32 = 0.25;

#[derive(Clone, Copy, PartialEq)]
pub enum AmpKind {
    /// Stays clear until pushed hard, scooped in the mids.
    Clean,
    /// Breaks up with the playing, forward in the mids.
    Crunch,
    /// Three stages into each other, with tight lows.
    HighGain,
    /// Keeps the lowest notes whole, and growls when pushed.
    Bass,
    /// Bright, and gives way early and softly.
    Chime,
    /// Drier and tighter than the high gain, with the low mids carved out.
    Modern,
}

#[derive(Clone)]
pub struct AmpSettings {
    pub kind: AmpKind,
    pub gain_db: f32,
    /// Moves the bass cut before the first stage, in octaves from where the kind has it.
    pub low_cut_octaves: f32,
    /// From -1, both halves of the wave clipped alike, over 0, as the kind has it, to 1, as
    /// lopsided as it gets.
    pub bias: f32,
    /// How much of the highs goes past the gain, from 0 to 1.
    pub bright: f32,
    pub bass_db: f32,
    pub mid_db: f32,
    pub treble_db: f32,
    /// The highs after the power stage.
    pub presence_db: f32,
    /// How hard the preamp pushes the power stage.
    pub master_db: f32,
    /// How far the power stage gives way: 1 as the kind does, 0 not at all.
    pub sag: f32,
    pub level_db: f32,
    pub mix: f32,
    /// A capture to play instead of the built-in amp, once there is one. It has its own low cut,
    /// bias, sag and power stage, so the knobs for those do nothing then.
    pub capture: Arc<Handover<Capture>>,
}

/// How each kind is built.
struct Voicing {
    gain: f32,
    /// The gain into each preamp stage after the first.
    stage_gains: &'static [f32],
    /// Each stage clips one half of the wave at this share of the other, and turns the wave over
    /// for the next, as tubes do.
    lopsided: f32,
    /// The bass cut before the first stage, so low notes don't turn to mud.
    low_cut_hz: f32,
    /// The fizz cut after the last preamp stage.
    high_cut_hz: f32,
    mid_hz: f32,
    /// The mids with the knob in the middle.
    mid_db: f32,
    /// How far the power stage's ceiling drops under a full load.
    sag: f32,
    /// The bass cut between two stages. It also takes out the offset that lopsided clipping
    /// leaves, so the next stage clips around the middle again.
    coupling_hz: f32,
    /// The highs each stage loses to the next, which keeps later stages from clipping fizz.
    stage_top_hz: f32,
    /// What the speaker makes of the power stage: a boost where its cone resonates and one
    /// towards the highs, in dB. An amp that corrects itself less has more of both.
    resonance: [f32; 2],
    lift_db: f32,
}

impl AmpKind {
    fn voicing(self) -> Voicing {
        match self {
            Self::Clean => Voicing {
                gain: 0.3,
                stage_gains: &[1.0],
                lopsided: 0.7,
                low_cut_hz: 60.0,
                high_cut_hz: 10_000.0,
                mid_hz: 500.0,
                mid_db: -4.0,
                sag: 0.2,
                coupling_hz: 20.0,
                stage_top_hz: 14_000.0,
                resonance: [95.0, 2.0],
                lift_db: 2.0,
            },
            Self::Crunch => Voicing {
                gain: 0.7,
                stage_gains: &[2.0],
                lopsided: 0.6,
                low_cut_hz: 110.0,
                high_cut_hz: 8_000.0,
                mid_hz: 700.0,
                mid_db: 2.0,
                sag: 0.35,
                coupling_hz: 35.0,
                stage_top_hz: 10_000.0,
                resonance: [105.0, 3.5],
                lift_db: 3.0,
            },
            Self::HighGain => Voicing {
                gain: 3.0,
                stage_gains: &[4.0, 4.0],
                lopsided: 0.6,
                low_cut_hz: 150.0,
                high_cut_hz: 6_500.0,
                mid_hz: 600.0,
                mid_db: -1.0,
                sag: 0.15,
                coupling_hz: 70.0,
                stage_top_hz: 8_000.0,
                resonance: [110.0, 4.0],
                lift_db: 3.0,
            },
            Self::Bass => Voicing {
                gain: 0.5,
                stage_gains: &[1.5],
                lopsided: 0.7,
                low_cut_hz: 25.0,
                high_cut_hz: 5_000.0,
                mid_hz: 800.0,
                mid_db: 1.0,
                sag: 0.25,
                coupling_hz: 20.0,
                stage_top_hz: 9_000.0,
                resonance: [60.0, 2.0],
                lift_db: 1.0,
            },
            // Set by ear from how such amps are described, and by `drive_report`, not measured.
            Self::Chime => Voicing {
                gain: 0.5,
                stage_gains: &[1.6],
                lopsided: 0.8,
                low_cut_hz: 150.0,
                high_cut_hz: 12_000.0,
                mid_hz: 1_100.0,
                mid_db: 1.0,
                sag: 0.45,
                coupling_hz: 40.0,
                stage_top_hz: 13_000.0,
                resonance: [100.0, 1.5],
                lift_db: 7.5,
            },
            Self::Modern => Voicing {
                gain: 3.5,
                stage_gains: &[5.0, 3.0],
                lopsided: 0.85,
                low_cut_hz: 220.0,
                high_cut_hz: 7_500.0,
                mid_hz: 450.0,
                mid_db: -4.0,
                sag: 0.05,
                coupling_hz: 90.0,
                stage_top_hz: 9_000.0,
                resonance: [85.0, 5.0],
                lift_db: 4.0,
            },
        }
    }
}

impl Voicing {
    /// The clipping stages without the filters and the sag, to work out levels.
    fn shape(&self, driven: f32, master: f32) -> f32 {
        let stage = |x: f32| {
            if x >= 0.0 { x.tanh() } else { self.lopsided * (x / self.lopsided).tanh() }
        };
        let preamp = self.stage_gains.iter().fold(stage(driven), |x, gain| -stage(-gain * x));
        (master * preamp).tanh()
    }

    /// Half the swing of a sine at the reference level.
    fn size(&self, gain: f32, master: f32) -> f32 {
        0.5 * (self.shape(gain * REFERENCE, master) - self.shape(-gain * REFERENCE, master))
    }
}

/// A capture and what the amp's knobs do around it.
struct Captured {
    capture: Received<Capture>,
    gain_db: Smooth,
    level: Smooth,
    tone: [Smooth; 3],
    mix: Smooth,
    /// Offset, bass, mid and treble.
    filters: [Glide; 4],
    states: [[Svf; 4]; 2],
    /// The sound without the amp, which has to wait for the capture's.
    dry: [DelayLine; 2],
    wait: Tap,
}

impl Captured {
    fn new(sample_rate: f32) -> Self {
        let smooth = || Smooth::new(sample_rate, 20.0);
        let longest = Capture::longest_latency(sample_rate);
        Self {
            capture: Received::new(sample_rate),
            gain_db: smooth(),
            level: smooth(),
            tone: std::array::from_fn(|_| smooth()),
            mix: smooth(),
            filters: Default::default(),
            states: Default::default(),
            dry: std::array::from_fn(|_| DelayLine::new(longest)),
            wait: Tap::new(sample_rate),
        }
    }

    fn latency(&self) -> usize {
        self.capture.now().map_or(0, Capture::latency)
    }

    fn process(&mut self, rate: f32, settings: &AmpSettings, frames: &mut [Frame]) {
        self.gain_db.set(settings.gain_db - CAPTURED_GAIN_DB);
        let before = self.gain_db.advance(0);
        let gain_db = [before, self.gain_db.advance(frames.len())];
        self.level.set(db_to_gain(settings.level_db));
        self.mix.set(settings.mix);
        let tone = [settings.bass_db, settings.mid_db, settings.treble_db];
        for (smooth, db) in self.tone.iter_mut().zip(tone) {
            smooth.set(db);
        }
        let [bass, mid, treble] = self.tone.each_mut().map(|smooth| smooth.advance(frames.len()));
        let targets = [
            Coefficients::high_pass(rate, OFFSET_HZ, BUTTERWORTH_Q),
            Coefficients::low_shelf(rate, BASS_HZ, BUTTERWORTH_Q, bass),
            Coefficients::bell(rate, CAPTURE_MID_HZ, 0.7, mid),
            Coefficients::high_shelf(rate, TREBLE_HZ, BUTTERWORTH_Q, treble),
        ];
        for (glide, target) in self.filters.iter_mut().zip(targets) {
            glide.aim(target, frames.len());
        }

        let late = self.latency();
        let mut sound = [[0.0; 2]; BLOCK];
        let sound = &mut sound[..frames.len()];
        self.capture.play(sound, |capture, sound| {
            sound.copy_from_slice(frames);
            capture.process(gain_db, sound);
        });
        for (frame, sound) in frames.iter_mut().zip(sound) {
            let filters = self.filters.each_mut().map(Glide::next);
            let (level, mix) = (self.level.next(), self.mix.next());
            self.wait.advance(late);
            let sides = sound.iter().zip(&mut self.states).zip(&mut self.dry);
            for (sample, ((sound, states), dry)) in frame.iter_mut().zip(sides) {
                dry.push(*sample);
                let toned = filters
                    .iter()
                    .zip(states)
                    .fold(*sound, |sound, (c, filter)| filter.process(c, sound));
                *sample = lerp(level * toned, self.wait.read(dry), 1.0 - mix);
            }
        }
    }

    /// Forgets the sound, but not what fades in or out.
    fn silence(&mut self) {
        for smooth in [&mut self.gain_db, &mut self.level, &mut self.mix] {
            smooth.reset();
        }
        self.tone.iter_mut().for_each(Smooth::reset);
        self.filters.iter_mut().for_each(Glide::reset);
        self.states = Default::default();
        self.dry.iter_mut().for_each(DelayLine::clear);
        self.wait.reset();
    }
}

/// A tube guitar amp without its speaker, or a capture of a real one.
pub struct Amp {
    tube: TubeAmp,
    captured: Captured,
    /// How much of the built-in amp is heard.
    built_in: Smooth,
    sample_rate: f32,
}

impl Amp {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            tube: TubeAmp::new(sample_rate),
            captured: Captured::new(sample_rate),
            built_in: Smooth::new(sample_rate, 20.0),
            sample_rate,
        }
    }
}

impl Effect for Amp {
    type Settings = AmpSettings;

    fn mix(settings: &mut AmpSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    /// Both are heavy, so only what is heard is worked out.
    fn process(&mut self, settings: &AmpSettings, frames: &mut [Frame]) {
        self.captured.capture.update(&settings.capture);
        let has_capture = self.captured.capture.now().is_some();
        let share = if has_capture { 0.0 } else { 1.0 };
        self.built_in.set(share);
        if self.built_in.is_settled() && !self.captured.capture.is_playing() {
            self.tube.process(settings, frames);
            self.captured.silence();
            return;
        }
        let mut captured = [[0.0; 2]; BLOCK];
        let captured = &mut captured[..frames.len()];
        captured.copy_from_slice(frames);
        self.captured.process(self.sample_rate, settings, captured);
        if has_capture && self.built_in.is_settled() {
            self.tube.reset();
            frames.copy_from_slice(captured);
            return;
        }
        self.tube.process(settings, frames);
        for (frame, captured) in frames.iter_mut().zip(captured) {
            let share = self.built_in.next();
            for (sample, captured) in frame.iter_mut().zip(captured) {
                *sample = lerp(*captured, *sample, share);
            }
        }
    }

    fn reset(&mut self) {
        self.tube.reset();
        self.captured.capture.reset(Capture::reset);
        self.captured.silence();
        self.built_in.reset();
    }

    fn latency(&self, _settings: &AmpSettings) -> usize {
        self.captured.latency()
    }

    fn longest_latency(&self) -> usize {
        Capture::longest_latency(self.sample_rate)
    }
}

/// The built-in amps, at four times the sample rate: preamp stages that clip
/// one after another, tone knobs, then a power stage that gives way under loud playing.
struct TubeAmp {
    sample_rate: f32,
    gain: Smooth,
    master: Smooth,
    level: Smooth,
    lopsided: Smooth,
    sag: Smooth,
    mix: Smooth,
    /// Bass, mid and treble, in dB.
    tone: [Smooth; 3],
    /// The speaker's resonance and the highs after the power stage, in dB.
    speaker: [Smooth; 2],
    /// In dB.
    bright: Smooth,
    /// Low cut, high cut, bass, mid, treble, resonance, presence and bright.
    filters: [Glide; 8],
    /// Between stages: the bass cut and the loss of highs.
    between: [Glide; 2],
    shift: Smooth,
    shift_keep: f32,
    sag_keep: f32,
    channels: [Channel; 2],
    twins: Twins,
}

#[derive(Clone)]
struct Channel {
    oversampled: Times4,
    /// The average size of what goes into the first stage, which sets its shift.
    size: f32,
    filters: [Svf; 8],
    stages: [Curve; MOST_STAGES],
    between: [[Svf; 2]; MOST_STAGES],
    power: Curve,
    /// The average size of what the power stage puts out.
    load: f32,
}

impl Channel {
    fn new(sample_rate: f32) -> Self {
        Self {
            oversampled: Times4::new(sample_rate),
            size: 0.0,
            filters: Default::default(),
            stages: Default::default(),
            between: Default::default(),
            power: Curve::default(),
            load: 0.0,
        }
    }
}

impl TubeAmp {
    fn new(sample_rate: f32) -> Self {
        let rate = 4.0 * sample_rate;
        Self {
            sample_rate,
            gain: Smooth::new(sample_rate, 20.0),
            master: Smooth::new(sample_rate, 20.0),
            level: Smooth::new(sample_rate, 20.0),
            lopsided: Smooth::new(sample_rate, 20.0),
            sag: Smooth::new(sample_rate, 20.0),
            mix: Smooth::new(sample_rate, 20.0),
            tone: std::array::from_fn(|_| Smooth::new(sample_rate, 20.0)),
            filters: Default::default(),
            speaker: std::array::from_fn(|_| Smooth::new(sample_rate, 20.0)),
            bright: Smooth::new(sample_rate, 20.0),
            between: Default::default(),
            shift: Smooth::new(sample_rate, 20.0),
            shift_keep: keep(rate, SHIFT_MS),
            sag_keep: keep(rate, SAG_MS),
            channels: std::array::from_fn(|_| Channel::new(sample_rate)),
            twins: Twins::new(sample_rate),
        }
    }
}

impl TubeAmp {
    fn process(&mut self, settings: &AmpSettings, frames: &mut [Frame]) {
        let mut voicing = settings.kind.voicing();
        let most = if settings.bias >= 0.0 { MOST_LOPSIDED } else { 1.0 };
        voicing.lopsided = lerp(voicing.lopsided, most, settings.bias.abs());
        self.lopsided.set(voicing.lopsided);
        self.sag.set(voicing.sag * settings.sag);
        self.shift.set(SHIFT * (1.0 - voicing.lopsided));
        self.mix.set(settings.mix);
        // The kind's own gain and mids glide along with the knobs, as in the drive.
        let gain = voicing.gain * db_to_gain(settings.gain_db);
        let master = db_to_gain(settings.master_db);
        self.gain.set(gain);
        self.master.set(master);
        self.level.set(db_to_gain(settings.level_db) * REFERENCE / voicing.size(gain, master));
        let tone = [settings.bass_db, voicing.mid_db + settings.mid_db, settings.treble_db];
        for (smooth, db) in self.tone.iter_mut().zip(tone) {
            smooth.set(db);
        }
        let [bass, mid, treble] = self.tone.each_mut().map(|smooth| smooth.advance(frames.len()));
        let [resonance_hz, resonance_db] = voicing.resonance;
        let speaker = [resonance_db, voicing.lift_db + settings.presence_db];
        for (smooth, db) in self.speaker.iter_mut().zip(speaker) {
            smooth.set(db);
        }
        let [resonance, lift] = self.speaker.each_mut().map(|smooth| smooth.advance(frames.len()));
        let past = 1.0 - (settings.gain_db / HIGHEST_GAIN_DB).clamp(0.0, 1.0);
        self.bright.set(MOST_BRIGHT_DB * settings.bright * past);
        let bright = self.bright.advance(frames.len());
        let rate = 4.0 * self.sample_rate;
        let targets = [
            Coefficients::high_pass(
                rate,
                voicing.low_cut_hz * settings.low_cut_octaves.exp2(),
                BUTTERWORTH_Q,
            ),
            Coefficients::low_pass(rate, voicing.high_cut_hz, BUTTERWORTH_Q),
            Coefficients::low_shelf(rate, BASS_HZ, BUTTERWORTH_Q, bass),
            Coefficients::bell(rate, voicing.mid_hz, 0.7, mid),
            Coefficients::high_shelf(rate, TREBLE_HZ, BUTTERWORTH_Q, treble),
            Coefficients::bell(rate, resonance_hz, 1.2, resonance),
            Coefficients::high_shelf(rate, PRESENCE_HZ, BUTTERWORTH_Q, lift),
            Coefficients::high_shelf(rate, BRIGHT_HZ, 0.5, bright),
        ];
        for (glide, target) in self.filters.iter_mut().zip(targets) {
            glide.aim(target, frames.len());
        }
        let between = [
            Coefficients::high_pass(rate, voicing.coupling_hz, BUTTERWORTH_Q),
            Coefficients::low_pass(rate, voicing.stage_top_hz, BUTTERWORTH_Q),
        ];
        for (glide, target) in self.between.iter_mut().zip(between) {
            glide.aim(target, frames.len());
        }
        let (shift_keep, sag_keep) = (self.shift_keep, self.sag_keep);

        let count = self.twins.count(frames, &mut self.channels);
        for frame in frames {
            let [low_cut, high_cut, bass, mid, treble, resonance, lift, brightened] =
                self.filters.each_mut().map(Glide::next);
            let between = self.between.each_mut().map(Glide::next);
            let shift = self.shift.next();
            let gain = self.gain.next();
            let master = self.master.next();
            let level = self.level.next();
            let lopsided = self.lopsided.next();
            let sag = self.sag.next();
            let mix = self.mix.next();
            for (sample, channel) in frame.iter_mut().zip(&mut self.channels[..count]) {
                let Channel { size, oversampled, filters, stages, between: gaps, power, load } =
                    channel;
                *sample = oversampled.process(*sample, |dry| {
                    let mut input = gain * filters[0].process(&low_cut, dry);
                    if bright > 0.0 {
                        input = filters[7].process(&brightened, input);
                    }
                    *size = input.abs() + (*size - input.abs()) * shift_keep;
                    let pass = |gap: &mut [Svf; 2], sound: f32| {
                        let tight = gap[0].process(&between[0], sound);
                        gap[1].process(&between[1], tight)
                    };
                    let first =
                        stages[0].process_lopsided(Shape::Soft, input + shift * *size, lopsided);
                    let mut sound = pass(&mut gaps[0], first);
                    let later = stages[1..].iter_mut().zip(&mut gaps[1..]);
                    for ((stage, gap), gain) in later.zip(voicing.stage_gains) {
                        let turned = -stage.process_lopsided(Shape::Soft, -gain * sound, lopsided);
                        sound = pass(gap, turned);
                    }
                    let toned = [&high_cut, &bass, &mid, &treble]
                        .into_iter()
                        .zip(&mut filters[1..5])
                        .fold(sound, |sound, (c, filter)| filter.process(c, sound));
                    let ceiling = 1.0 - sag * *load;
                    let output = ceiling * power.process(master * toned / ceiling);
                    *load = output.abs() + (*load - output.abs()) * sag_keep;
                    let output = filters[5].process(&resonance, output);
                    let output = filters[6].process(&lift, output);
                    // This way round, all the way up is exactly the amp.
                    lerp(level * output, dry, 1.0 - mix)
                });
            }
            if count == 1 {
                frame[1] = frame[0];
            }
        }
    }

    fn reset(&mut self) {
        for smooth in [
            &mut self.gain,
            &mut self.master,
            &mut self.level,
            &mut self.lopsided,
            &mut self.sag,
            &mut self.shift,
            &mut self.mix,
        ] {
            smooth.reset();
        }
        self.bright.reset();
        self.tone.iter_mut().chain(&mut self.speaker).for_each(Smooth::reset);
        self.filters.iter_mut().chain(&mut self.between).for_each(Glide::reset);
        self.twins.reset();
        for channel in &mut self.channels {
            channel.oversampled.reset();
            channel.filters = Default::default();
            channel.stages = Default::default();
            channel.between = Default::default();
            channel.size = 0.0;
            channel.power = Curve::default();
            channel.load = 0.0;
        }
    }
}
