use std::sync::Arc;

use super::convolver::Convolver;
use super::delay_line::{DelayLine, Tap};
use super::handover::{Handover, Received};
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::{BLOCK, Frame, db_to_gain, lerp};

/// How far apart two responses can be moved.
pub const MOST_ALIGN_MS: f32 = 5.0;
/// Where the cuts leave the sound alone.
pub const LOWEST_CUT: f32 = 20.0;
pub const HIGHEST_CUT: f32 = 20_000.0;

#[derive(Clone, Copy, PartialEq)]
pub enum CabinetKind {
    /// One 12" speaker in an open back: loose lows, bright.
    Combo,
    /// Four 12" speakers in a closed box: a firm bass thump and a biting upper mid.
    British,
    /// Two 12" speakers, scooped in the mids and clear on top.
    American,
    /// Eight 10" speakers for bass: deep, with little above 4 kHz.
    Bass,
}

#[derive(Clone, Copy, PartialEq)]
pub enum MicKind {
    /// The stage and studio standard, which the cabinets are voiced for.
    Dynamic,
    /// Full below and soft on top.
    Ribbon,
    /// Clear up to the highest highs.
    Condenser,
    /// A good step back, with the floor and the walls in it.
    Room,
}

#[derive(Clone, Copy)]
pub struct Mic {
    pub kind: MicKind,
    /// Where it stands, from 0, the bright middle of the cone, to 1, its dark edge.
    pub place: f32,
    /// From 0, right at the grille, to 1, a step back.
    pub distance: f32,
}

#[derive(Clone)]
pub struct CabinetSettings {
    pub kind: CabinetKind,
    /// The upper mids where pick attack lives, in dB either way.
    pub presence_db: f32,
    pub mic: Mic,
    /// Another one beside it.
    pub second_mic: Option<Mic>,
    pub mix: f32,
    /// In hertz, off at [`LOWEST_CUT`] and [`HIGHEST_CUT`].
    pub low_cut: f32,
    pub high_cut: f32,
    /// Recorded responses to play instead of the built-in cabinet, once there are any.
    pub responses: [Arc<Handover<Convolver>>; 2],
    /// From 0, only the first response or microphone, to 1, only the second. A single one always
    /// plays alone.
    pub blend: f32,
    /// The level of the second response.
    pub second_db: f32,
    /// How much later the second response starts than the first, or earlier if negative.
    pub align_ms: f32,
}

/// How a cabinet shapes the sound, as filters: the speaker's resonance where the lows give out,
/// what the box and the cone add and take away, and the steep fall above the speaker's range,
/// which takes away the fizz of drive played straight into an interface.
struct Voicing {
    low_hz: f32,
    /// How much the resonance stands out where the lows give out.
    low_q: f32,
    /// Each a frequency, a Q and a gain in dB: the thump of the box, the hollow above it, the
    /// body, the bite of the cone, and the notch where its rim moves against its middle.
    bells: [[f32; 3]; BELLS],
    top_hz: f32,
    /// Makes all cabinets about as loud as each other and as recorded ones.
    level: f32,
}

const BELLS: usize = 5;
const FILTERS: usize = 2 + BELLS;
/// A sixth-order Butterworth low-pass in three parts.
const TOP_QS: [f32; 3] = [0.518, 0.707, 1.932];
/// What the microphone changes from the middle of the cone to its edge, either way from halfway:
/// the highs in dB, and how far the speaker's range reaches in octaves.
const MIC_HIGHS_DB: f32 = 7.0;
const MIC_HIGHS_HZ: f32 = 2_200.0;
const MIC_TOP_OCTAVES: f32 = 0.35;
/// A step back hears more of the whole cone, less of the lows a microphone right at it piles up,
/// and less of the highs.
const EVENS_OUT: f32 = 0.6;
const DISTANT_LOWS_DB: f32 = -5.0;
const DISTANT_HIGHS_DB: f32 = -1.5;
const DISTANT_LOUDER_DB: f32 = 0.0;
/// How far behind the sound comes back from the floor and the walls, in milliseconds, for a
/// microphone and for the right side of a room, and how loud it is a step back.
const REFLECTIONS_MS: [[f32; 3]; 2] = [[2.3, 5.1, 8.9], [3.1, 6.7, 10.3]];
const REFLECTED: [f32; 3] = [0.42, -0.3, 0.24];
const REFLECTED_TOP_HZ: f32 = 3_500.0;
/// Where the kinds of microphone differ.
const LOWS_HZ: f32 = 160.0;
const BITE_HZ: f32 = 4_200.0;
const AIR_HZ: f32 = 5_500.0;

/// What a kind of microphone changes: the lows, the bite and the air in dB, how far the range
/// reaches in octaves, and the gain that makes all about as loud.
struct Character {
    lows_db: f32,
    bite_db: f32,
    air_db: f32,
    top_octaves: f32,
    level: f32,
}

impl MicKind {
    fn character(self) -> Character {
        let (lows_db, bite_db, air_db, top_octaves, level) = match self {
            Self::Dynamic => (0.0, 0.0, 0.0, 0.0, 1.0),
            Self::Ribbon => (2.5, -4.5, -4.0, -0.2, 1.0),
            Self::Condenser => (1.5, -3.0, 5.0, 0.35, 1.0),
            Self::Room => (1.0, -2.0, 1.0, 0.2, 1.0),
        };
        Character { lows_db, bite_db, air_db, top_octaves, level }
    }
}

impl CabinetKind {
    fn voicing(self) -> Voicing {
        match self {
            Self::Combo => Voicing {
                low_hz: 85.0,
                low_q: 1.1,
                bells: [
                    [130.0, 1.2, 2.5],
                    [420.0, 0.9, -3.5],
                    [1_200.0, 1.0, 1.5],
                    [2_700.0, 1.3, 5.0],
                    [4_300.0, 3.5, -5.0],
                ],
                top_hz: 5_600.0,
                level: 0.973,
            },
            Self::British => Voicing {
                low_hz: 75.0,
                low_q: 1.3,
                bells: [
                    [115.0, 1.4, 4.0],
                    [430.0, 0.8, -5.0],
                    [1_500.0, 1.0, 2.0],
                    [3_000.0, 1.4, 6.5],
                    [4_400.0, 4.0, -7.0],
                ],
                top_hz: 5_200.0,
                level: 0.904,
            },
            Self::American => Voicing {
                low_hz: 70.0,
                low_q: 1.0,
                bells: [
                    [110.0, 1.2, 3.0],
                    [480.0, 0.7, -6.0],
                    [1_800.0, 1.0, 1.0],
                    [3_300.0, 1.2, 4.5],
                    [5_200.0, 3.0, -4.0],
                ],
                top_hz: 6_300.0,
                level: 1.081,
            },
            Self::Bass => Voicing {
                low_hz: 42.0,
                low_q: 1.1,
                bells: [
                    [75.0, 1.0, 3.0],
                    [350.0, 0.8, -3.5],
                    [900.0, 1.0, 2.5],
                    [2_200.0, 1.3, 3.0],
                    [3_300.0, 3.0, -5.0],
                ],
                top_hz: 4_200.0,
                level: 1.094,
            },
        }
    }
}

/// A microphone in front of the built-in cabinet, as filters.
struct Microphone {
    sample_rate: f32,
    /// What it is made of, each gliding: its place, lows, bite, air, range, level and reflections.
    shape: [Smooth; 7],
    is_shaped: bool,
    /// The place, three low-pass stages for 36 dB an octave, then what the kind changes.
    coefficients: [Coefficients; MIC_FILTERS],
    glides: [Glide; MIC_FILTERS],
    filters: [[Svf; MIC_FILTERS]; 2],
    /// How many of the filters do anything.
    used: usize,
    lines: [DelayLine; 2],
    reflected_top: Coefficients,
    reflected: [Svf; 2],
    /// The level and reflections at the end of the last block.
    gains: [f32; 2],
    /// How much the two sides hear of different walls.
    spread: Smooth,
    /// Whether what it remembers is old.
    is_idle: bool,
}

const MIC_FILTERS: usize = 4 + 3;

impl Microphone {
    fn new(sample_rate: f32) -> Self {
        let longest = (REFLECTIONS_MS[1][2] * sample_rate / 1_000.0).ceil() as usize;
        Self {
            sample_rate,
            shape: std::array::from_fn(|_| Smooth::new(sample_rate, 30.0)),
            is_shaped: false,
            coefficients: [Coefficients::default(); MIC_FILTERS],
            glides: Default::default(),
            filters: Default::default(),
            used: MIC_FILTERS,
            lines: std::array::from_fn(|_| DelayLine::new(longest)),
            reflected_top: Coefficients::low_pass(sample_rate, REFLECTED_TOP_HZ, BUTTERWORTH_Q),
            reflected: Default::default(),
            spread: Smooth::new(sample_rate, 30.0),
            gains: [0.0; 2],
            is_idle: false,
        }
    }

    fn process(&mut self, top_hz: f32, changes_box: bool, mic: Mic, frames: &mut [Frame]) {
        let Character { lows_db, bite_db, air_db, top_octaves, level } = mic.kind.character();
        let distance = if mic.kind == MicKind::Room { 1.0 } else { mic.distance };
        let wanted = [
            (2.0 * mic.place - 1.0) * (1.0 - EVENS_OUT * distance),
            lows_db + DISTANT_LOWS_DB * distance,
            bite_db,
            air_db + DISTANT_HIGHS_DB * distance,
            top_octaves,
            level * db_to_gain(DISTANT_LOUDER_DB * distance),
            distance,
        ];
        self.spread.set(if mic.kind == MicKind::Room { 1.0 } else { 0.0 });
        self.shape.iter_mut().zip(wanted).for_each(|(shape, wanted)| shape.set(wanted));
        let was_moving = self.shape.iter().any(|shape| !shape.is_settled());
        let [off_centre, lows_db, bite_db, air_db, top_octaves, level, distance] =
            self.shape.each_mut().map(|shape| shape.advance(frames.len()));
        if !self.is_shaped {
            self.glides.iter_mut().for_each(Glide::reset);
        }
        let gains = [level, distance];
        let before = if self.is_shaped { self.gains } else { gains };
        self.gains = gains;
        let count = frames.len() as f32;
        let mut wanted = None;
        if !self.is_shaped || changes_box || was_moving {
            let rate = self.sample_rate;
            let highs_db = -off_centre * MIC_HIGHS_DB;
            let top_hz = top_hz * (top_octaves - off_centre * MIC_TOP_OCTAVES).exp2();
            let [low, middle, high] = TOP_QS.map(|q| Coefficients::low_pass(rate, top_hz, q));
            let shapes = [
                Coefficients::high_shelf(rate, MIC_HIGHS_HZ, BUTTERWORTH_Q, highs_db),
                low,
                middle,
                high,
                Coefficients::low_shelf(rate, LOWS_HZ, BUTTERWORTH_Q, lows_db),
                Coefficients::bell(rate, BITE_HZ, 0.9, bite_db),
                Coefficients::high_shelf(rate, AIR_HZ, BUTTERWORTH_Q, air_db),
            ];
            for (glide, shape) in self.glides.iter_mut().zip(shapes) {
                glide.aim(shape, frames.len());
            }
            wanted = Some(shapes);
            let is_flat = [lows_db, bite_db, air_db] == [0.0; 3];
            self.used = if is_flat { MIC_FILTERS - 3 } else { MIC_FILTERS };
            self.is_shaped = true;
        }

        let samples = |ms: f32| (ms * self.sample_rate / 1_000.0) as usize;
        let taps = REFLECTIONS_MS.map(|side| side.map(samples));
        for (index, frame) in frames.iter_mut().enumerate() {
            let spread = self.spread.next();
            let along = (index + 1) as f32 / count;
            let [level, distance]: [f32; 2] =
                std::array::from_fn(|i| lerp(before[i], gains[i], along));
            if wanted.is_some() {
                for (now, glide) in self.coefficients.iter_mut().zip(&mut self.glides) {
                    *now = glide.next();
                }
            }
            for (side, sample) in frame.iter_mut().enumerate() {
                let filters = self.filters[side][..self.used].iter_mut();
                let direct = filters
                    .zip(&self.coefficients)
                    .fold(*sample, |sound, (filter, c)| filter.process(c, sound));
                let line = &mut self.lines[side];
                line.push(direct);
                *sample = direct;
                if distance > 0.0 {
                    let heard = |taps: [usize; 3]| {
                        let each = taps.iter().zip(REFLECTED);
                        each.map(|(tap, gain)| gain * line.read(*tap)).sum::<f32>()
                    };
                    let near = heard(taps[0]);
                    let far = if side == 1 && spread > 0.0 { heard(taps[1]) } else { near };
                    let reflected = distance * lerp(near, far, spread);
                    *sample += self.reflected[side].process(&self.reflected_top, reflected);
                }
                *sample *= level;
            }
        }
        self.coefficients = wanted.unwrap_or(self.coefficients);
    }

    fn reset(&mut self) {
        self.shape.iter_mut().for_each(Smooth::reset);
        self.spread.reset();
        self.is_shaped = false;
        self.filters = Default::default();
        self.reflected = Default::default();
        self.lines.iter_mut().for_each(DelayLine::clear);
    }
}

/// One recorded response, with its place beside the other.
struct Speaker {
    response: Received<Convolver>,
    /// What it plays, to be heard later than it comes.
    lines: [DelayLine; 2],
    wait: Tap,
    gain: Smooth,
}

impl Speaker {
    fn new(sample_rate: f32) -> Self {
        let longest = (MOST_ALIGN_MS * sample_rate / 1_000.0).ceil() as usize;
        Self {
            response: Received::new(sample_rate),
            lines: std::array::from_fn(|_| DelayLine::new(longest)),
            wait: Tap::new(sample_rate),
            gain: Smooth::new(sample_rate, 20.0),
        }
    }

    /// Adds what it makes of the input to the sound.
    fn add(&mut self, late: usize, input: &[Frame], sound: &mut [Frame]) {
        let mut played = [[0.0; 2]; BLOCK];
        let played = &mut played[..input.len()];
        self.response.play(played, |response, frames| {
            frames.copy_from_slice(input);
            response.process(frames);
        });
        for (played, sound) in played.iter().zip(sound) {
            self.wait.advance(late);
            let gain = self.gain.next();
            for ((played, sound), line) in played.iter().zip(sound).zip(&mut self.lines) {
                line.push(*played);
                *sound += gain * self.wait.read(line);
            }
        }
    }

    fn silence(&mut self) {
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.wait.reset();
    }

    fn reset(&mut self) {
        self.response.reset(Convolver::reset);
        self.gain.reset();
        self.silence();
    }
}

/// A filter that can also be left out.
struct Cut {
    /// How much of the filtered sound is heard.
    amount: Smooth,
    /// In octaves, so sweeps feel even.
    frequency: Smooth,
    glide: Glide,
    filters: [Svf; 2],
}

impl Cut {
    fn new(sample_rate: f32) -> Self {
        Self {
            amount: Smooth::new(sample_rate, 20.0),
            frequency: Smooth::new(sample_rate, 20.0),
            glide: Glide::default(),
            filters: Default::default(),
        }
    }

    fn process(
        &mut self,
        on: bool,
        frequency: f32,
        design: impl Fn(f32) -> Coefficients,
        frames: &mut [Frame],
    ) {
        self.amount.set(if on { 1.0 } else { 0.0 });
        self.frequency.set(frequency.log2());
        self.glide.aim(design(self.frequency.advance(frames.len()).exp2()), frames.len());
        for frame in frames {
            let coefficients = self.glide.next();
            let amount = self.amount.next();
            for (sample, filter) in frame.iter_mut().zip(&mut self.filters) {
                *sample = lerp(*sample, filter.process(&coefficients, *sample), amount);
            }
        }
    }

    fn reset(&mut self) {
        self.amount.reset();
        self.frequency.reset();
        self.glide.reset();
        self.filters = Default::default();
    }
}

/// A guitar speaker cabinet, for drive played straight into an interface. It is made of filters,
/// or of the recorded responses of real ones.
pub struct Cabinet {
    sample_rate: f32,
    kind: Option<CabinetKind>,
    /// The presence the filters were last set for, and where it is heading.
    shaped_for: f32,
    presence: Smooth,
    level: f32,
    /// Presence, low cut and bells.
    coefficients: [Coefficients; FILTERS],
    glides: [Glide; FILTERS],
    filters: [[Svf; FILTERS]; 2],
    mics: [Microphone; 2],
    /// The second microphone while it can be heard, and how much of it.
    second_mic: Option<Mic>,
    second_share: Smooth,
    /// How much of the built-in cabinet is heard.
    built_in: Smooth,
    speakers: [Speaker; 2],
    /// The presence of the recorded ones.
    presences: [Svf; 2],
    low_cut: Cut,
    high_cut: Cut,
    mix: Smooth,
}

impl Cabinet {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            kind: None,
            shaped_for: 0.0,
            presence: Smooth::new(sample_rate, 30.0),
            level: 1.0,
            coefficients: [Coefficients::default(); FILTERS],
            glides: Default::default(),
            filters: Default::default(),
            mics: std::array::from_fn(|_| Microphone::new(sample_rate)),
            second_mic: None,
            second_share: Smooth::new(sample_rate, 30.0),
            built_in: Smooth::new(sample_rate, 20.0),
            speakers: std::array::from_fn(|_| Speaker::new(sample_rate)),
            presences: Default::default(),
            low_cut: Cut::new(sample_rate),
            high_cut: Cut::new(sample_rate),
            mix: Smooth::new(sample_rate, 20.0),
        }
    }

    /// Works out the filters, and returns them once the level is set.
    fn aim(&mut self, kind: CabinetKind, presence_db: f32) -> [Coefficients; FILTERS] {
        let rate = self.sample_rate;
        let v = kind.voicing();
        let shapes = [
            Coefficients::bell(rate, 4_000.0, 0.7, presence_db),
            Coefficients::high_pass(rate, v.low_hz, v.low_q),
        ];
        let bells = v.bells.map(|[hz, q, db]| Coefficients::bell(rate, hz, q, db));
        let mut all = shapes.into_iter().chain(bells);
        self.level = v.level;
        self.kind = Some(kind);
        self.shaped_for = presence_db;
        std::array::from_fn(|_| all.next().unwrap_or_default())
    }

    pub fn shape_built_in(
        &mut self,
        kind: CabinetKind,
        presence_db: f32,
        mics: (Mic, Option<Mic>),
        blend: f32,
        frames: &mut [Frame],
    ) {
        let (is_first, before) = (self.kind.is_none(), self.level);
        let changes_box = self.kind != Some(kind);
        let mut wanted = None;
        if changes_box || (presence_db - self.shaped_for).abs() > 0.05 {
            let shapes = self.aim(kind, presence_db);
            for ((glide, now), shape) in self.glides.iter_mut().zip(self.coefficients).zip(shapes) {
                glide.reset();
                glide.aim(if is_first { shape } else { now }, frames.len());
                glide.aim(shape, frames.len());
            }
            wanted = Some(shapes);
        }
        // Another box takes its place within a block, which is quick but doesn't click.
        let before = if is_first { self.level } else { before };
        let count = frames.len() as f32;
        for (index, frame) in frames.iter_mut().enumerate() {
            let level = lerp(before, self.level, (index + 1) as f32 / count);
            if wanted.is_some() {
                for (now, glide) in self.coefficients.iter_mut().zip(&mut self.glides) {
                    *now = glide.next();
                }
            }
            for (sample, filters) in frame.iter_mut().zip(&mut self.filters) {
                *sample = filters
                    .iter_mut()
                    .zip(&self.coefficients)
                    .fold(level * *sample, |sound, (filter, c)| filter.process(c, sound));
            }
        }

        self.coefficients = wanted.unwrap_or(self.coefficients);

        let top_hz = kind.voicing().top_hz;
        let (first, second) = mics;
        self.second_share.set(if second.is_some() { blend } else { 0.0 });
        let is_heard = second.is_some() || !self.second_share.is_settled();
        // One that is taken away stays what it was while it fades out.
        self.second_mic = second.or(self.second_mic).filter(|_| is_heard);
        let Some(second) = self.second_mic else {
            self.mics[1].is_idle = true;
            self.mics[0].process(top_hz, changes_box, first, frames);
            return;
        };
        if std::mem::take(&mut self.mics[1].is_idle) {
            self.mics[1].reset();
        }
        let mut other = [[0.0; 2]; BLOCK];
        let other = &mut other[..frames.len()];
        other.copy_from_slice(frames);
        self.mics[0].process(top_hz, changes_box, first, frames);
        self.mics[1].process(top_hz, changes_box, second, other);
        for (frame, other) in frames.iter_mut().zip(other) {
            let share = self.second_share.next();
            for (sample, other) in frame.iter_mut().zip(other) {
                *sample = lerp(*sample, *other, share);
            }
        }
    }

    /// What the recorded speakers make of the input, or silence without any.
    fn play_responses(&mut self, settings: &CabinetSettings, input: &[Frame]) -> [Frame; BLOCK] {
        let mut sound = [[0.0; 2]; BLOCK];
        let both = self.speakers.iter().all(|speaker| speaker.response.now().is_some());
        let blend = if both { [1.0 - settings.blend, settings.blend] } else { [1.0; 2] };
        let gains = [blend[0], blend[1] * db_to_gain(settings.second_db)];
        let late = settings.align_ms * self.sample_rate / 1_000.0;
        let lates = if both { [-late, late] } else { [0.0; 2] };
        let mut any = false;
        for ((speaker, gain), late) in self.speakers.iter_mut().zip(gains).zip(lates) {
            speaker.gain.set(gain);
            if speaker.response.is_playing() {
                speaker.add(late.max(0.0).round() as usize, input, &mut sound[..input.len()]);
                any = true;
            } else {
                speaker.silence();
            }
        }
        if any {
            let presence = &self.coefficients[0];
            for frame in &mut sound[..input.len()] {
                for (sample, filter) in frame.iter_mut().zip(&mut self.presences) {
                    *sample = filter.process(presence, *sample);
                }
            }
        }
        sound
    }
}

impl Effect for Cabinet {
    type Settings = CabinetSettings;

    fn mix(settings: &mut CabinetSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &CabinetSettings, frames: &mut [Frame]) {
        let mut dry = [[0.0; 2]; BLOCK];
        let dry = &mut dry[..frames.len()];
        dry.copy_from_slice(frames);
        self.presence.set(settings.presence_db);
        let presence = self.presence.advance(frames.len());
        for (speaker, response) in self.speakers.iter_mut().zip(&settings.responses) {
            speaker.response.update(response);
        }
        let recorded = self.speakers.iter().any(|speaker| speaker.response.now().is_some());
        self.built_in.set(if recorded { 0.0 } else { 1.0 });
        // The filters also run while they can't be heard: they cost next to nothing, and are
        // ready when a file is taken away.
        let mics = (settings.mic, settings.second_mic);
        self.shape_built_in(settings.kind, presence, mics, settings.blend, frames);
        let responses = self.play_responses(settings, dry);
        for (frame, played) in frames.iter_mut().zip(&responses) {
            let built_in = self.built_in.next();
            for (sample, played) in frame.iter_mut().zip(played) {
                *sample = built_in * *sample + played;
            }
        }

        let rate = self.sample_rate;
        let (low, high) = (settings.low_cut, settings.high_cut);
        let high_pass = |hz| Coefficients::high_pass(rate, hz, BUTTERWORTH_Q);
        let low_pass = |hz| Coefficients::low_pass(rate, hz, BUTTERWORTH_Q);
        self.low_cut.process(low > 1.001 * LOWEST_CUT, low, high_pass, frames);
        self.high_cut.process(high < 0.999 * HIGHEST_CUT, high, low_pass, frames);
        self.mix.set(settings.mix);
        for (frame, dry) in frames.iter_mut().zip(dry) {
            let mix = self.mix.next();
            for (sample, dry) in frame.iter_mut().zip(dry) {
                *sample = lerp(*dry, *sample, mix);
            }
        }
    }

    fn reset(&mut self) {
        self.filters = Default::default();
        self.presences = Default::default();
        self.built_in.reset();
        self.speakers.iter_mut().for_each(Speaker::reset);
        self.low_cut.reset();
        self.high_cut.reset();
        self.mix.reset();
        self.presence.reset();
        self.mics.iter_mut().for_each(Microphone::reset);
        self.second_mic = None;
        self.second_share.reset();
        self.kind = None;
    }
}
