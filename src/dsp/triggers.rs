//! Triggers switch things by how and what is played: each waits for one condition, and is on or off.

use super::modulation::{Follower, FollowerSettings};
use super::pitch::tracker::Tracker;
use super::{db_to_gain, gain_to_db};

pub const TRIGGERS: usize = 3;

/// What a trigger waits for. Notes are MIDI numbers.
#[derive(Clone, Copy, PartialEq)]
pub enum When {
    /// Lets go once the level is `gap_db` on the other side.
    Louder {
        db: f32,
        gap_db: f32,
    },
    Softer {
        db: f32,
        gap_db: f32,
    },
    /// A pick this much louder than those before it, until the next that isn't.
    Harder {
        db: f32,
    },
    Above {
        note: f32,
    },
    Below {
        note: f32,
    },
    Between {
        low: f32,
        high: f32,
    },
    /// In notes per second.
    Faster {
        speed: f32,
    },
    Slower {
        speed: f32,
    },
    Held {
        seconds: f32,
    },
    Silence {
        seconds: f32,
    },
    /// The last beats of every so many in the song.
    Song {
        every: f64,
        last: f64,
    },
}

/// What it does once that happens.
#[derive(Clone, Copy, PartialEq)]
pub enum Act {
    While,
    Seconds(f32),
    Beats(f64),
    Toggle,
}

/// What it does to its layer.
#[derive(Clone, Copy, PartialEq)]
pub enum OnLayer {
    Nothing,
    Plays,
    Rests,
}

#[derive(Clone)]
pub struct TriggerSettings {
    pub when: When,
    pub act: Act,
    /// Changes wait for the next multiple of so many beats while the song plays.
    pub grid: Option<f64>,
    /// How long it stays on or off at least.
    pub shortest_seconds: f32,
    /// How long it takes to let go.
    pub fade_seconds: f32,
    pub layer: OnLayer,
}

/// What the window shows of a trigger.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Sight {
    /// Where the playing is, in the unit of what the trigger waits for.
    pub now: Option<f32>,
    /// The same for the last note picked, which is there to be used after the hands let go.
    pub last: Option<f32>,
    pub on: bool,
}

/// How long after its start a note is at its loudest.
const PICK_SECONDS: f32 = 0.03;
/// How much each pick counts towards what is usual.
const PICK_SHARE: f32 = 0.25;
/// Notes further apart than this are no run.
const LONGEST_INTERVAL: f32 = 2.0;
const INTERVALS: usize = 3;
/// Speeds go this much past the limit before a trigger lets go, and notes so many semitones.
const SPEED_GAP: f32 = 0.8;
const NOTE_GAP: f32 = 0.3;
/// Fast enough for a switch, without a click on a knob.
const RISE_SECONDS: f32 = 0.005;
/// The host says where the song is with every buffer. None is longer than this.
const LONGEST_BUFFER: f64 = 1.0;

/// The level is the highest sample of so many milliseconds, enough for half a wave of a guitar's
/// lowest note, and is compared to the lowest of a while too short for beating strings to swell much.
const LEVEL_CHUNKS: usize = 8;
const LEVELS: usize = 20;
/// A pick is a rise of this much (5 dB), more than two strings beating against each other make.
const PICK_JUMP: f32 = 1.8;
/// Longer than the levels compared, or the same rise would count twice.
const PICK_HOLD: usize = 60;

/// Finds each pick by the dip before it, when the pick or a finger touches the string. Unlike
/// [`Onsets`](super::onsets::Onsets) it needs no jump above how loud it was, so it also hears even
/// runs and soft notes after loud ones.
struct Picks {
    chunk: usize,
    left: usize,
    peak: f32,
    /// By the millisecond, the last first.
    peaks: [f32; LEVEL_CHUNKS],
    levels: [f32; LEVELS],
    hold: usize,
}

impl Picks {
    fn new(sample_rate: f32) -> Self {
        let chunk = ((0.001 * sample_rate) as usize).max(1);
        Self {
            chunk,
            left: chunk,
            peak: 0.0,
            peaks: [0.0; LEVEL_CHUNKS],
            levels: [0.0; LEVELS],
            hold: 0,
        }
    }

    /// Whether a pick louder than the threshold is found with this sample, of which only the
    /// magnitude is given.
    fn hear(&mut self, sample: f32, threshold: f32) -> bool {
        self.peak = self.peak.max(sample);
        self.left -= 1;
        if self.left > 0 {
            return false;
        }
        self.left = self.chunk;
        self.peaks.rotate_right(1);
        self.peaks[0] = std::mem::take(&mut self.peak);
        let level = self.peaks.iter().copied().fold(0.0, f32::max);
        let lowest = self.levels.iter().copied().fold(level, f32::min);
        self.levels.rotate_right(1);
        self.levels[0] = level;
        self.hold = self.hold.saturating_sub(1);
        let starts = self.hold == 0 && level > threshold && level > PICK_JUMP * lowest;
        if starts {
            self.hold = PICK_HOLD;
        }
        starts
    }

    fn reset(&mut self) {
        *self = Self { chunk: self.chunk, left: self.chunk, ..Self::new(1.0) };
    }
}

/// What all triggers of a layer know about the playing.
struct Ears {
    sample_rate: f32,
    follower: Follower,
    picks: Picks,
    tracker: Tracker,
    level_db: f32,
    is_quiet: bool,
    quiet_seconds: f32,
    /// Whether a note started in this block.
    started: bool,
    /// Seconds since the last note started, if there was one since it was quiet.
    since: Option<f32>,
    /// The highest sample of the last pick, and whether its loudest part may still come.
    peak: f32,
    is_picking: bool,
    /// How loud picks were lately. None before the first.
    usual_db: Option<f32>,
    /// How much louder than usual the last pick was.
    rise_db: f32,
    intervals: [f32; INTERVALS],
    counted: usize,
    note: Option<f32>,
}

impl Ears {
    fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            follower: Follower::new(sample_rate),
            picks: Picks::new(sample_rate),
            tracker: Tracker::new(sample_rate),
            level_db: gain_to_db(0.0),
            is_quiet: true,
            quiet_seconds: 0.0,
            started: false,
            since: None,
            peak: 0.0,
            is_picking: false,
            usual_db: None,
            rise_db: 0.0,
            intervals: [0.0; INTERVALS],
            counted: 0,
            note: None,
        }
    }

    fn hear(&mut self, input: &[f32], threshold_db: f32, with_pitch: bool) {
        let seconds = input.len() as f32 / self.sample_rate;
        let settings = FollowerSettings { sensitivity: 0.0, attack_ms: 2.0, release_ms: 100.0 };
        self.level_db = gain_to_db(self.follower.advance(&settings, input));
        self.is_quiet = self.level_db < threshold_db;
        self.quiet_seconds = if self.is_quiet { self.quiet_seconds + seconds } else { 0.0 };

        self.since = self.since.map(|since| since + seconds);
        self.started = false;
        let threshold = db_to_gain(threshold_db);
        for sample in input {
            if self.picks.hear(sample.abs(), threshold) {
                self.finish_pick();
                self.start_note();
            }
            if self.is_picking {
                self.peak = self.peak.max(sample.abs());
            }
        }
        if self.is_picking {
            self.rise_db = self.usual_db.map_or(0.0, |usual| gain_to_db(self.peak) - usual);
            if self.since.is_some_and(|since| since >= PICK_SECONDS) {
                self.finish_pick();
            }
        }
        if self.is_quiet && !self.is_picking {
            self.since = None;
        }

        if with_pitch {
            for sample in input {
                self.tracker.push(*sample);
            }
            if let Some(period) = self.tracker.period() {
                self.note = Some(69.0 + 12.0 * (self.sample_rate / period / 440.0).log2());
            }
        }
    }

    fn start_note(&mut self) {
        match self.since {
            Some(since) if since < LONGEST_INTERVAL => {
                self.intervals.rotate_right(1);
                self.intervals[0] = since;
                self.counted = (self.counted + 1).min(INTERVALS);
            }
            _ => self.counted = 0,
        }
        self.since = Some(0.0);
        self.started = true;
        self.is_picking = true;
        self.peak = 0.0;
    }

    fn finish_pick(&mut self) {
        if std::mem::replace(&mut self.is_picking, false) {
            let peak_db = gain_to_db(self.peak);
            let usual = self.usual_db.unwrap_or(peak_db);
            self.usual_db = Some(usual + PICK_SHARE * (peak_db - usual));
        }
    }

    /// The seconds between the last notes, on average. None before the second of a run.
    fn interval(&self) -> Option<f32> {
        let known = &self.intervals[..self.counted];
        (!known.is_empty()).then(|| known.iter().sum::<f32>() / known.len() as f32)
    }

    /// Notes per second, which falls while the next is late.
    fn speed(&self) -> f32 {
        let since = self.since.unwrap_or(f32::INFINITY);
        self.interval().map_or(0.0, |interval| 1.0 / interval.max(since))
    }

    fn held_seconds(&self) -> f32 {
        self.since.unwrap_or(0.0)
    }

    fn reset(&mut self) {
        self.follower.reset();
        self.picks.reset();
        self.tracker.reset();
        self.level_db = gain_to_db(0.0);
        self.is_quiet = true;
        self.quiet_seconds = 0.0;
        self.started = false;
        self.since = None;
        self.peak = 0.0;
        self.is_picking = false;
        self.usual_db = None;
        self.rise_db = 0.0;
        self.counted = 0;
        self.note = None;
    }
}

/// Where the song is, going on by itself between what the host says and while it is stopped.
struct Song {
    beats: f64,
    since_aligned: f64,
    /// Where the block being processed starts.
    before: f64,
}

impl Song {
    fn advance(&mut self, aligned: Option<f64>, seconds: f64, tempo: f32) {
        self.since_aligned += seconds;
        if let Some(beats) = aligned {
            self.beats = beats;
            self.since_aligned = 0.0;
        }
        self.before = self.beats;
        self.beats += seconds * f64::from(tempo) / 60.0;
    }

    /// Whether the block may change something that waits for every so many beats.
    fn reaches(&self, grid: Option<f64>) -> bool {
        let Some(grid) = grid.filter(|_| self.since_aligned < LONGEST_BUFFER) else { return true };
        // The host's beats and those counted here differ a little, which must not hide a line.
        ((self.before - 1e-6) / grid).ceil() * grid < self.beats
    }
}

struct Trigger {
    /// Whether what it waits for is the case, and was in the block before.
    met: bool,
    /// Whether the last pick was already hard enough.
    fired: bool,
    /// A start that waits for its time.
    pending: bool,
    wanted: bool,
    on: bool,
    left_seconds: f32,
    since_change: f32,
    value: f32,
}

impl Trigger {
    const NEW: Self = Self {
        met: false,
        fired: false,
        pending: false,
        wanted: false,
        on: false,
        left_seconds: 0.0,
        since_change: f32::INFINITY,
        value: 0.0,
    };

    /// Whether the condition holds, and whether it came true with this block.
    fn listen(&mut self, when: When, ears: &Ears, song: &Song) -> bool {
        let before = self.met;
        let mut again = false;
        // How far something may fall back before it no longer holds.
        let slack = |gap: f32| if before { gap } else { 0.0 };
        // Without a new note the last one counts.
        let note = |test: &dyn Fn(f32) -> bool| ears.note.is_some_and(test);
        self.met = match when {
            When::Louder { db, gap_db } => ears.level_db >= db - slack(gap_db),
            When::Softer { db, gap_db } => ears.level_db < db + slack(gap_db),
            When::Harder { db } => {
                self.fired &= !ears.started;
                again = !self.fired && ears.since.is_some() && ears.rise_db >= db;
                // `rise_db` is still that of the pick before until this one is heard.
                again &= ears.is_picking;
                self.fired |= again;
                !ears.is_quiet && (self.fired || before && ears.is_picking)
            }
            When::Above { note: limit } => note(&|n| n >= limit - 0.5 - slack(NOTE_GAP)),
            When::Below { note: limit } => note(&|n| n <= limit + 0.5 + slack(NOTE_GAP)),
            When::Between { low, high } => {
                let reach = 0.5 + slack(NOTE_GAP);
                note(&|n| n >= low.min(high) - reach && n <= low.max(high) + reach)
            }
            When::Faster { speed } => ears.speed() >= speed * if before { SPEED_GAP } else { 1.0 },
            When::Slower { speed } => {
                ears.since.is_some() && ears.speed() < speed / if before { SPEED_GAP } else { 1.0 }
            }
            When::Held { seconds } => ears.held_seconds() >= seconds,
            When::Silence { seconds } => ears.quiet_seconds >= seconds,
            When::Song { every, last } => song.before.rem_euclid(every) >= every - last - 1e-6,
        };
        again || self.met && !before
    }

    fn advance(
        &mut self,
        settings: &TriggerSettings,
        ears: &Ears,
        song: &Song,
        seconds: f32,
        tempo: f32,
    ) -> f32 {
        let starts = self.listen(settings.when, ears, song);
        self.since_change += seconds;
        let rested = self.since_change >= settings.shortest_seconds;
        let may_change = song.reaches(settings.grid);
        let before = self.on;
        let length = match settings.act {
            Act::Seconds(length) => Some(length),
            Act::Beats(beats) => Some((beats * 60.0 / f64::from(tempo)) as f32),
            Act::While | Act::Toggle => None,
        };
        if let Some(length) = length {
            self.left_seconds -= seconds;
            self.on &= self.left_seconds > 0.0;
            self.pending |= starts;
            if self.pending && may_change && (before || rested) {
                self.pending = false;
                self.left_seconds = length;
                self.on = true;
            }
            self.wanted = self.on;
        } else {
            self.pending = false;
            self.left_seconds = 0.0;
            match settings.act {
                Act::Toggle => self.wanted ^= starts,
                _ => self.wanted = self.met,
            }
            if may_change && rested {
                self.on = self.wanted;
            }
        }
        if self.on != before {
            self.since_change = 0.0;
        }
        self.value = if self.on {
            (self.value + seconds / RISE_SECONDS).min(1.0)
        } else {
            (self.value - seconds / settings.fade_seconds).max(0.0)
        };
        self.value
    }
}

/// One layer's triggers.
pub struct Triggers {
    ears: Ears,
    song: Song,
    triggers: [Trigger; TRIGGERS],
}

impl Triggers {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            ears: Ears::new(sample_rate),
            song: Song { beats: 0.0, since_aligned: f64::INFINITY, before: 0.0 },
            triggers: [Trigger::NEW; TRIGGERS],
        }
    }

    /// Moves on by a block of input, and returns how far each trigger is on, from 0 to 1. Those not
    /// in use stay off.
    pub fn advance(
        &mut self,
        settings: &[TriggerSettings; TRIGGERS],
        used: [bool; TRIGGERS],
        threshold_db: f32,
        input: &[f32],
        song: Option<f64>,
        tempo: f32,
    ) -> [f32; TRIGGERS] {
        let seconds = input.len() as f32 / self.ears.sample_rate;
        self.song.advance(song, f64::from(seconds), tempo);
        let hears_pitch = settings.iter().zip(used).any(|(settings, used)| {
            used && matches!(
                settings.when,
                When::Above { .. } | When::Below { .. } | When::Between { .. }
            )
        });
        self.ears.hear(input, threshold_db, hears_pitch);
        let mut values = [0.0; TRIGGERS];
        let all = self.triggers.iter_mut().zip(settings).zip(used).zip(&mut values);
        for (((trigger, settings), used), value) in all {
            if used {
                *value = trigger.advance(settings, &self.ears, &self.song, seconds, tempo);
            } else {
                *trigger = Trigger::NEW;
            }
        }
        values
    }

    pub fn sights(&self, settings: &[TriggerSettings; TRIGGERS]) -> [Sight; TRIGGERS] {
        let ears = &self.ears;
        let picked = ears.usual_db.is_some();
        std::array::from_fn(|index| {
            let (now, last) = match settings[index].when {
                When::Louder { .. } | When::Softer { .. } => {
                    (Some(ears.level_db), picked.then(|| gain_to_db(ears.peak)))
                }
                When::Harder { .. } => (picked.then_some(ears.rise_db), None),
                When::Above { .. } | When::Below { .. } | When::Between { .. } => {
                    (ears.note, ears.note)
                }
                When::Faster { .. } | When::Slower { .. } => {
                    (Some(ears.speed()), ears.interval().map(f32::recip))
                }
                When::Held { .. } => (Some(ears.held_seconds()), None),
                When::Silence { .. } => (Some(ears.quiet_seconds), None),
                When::Song { every, .. } => (Some(self.song.beats.rem_euclid(every) as f32), None),
            };
            Sight { now, last, on: self.triggers[index].on }
        })
    }

    pub fn reset(&mut self) {
        self.ears.reset();
        self.song.since_aligned = f64::INFINITY;
        self.triggers = [Trigger::NEW; TRIGGERS];
    }
}

/// How much of a layer is heard with its triggers there: with any that play it, as far as one of
/// them is on, and never while one that rests it is.
pub fn presence(settings: &[TriggerSettings; TRIGGERS], values: [f32; TRIGGERS]) -> f32 {
    let of = |layer: OnLayer| {
        let own = settings.iter().zip(values).filter(move |(settings, _)| settings.layer == layer);
        own.map(|(_, value)| value).reduce(f32::max)
    };
    of(OnLayer::Plays).unwrap_or(1.0) * (1.0 - of(OnLayer::Rests).unwrap_or(0.0))
}
