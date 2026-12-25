use super::convolver::Convolver;
use super::delay_line::DelayLine;
use super::doubler::Doubler;
use super::shaper::{Curve, Shape};
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::wood::{self, Wood};
use super::{BLOCK, Frame, db_to_gain, gain_to_db, keep, lerp};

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
/// How loud the second strings that are an octave up and those in unison are beside the first.
const PAIR_LEVELS: [f32; 2] = [0.45, 0.65];
/// The unisons of low notes, whose pairs are an octave apart, are this much quieter (in dB) below
/// this frequency.
const LOW_UNISON_DB: f32 = -10.0;
const LOW_UNISON_HZ: f32 = 450.0;
/// With no note below the open B string (247 Hz), what plays is most likely on the two high
/// strings, whose pairs are in unison. It counts as there from the second of these on, and as back
/// on the others below the first, so that a note near the border doesn't flutter between them.
const HIGH_STRINGS_HZ: [f32; 2] = [226.0, 240.0];
/// How long it has to be there before that counts. Bands hear the low notes of a chord up to 0.2 s
/// after the high ones, and a chord should keep its octaves from the start. The thump of a pick
/// is low, but shorter than the second time.
const HIGH_STRINGS_SECONDS: f32 = 0.15;
const LOW_STRINGS_SECONDS: f32 = 0.03;
/// How long the pairs take to change over.
const HIGH_STRINGS_MS: f32 = 40.0;
/// The pick reaches the second string of each pair this much later, on either side.
const PAIR_SECONDS: [f32; 2] = [0.006, 0.009];
/// That time wanders by this much and this often, which leaves the two strings of a pair up to
/// 5 cents apart.
const PAIR_WANDER_SECONDS: f32 = 0.001_2;
const PAIR_WANDER_HZ: [f32; 2] = [0.31, 0.37];
/// Keeps the thump of the low strings out of their doubles.
const PAIR_LOW_CUT_HZ: f32 = 180.0;
/// How long the sound takes to go or come back when the guitar is changed.
const CHANGE_MS: f32 = 10.0;

/// This far (in dB) above the recent level a note counts as just picked.
const PICKED_DB: f32 = 3.0;
/// An acoustic guitar's strings give their sound away quickly, and the highs above this first.
const FADING_HZ: f32 = 1_400.0;
/// How quickly the sound is back at the next pick.
const BACK_MS: f32 = 1.5;
/// How wide the band of noise is that the scrape of a pick or finger is made of.
const SCRAPE_Q: f32 = 0.6;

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
    /// How far the start of each note is held back: a fingertip lets go of the string slowly.
    softness: f32,
    /// The noise a pick or fingertip makes as it leaves the string: where it lies, and how loud.
    scrape: [f32; 2],
    /// How fast a note fades beyond what the electric guitar's does, in dB a second, and how far:
    /// all of it, then its highs on top.
    fading: [[f32; 2]; 2],
    /// Makes all kinds about as loud as the guitar was.
    trim_db: f32,
}

/// Air in the body, the top, the back, then where the two divide into smaller and smaller parts.
const STEEL: Wood = Wood {
    box_modes: &[
        [98.0, 13.0, 1.5],
        [188.0, 20.0, 1.4],
        [228.0, 26.0, -0.9],
        [310.0, 28.0, 0.7],
        [372.0, 28.0, -0.7],
    ],
    plates_from_hz: 420.0,
    plates_db: &[
        [420.0, -5.0],
        [1_000.0, -10.0],
        [2_500.0, -8.0],
        [8_000.0, -8.0],
        [13_000.0, -14.0],
    ],
    seed: 0x51ee_1b0d,
};
const NYLON: Wood = Wood {
    box_modes: &[
        [103.0, 12.0, 1.7],
        [205.0, 16.0, 1.9],
        [248.0, 22.0, -0.9],
        [318.0, 24.0, 1.0],
        [396.0, 26.0, -0.7],
    ],
    plates_from_hz: 440.0,
    plates_db: &[[440.0, -3.0], [1_000.0, -5.0], [3_000.0, -8.0], [8_000.0, -12.0]],
    seed: 0x0a11_ce07,
};

impl AcousticKind {
    fn voicing(self) -> Voicing {
        let steel = Voicing {
            unpickup: [[450.0, 0.6, -8.0], [3_200.0, 0.8, 0.0]],
            low_cut_hz: 70.0,
            shelf_db: 12.0,
            top_hz: 14_000.0,
            sheen: 0.2,
            softness: 0.0,
            scrape: [3_000.0, 0.25],
            fading: [[5.0, 10.0], [18.0, 16.0]],
            trim_db: 12.6,
        };
        match self {
            Self::Steel => steel,
            Self::Twelve => Voicing { low_cut_hz: 85.0, trim_db: 12.3, ..steel },
            Self::Nylon => Voicing {
                unpickup: [[700.0, 0.7, -4.0], [2_800.0, 0.8, -7.0]],
                low_cut_hz: 65.0,
                shelf_db: -2.0,
                top_hz: 4_200.0,
                sheen: 0.0,
                softness: 1.0,
                scrape: [1_100.0, 0.2],
                fading: [[8.0, 12.0], [22.0, 16.0]],
                trim_db: 7.9,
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
    scrape: Svf,
    /// What is below the highs that fade first.
    lows: f32,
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
    /// The steel-string's body, then the nylon-string's.
    woods: [Convolver; 2],
    scrape: Coefficients,
    noise: u32,
    /// Since the last pick, in seconds.
    age: f32,
    /// How far the note and its highs have faded, in dB.
    faded: [f32; 2],
    back: f32,
    lows_keep: f32,
    pairs_low_cut: Coefficients,
    /// Follow the level quickly and slowly.
    followers: [f32; 2],
    rises: [f32; 2],
    fall: f32,
    doubler: Doubler,
    /// From 0, a low string sounds, to 1, only the high ones.
    high_strings: Smooth,
    on_high_strings: bool,
    /// How long the lowest note has been on the other strings, in seconds.
    elsewhere: f32,
    low_unisons: Coefficients,
    unisons: Svf,
    lines: [DelayLine; 2],
    wander: [f32; 2],
    channels: [Channel; 2],
}

impl Acoustic {
    pub fn new(sample_rate: f32) -> Self {
        let smooth = || Smooth::new(sample_rate, 20.0);
        let longest = ((PAIR_SECONDS[1] + PAIR_WANDER_SECONDS) * sample_rate) as usize + 1;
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
            woods: [STEEL, NYLON].map(|wood| Convolver::new(&wood::response(&wood, sample_rate))),
            scrape: Coefficients::default(),
            noise: 0x9e37_79b9,
            age: 0.0,
            faded: [0.0; 2],
            back: keep(sample_rate, BACK_MS),
            lows_keep: (-std::f32::consts::TAU * FADING_HZ / sample_rate).exp(),
            pairs_low_cut: Coefficients::high_pass(sample_rate, PAIR_LOW_CUT_HZ, BUTTERWORTH_Q),
            followers: [0.0; 2],
            rises: PICK_MS.map(|ms| keep(sample_rate, ms)),
            fall: keep(sample_rate, FALL_MS),
            doubler: Doubler::new(sample_rate),
            high_strings: Smooth::new(sample_rate, HIGH_STRINGS_MS),
            on_high_strings: false,
            elsewhere: 0.0,
            low_unisons: Coefficients::low_shelf(
                sample_rate,
                LOW_UNISON_HZ,
                BUTTERWORTH_Q,
                LOW_UNISON_DB,
            ),
            unisons: Svf::default(),
            lines: std::array::from_fn(|_| DelayLine::new(longest)),
            wander: [0.0, 0.25],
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
        let [scrape_hz, _] = voicing.scrape;
        self.scrape = Coefficients::band_pass(rate, scrape_hz, SCRAPE_Q);
        self.playing = Some(kind);
        self.forget();
    }

    /// The sound so far, but not where the knobs are.
    fn forget(&mut self) {
        self.doubler.reset();
        self.unisons = Svf::default();
        self.on_high_strings = false;
        self.elsewhere = 0.0;
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.channels = Default::default();
        self.woods.iter_mut().for_each(Convolver::reset);
    }

    /// Follows whether any of the low strings sounds, given the seconds since the last time.
    fn find_strings(&mut self, seconds: f32) {
        let [low, high] = HIGH_STRINGS_HZ;
        if let Some(lowest) = self.doubler.lowest() {
            let (is_elsewhere, wait) = if self.on_high_strings {
                (lowest < low, LOW_STRINGS_SECONDS)
            } else {
                (lowest > high, HIGH_STRINGS_SECONDS)
            };
            self.elsewhere = if is_elsewhere { self.elsewhere + seconds } else { 0.0 };
            if self.elsewhere > wait {
                self.on_high_strings = !self.on_high_strings;
                self.elsewhere = 0.0;
            }
        }
        self.high_strings.set(f32::from(self.on_high_strings));
    }

    /// Follows the picking. Returns how much a pick raises the sound now, its scrape, and how much
    /// is left of the note and of its highs.
    fn pick(&mut self, mut level: f32, attack: f32, voicing: &Voicing) -> (f32, f32, [f32; 2]) {
        for (follower, rise) in self.followers.iter_mut().zip(self.rises) {
            let keep = if level > *follower { rise } else { self.fall };
            *follower = level + keep * (*follower - level);
            // The slow one follows the quick one, so that they meet while a note rings.
            level = *follower;
        }
        let [quick, slow] = self.followers;
        let ahead = gain_to_db(quick.max(FLOOR) / slow.max(FLOOR));
        self.age = if ahead > PICKED_DB { 0.0 } else { self.age + 1.0 / self.sample_rate };
        for (faded, [speed, most]) in self.faded.iter_mut().zip(voicing.fading) {
            let target = (speed * self.age).min(most);
            *faded = if target < *faded { target + self.back * (*faded - target) } else { target };
        }
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        let noise = self.noise as f32 / u32::MAX as f32 * 2.0 - 1.0;
        let scrape = 2.0 * attack * voicing.scrape[1] * (quick - slow).max(0.0) * noise;
        let raise = db_to_gain((attack - voicing.softness) * ahead.clamp(0.0, MOST_ATTACK_DB));
        (raise, scrape, self.faded.map(|db| db_to_gain(-db)))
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
        self.doubler.tidy();
        if kind == AcousticKind::Twelve {
            self.find_strings(frames.len() as f32 / self.sample_rate);
        }

        let mut wood = [[0.0; 2]; BLOCK];
        let wood = &mut wood[..frames.len()];
        let mut strings = [[0.0; 2]; BLOCK];
        // What goes into the body fades too, or the next one would ring from a sudden start.
        let mut heard = [0.0; BLOCK];
        for (index, (frame, wood)) in frames.iter().zip(wood.iter_mut()).enumerate() {
            heard[index] = self.change.next();
            let tone = self.tone.next();
            let attack = self.attack.next();
            let pairs = self.pairs.next();
            let level = frame[0].abs().max(frame[1].abs());
            let (raise, scrape, [all_left, highs_left]) = self.pick(level, attack, &voicing);
            let mut seconds = [0.0; 2];
            if kind == AcousticKind::Twelve {
                let first = 0.5 * (frame[0] + frame[1]);
                let [octave, unison] = PAIR_LEVELS;
                let high = self.high_strings.next();
                let low_unisons = self.unisons.process(&self.low_unisons, first);
                let doubled = octave * (1.0 - high) * self.doubler.process(first)
                    + unison * lerp(low_unisons, first, high);
                for (index, second) in seconds.iter_mut().enumerate() {
                    self.lines[index].push(doubled);
                    let wander = &mut self.wander[index];
                    *wander = (*wander + PAIR_WANDER_HZ[index] / self.sample_rate).fract();
                    let wandered = PAIR_WANDER_SECONDS * (std::f32::consts::TAU * *wander).sin();
                    let wait = (PAIR_SECONDS[index] + wandered) * self.sample_rate;
                    let late = self.lines[index].read_between(wait);
                    *second = pairs * self.channels[index].pairs.process(&self.pairs_low_cut, late);
                }
            }
            for (side, channel) in self.channels.iter_mut().enumerate() {
                let input = heard[index] * raise * (frame[side] + seconds[side]);
                let [low_cut, middle, peak, highs, _] = &self.strings;
                let filters = [low_cut, middle, peak, highs, &tone];
                let mut sound = filters
                    .into_iter()
                    .zip(&mut channel.strings)
                    .fold(input, |sound, (c, filter)| filter.process(c, sound));
                // Bent, the upper middle has harmonics where the pickup had nothing.
                let edge = channel.sheen[0].process(&self.sheen[0], input);
                let bent = channel.curve.process_lopsided(Shape::Soft, SHEEN_DRIVE * edge, 0.6);
                sound +=
                    voicing.sheen * channel.sheen[1].process(&self.sheen[1], bent / SHEEN_DRIVE);
                channel.lows = sound + self.lows_keep * (channel.lows - sound);
                sound = all_left * lerp(channel.lows, sound, highs_left);
                sound += channel.scrape.process(&self.scrape, scrape);
                strings[index][side] = sound;
                wood[side] = sound;
            }
        }
        self.woods[usize::from(kind == AcousticKind::Nylon)].process(wood);

        let top = &self.strings[4];
        for (((frame, wood), strings), heard) in frames.iter_mut().zip(wood).zip(strings).zip(heard)
        {
            // Microphones hear mostly the wood.
            let bare = (1.0 - self.body.next()).powi(3);
            let mix = self.mix.next();
            let sides = self.channels.iter_mut().zip(wood).zip(strings);
            for (sample, ((channel, wood), strings)) in frame.iter_mut().zip(sides) {
                let sound = lerp(*wood, strings, bare);
                let wet = channel.strings[5].process(top, sound);
                *sample = lerp(*sample, trim * heard * wet, mix);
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
            &mut self.high_strings,
            &mut self.mix,
        ] {
            smooth.reset();
        }
        self.tone.reset();
        self.age = 0.0;
        self.faded = [0.0; 2];
        self.followers = [0.0; 2];
        self.forget();
    }
}
