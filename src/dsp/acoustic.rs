use super::delay_line::DelayLine;
use super::pitch::VOICES;
use super::pitch::mono::Splicer;
use super::shaper::{Curve, Shape};
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::{Frame, db_to_gain, gain_to_db, keep, lerp};

/// Above this a pickup loses what the strings have.
const STRINGS_HZ: f32 = 2_800.0;
/// The Tone knob lifts or cuts what is above this.
const TONE_HZ: f32 = 3_000.0;
/// The string noise and shimmer a magnetic pickup doesn't hear are made from what is above this,
/// and heard above twice as much.
const SHEEN_HZ: f32 = 2_200.0;
const SHEEN_DRIVE: f32 = 12.0;
/// How fast the two followers whose distance shows a pick rise and fall.
const PICK_MS: [f32; 2] = [1.0, 25.0];
const FALL_MS: f32 = 60.0;
/// The most a pick stands out at full Attack.
const MOST_ATTACK_DB: f32 = 12.0;
/// Quieter than this (-70 dB) is noise, not a pick.
const FLOOR: f32 = 3e-4;
/// The second strings of a twelve-string: an octave up for the low ones, in unison for the high
/// ones, neither quite in tune. Which string plays can't be told, so all get some of both.
const OCTAVE: (f32, f32) = (2.004, 0.55);
const UNISON: (f32, f32) = (1.0045, 0.65);
/// The pick reaches the second string of each pair this much later, on one side a little more.
const PAIR_SECONDS: [f32; 2] = [0.002, 0.009];
/// Keeps the thump of the low strings out of their doubles.
const PAIR_LOW_CUT_HZ: f32 = 180.0;
/// How long the sound takes to go or come back when the guitar is changed.
const CHANGE_MS: f32 = 10.0;

const MODES: usize = 12;
/// The right side hears the body from elsewhere: its resonances sit this much higher or lower in
/// turn.
const SPREAD: f32 = 0.02;

#[derive(Clone, Copy, PartialEq)]
pub enum AcousticKind {
    /// A large steel-string guitar: bright, with a deep body.
    Steel,
    /// The same with a second string beside each.
    Twelve,
    /// A classical guitar: round, warm and soft on top.
    Nylon,
}

#[derive(Clone)]
pub struct AcousticSettings {
    pub kind: AcousticKind,
    /// How much of the wooden body is heard, from 0, only the strings, to 1.
    pub body: f32,
    pub tone_db: f32,
    /// How far each pick stands out, from 0 to 1.
    pub attack: f32,
    /// The level of a twelve-string's second strings, from 0 to 1.
    pub pairs: f32,
    pub mix: f32,
}

struct Voicing {
    /// Undoes the pickup: a frequency, a Q and a gain in dB each, for the thick middle and for
    /// the upper middle, which steel has more of and nylon less.
    unpickup: [[f32; 3]; 2],
    low_cut_hz: f32,
    /// What the strings have above the pickup's reach.
    shelf_db: f32,
    top_hz: f32,
    sheen: f32,
    /// The resonances of the body: the frequency, how long it rings as a Q, and its level.
    modes: [[f32; 3]; MODES],
    /// Makes all kinds about as loud as the guitar was.
    trim_db: f32,
}

/// Air in the body, the top, the back, then where the two divide into smaller and smaller parts.
const STEEL_BODY: [[f32; 3]; MODES] = [
    [98.0, 9.0, 1.3],
    [186.0, 14.0, 1.1],
    [232.0, 18.0, -0.7],
    [342.0, 20.0, 0.55],
    [415.0, 22.0, -0.5],
    [548.0, 24.0, 0.5],
    [690.0, 24.0, -0.45],
    [905.0, 26.0, 0.45],
    [1_180.0, 26.0, -0.4],
    [1_620.0, 24.0, 0.4],
    [2_340.0, 20.0, -0.4],
    [3_450.0, 16.0, 0.4],
];
const NYLON_BODY: [[f32; 3]; MODES] = [
    [104.0, 10.0, 1.2],
    [208.0, 12.0, 1.4],
    [262.0, 16.0, -0.7],
    [318.0, 18.0, 0.7],
    [402.0, 20.0, -0.6],
    [505.0, 20.0, 0.6],
    [640.0, 22.0, -0.45],
    [820.0, 22.0, 0.4],
    [1_060.0, 22.0, -0.35],
    [1_430.0, 20.0, 0.3],
    [1_950.0, 16.0, -0.25],
    [2_700.0, 14.0, 0.2],
];

impl AcousticKind {
    fn voicing(self) -> Voicing {
        let steel = Voicing {
            unpickup: [[450.0, 0.6, -8.0], [3_200.0, 0.8, 4.0]],
            low_cut_hz: 70.0,
            shelf_db: 12.0,
            top_hz: 14_000.0,
            sheen: 1.4,
            modes: STEEL_BODY,
            trim_db: 0.0,
        };
        match self {
            Self::Steel => steel,
            Self::Twelve => Voicing { low_cut_hz: 85.0, sheen: 1.4, trim_db: -1.0, ..steel },
            Self::Nylon => Voicing {
                unpickup: [[700.0, 0.7, -4.0], [2_800.0, 0.8, -7.0]],
                low_cut_hz: 65.0,
                shelf_db: -2.0,
                top_hz: 5_500.0,
                sheen: 0.15,
                modes: NYLON_BODY,
                trim_db: -2.9,
            },
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Channel {
    /// Low cut, the two that take the pickup away, the strings' highs, Tone, and the top.
    strings: [Svf; 6],
    sheen: [Svf; 2],
    curve: Curve,
    body: [Svf; MODES],
    pairs: Svf,
}

/// Makes an electric guitar sound like an acoustic one.
pub struct Acoustic {
    sample_rate: f32,
    /// The guitar heard now, which only changes in silence.
    playing: Option<AcousticKind>,
    /// Whether it is fading out for another.
    leaving: bool,
    change: Smooth,
    body: Smooth,
    tone_db: Smooth,
    attack: Smooth,
    pairs: Smooth,
    mix: Smooth,
    tone: Glide,
    strings: [Coefficients; 5],
    sheen: [Coefficients; 2],
    modes: [[Coefficients; MODES]; 2],
    pairs_low_cut: Coefficients,
    /// Follow the level quickly and slowly.
    followers: [f32; 2],
    rises: [f32; 2],
    fall: f32,
    splicer: Splicer,
    lines: [DelayLine; 2],
    channels: [Channel; 2],
}

impl Acoustic {
    pub fn new(sample_rate: f32) -> Self {
        let smooth = || Smooth::new(sample_rate, 20.0);
        let longest = (PAIR_SECONDS[1] * sample_rate) as usize + 1;
        Self {
            sample_rate,
            playing: None,
            leaving: false,
            change: Smooth::new(sample_rate, CHANGE_MS),
            body: smooth(),
            tone_db: smooth(),
            attack: smooth(),
            pairs: smooth(),
            mix: smooth(),
            tone: Glide::default(),
            strings: Default::default(),
            sheen: [SHEEN_HZ, 2.0 * SHEEN_HZ]
                .map(|hz| Coefficients::high_pass(sample_rate, hz, BUTTERWORTH_Q)),
            modes: Default::default(),
            pairs_low_cut: Coefficients::high_pass(sample_rate, PAIR_LOW_CUT_HZ, BUTTERWORTH_Q),
            followers: [0.0; 2],
            rises: PICK_MS.map(|ms| keep(sample_rate, ms)),
            fall: keep(sample_rate, FALL_MS),
            splicer: Splicer::new(sample_rate),
            lines: std::array::from_fn(|_| DelayLine::new(longest)),
            channels: Default::default(),
        }
    }

    fn take(&mut self, kind: AcousticKind) {
        let rate = self.sample_rate;
        let voicing = kind.voicing();
        let [middle, peak] =
            voicing.unpickup.map(|[hz, q, db]| Coefficients::bell(rate, hz, q, db));
        self.strings = [
            Coefficients::high_pass(rate, voicing.low_cut_hz, BUTTERWORTH_Q),
            middle,
            peak,
            Coefficients::high_shelf(rate, STRINGS_HZ, BUTTERWORTH_Q, voicing.shelf_db),
            Coefficients::low_pass(rate, voicing.top_hz, BUTTERWORTH_Q),
        ];
        for (side, modes) in self.modes.iter_mut().enumerate() {
            for (index, (mode, [hz, q, _])) in modes.iter_mut().zip(voicing.modes).enumerate() {
                let turn = if index % 2 == 0 { SPREAD } else { -SPREAD };
                *mode = Coefficients::band_pass(rate, hz * (1.0 + side as f32 * turn), q);
            }
        }
        self.playing = Some(kind);
        self.forget();
    }

    /// The sound so far, but not where the knobs are.
    fn forget(&mut self) {
        self.followers = [0.0; 2];
        self.splicer.reset();
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.channels = Default::default();
    }

    /// How much a pick raises the sound now.
    fn pick(&mut self, level: f32, attack: f32) -> f32 {
        for (follower, rise) in self.followers.iter_mut().zip(self.rises) {
            let keep = if level > *follower { rise } else { self.fall };
            *follower = level + keep * (*follower - level);
        }
        let [quick, slow] = self.followers;
        let ahead = gain_to_db(quick.max(FLOOR) / slow.max(FLOOR));
        db_to_gain(attack * ahead.clamp(0.0, MOST_ATTACK_DB))
    }
}

impl Effect for Acoustic {
    type Settings = AcousticSettings;

    const REPEATS: bool = true;

    fn mix(settings: &mut AcousticSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &AcousticSettings, frames: &mut [Frame]) {
        let is_same = self.playing == Some(settings.kind);
        if self.playing.is_none() || (self.leaving && !is_same && self.change.is_settled()) {
            self.take(settings.kind);
        }
        let kind = self.playing.unwrap_or(settings.kind);
        self.leaving = kind != settings.kind;
        self.change.set(if self.leaving { 0.0 } else { 1.0 });
        let voicing = kind.voicing();
        self.body.set(settings.body);
        self.tone_db.set(settings.tone_db);
        self.attack.set(settings.attack);
        self.pairs.set(settings.pairs);
        self.mix.set(settings.mix);
        let tone_db = self.tone_db.advance(frames.len());
        let tone = Coefficients::high_shelf(self.sample_rate, TONE_HZ, BUTTERWORTH_Q, tone_db);
        self.tone.aim(tone, frames.len());
        let trim = db_to_gain(voicing.trim_db);
        let waits = PAIR_SECONDS.map(|seconds| (seconds * self.sample_rate) as usize);
        let mut ratios = [1.0; VOICES];
        let mut levels = [0.0; VOICES];
        for (voice, (ratio, level)) in [OCTAVE, UNISON].into_iter().enumerate() {
            (ratios[voice], levels[voice]) = (ratio, level);
        }

        for frame in frames {
            let tone = self.tone.next();
            let body = self.body.next();
            let attack = self.attack.next();
            let pairs = self.pairs.next();
            let mix = self.mix.next();
            let heard = trim * self.change.next();
            let pick = self.pick(frame[0].abs().max(frame[1].abs()), attack);
            let mut seconds = [0.0; 2];
            if kind == AcousticKind::Twelve {
                let doubled = self.splicer.process(ratios, levels, *frame);
                for (index, second) in seconds.iter_mut().enumerate() {
                    self.lines[index].push(doubled[index]);
                    let late = self.lines[index].read(waits[index]);
                    *second = pairs * self.channels[index].pairs.process(&self.pairs_low_cut, late);
                }
            }
            let sides = self.channels.iter_mut().zip(&self.modes).zip(seconds);
            for (sample, ((channel, modes), second)) in frame.iter_mut().zip(sides) {
                let input = pick * (*sample + second);
                let [low_cut, middle, peak, highs, top] = &self.strings;
                let filters = [low_cut, middle, peak, highs, &tone];
                let mut strings = filters
                    .into_iter()
                    .zip(&mut channel.strings)
                    .fold(input, |sound, (c, filter)| filter.process(c, sound));
                // Bent, the upper middle has harmonics where the pickup had nothing.
                let edge = channel.sheen[0].process(&self.sheen[0], input);
                let bent = channel.curve.process_lopsided(Shape::Soft, SHEEN_DRIVE * edge, 0.6);
                strings +=
                    voicing.sheen * channel.sheen[1].process(&self.sheen[1], bent / SHEEN_DRIVE);
                let wood: f32 = modes
                    .iter()
                    .zip(&mut channel.body)
                    .zip(voicing.modes)
                    .map(|((c, filter), [.., level])| level * filter.process(c, input))
                    .sum();
                let wet = channel.strings[5].process(top, strings + body * wood);
                *sample = lerp(*sample, heard * wet, mix);
            }
        }
    }

    fn reset(&mut self) {
        self.playing = None;
        for smooth in [
            &mut self.change,
            &mut self.body,
            &mut self.tone_db,
            &mut self.attack,
            &mut self.pairs,
            &mut self.mix,
        ] {
            smooth.reset();
        }
        self.tone.reset();
        self.forget();
    }
}
