use std::sync::Arc;

use super::capture::Capture;
use super::delay_line::{DelayLine, Tap};
use super::handover::{Handover, Received};
use super::oversample::Times4;
use super::shaper::{Curve, Shape};
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::{BLOCK, Frame, db_to_gain, keep, lerp};

/// The level at which Gain and Master leave the loudness alone, as in the drive.
const REFERENCE: f32 = 0.15;
/// Between two stages, takes out the offset that lopsided clipping leaves, so the next stage
/// clips around the middle again.
const COUPLING_HZ: f32 = 20.0;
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
    pub bass_db: f32,
    pub mid_db: f32,
    pub treble_db: f32,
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
            },
            Self::Crunch => Voicing {
                gain: 1.0,
                stage_gains: &[2.0],
                lopsided: 0.6,
                low_cut_hz: 110.0,
                high_cut_hz: 8_000.0,
                mid_hz: 700.0,
                mid_db: 2.0,
                sag: 0.35,
            },
            Self::HighGain => Voicing {
                gain: 3.0,
                stage_gains: &[3.0, 3.0],
                lopsided: 0.6,
                low_cut_hz: 150.0,
                high_cut_hz: 6_500.0,
                mid_hz: 600.0,
                mid_db: -1.0,
                sag: 0.15,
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
    /// Low cut, high cut, bass, mid and treble.
    filters: [Glide; 5],
    coupling: Coefficients,
    sag_keep: f32,
    channels: [Channel; 2],
}

#[derive(Clone)]
struct Channel {
    oversampled: Times4,
    filters: [Svf; 5],
    stages: [Curve; MOST_STAGES],
    couplings: [Svf; MOST_STAGES],
    power: Curve,
    /// The average size of what the power stage puts out.
    load: f32,
}

impl Channel {
    fn new(sample_rate: f32) -> Self {
        Self {
            oversampled: Times4::new(sample_rate),
            filters: Default::default(),
            stages: Default::default(),
            couplings: Default::default(),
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
            coupling: Coefficients::high_pass(rate, COUPLING_HZ, BUTTERWORTH_Q),
            sag_keep: keep(rate, SAG_MS),
            channels: std::array::from_fn(|_| Channel::new(sample_rate)),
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
        ];
        for (glide, target) in self.filters.iter_mut().zip(targets) {
            glide.aim(target, frames.len());
        }
        let coupling = self.coupling;

        for frame in frames {
            let [low_cut, high_cut, bass, mid, treble] = self.filters.each_mut().map(Glide::next);
            let gain = self.gain.next();
            let master = self.master.next();
            let level = self.level.next();
            let lopsided = self.lopsided.next();
            let sag = self.sag.next();
            let mix = self.mix.next();
            for (sample, channel) in frame.iter_mut().zip(&mut self.channels) {
                let Channel { oversampled, filters, stages, couplings, power, load } = channel;
                *sample = oversampled.process(*sample, |dry| {
                    let input = gain * filters[0].process(&low_cut, dry);
                    let mut sound = couplings[0].process(
                        &coupling,
                        stages[0].process_lopsided(Shape::Soft, input, lopsided),
                    );
                    let later = stages[1..].iter_mut().zip(&mut couplings[1..]);
                    for ((stage, filter), gain) in later.zip(voicing.stage_gains) {
                        let turned = -stage.process_lopsided(Shape::Soft, -gain * sound, lopsided);
                        sound = filter.process(&coupling, turned);
                    }
                    let toned = [&high_cut, &bass, &mid, &treble]
                        .into_iter()
                        .zip(&mut filters[1..])
                        .fold(sound, |sound, (c, filter)| filter.process(c, sound));
                    let ceiling = 1.0 - sag * *load;
                    let output = ceiling * power.process(master * toned / ceiling);
                    *load = output.abs() + (*load - output.abs()) * self.sag_keep;
                    // This way round, all the way up is exactly the amp.
                    lerp(level * output, dry, 1.0 - mix)
                });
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
            &mut self.mix,
        ] {
            smooth.reset();
        }
        self.tone.iter_mut().for_each(Smooth::reset);
        self.filters.iter_mut().for_each(Glide::reset);
        for channel in &mut self.channels {
            channel.oversampled.reset();
            channel.filters = Default::default();
            channel.stages = Default::default();
            channel.couplings = Default::default();
            channel.power = Curve::default();
            channel.load = 0.0;
        }
    }
}
