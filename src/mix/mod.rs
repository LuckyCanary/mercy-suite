//! The levels of all tracks of a project in one place. Every plugin of this file that plays on a
//! track measures it, and shows up in the window of a plugin of its own, Mercy Mix.

mod plugin;
#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use nice_plug::prelude::AtomicF32;
pub use plugin::{EDITS, MercyMix, MixParams};

use crate::dsp::loudness::{Ear, ear_weights};
use crate::dsp::smooth::Smooth;
use crate::dsp::svf::{Coefficients, Svf};
use crate::dsp::{Frame, db_to_gain, gain_to_db};

pub const LEVELS_DB: std::ops::RangeInclusive<f32> = -40.0..=24.0;
/// Quieter than this, a track rests, which says nothing about how loud it is.
const PAUSE_DB: f32 = -55.0;
/// How much of a track has to be heard before it can be balanced, in seconds.
pub const LEAST_SECONDS: f32 = 3.0;
/// Older sound counts less and less after this long.
const SPAN_SECONDS: f32 = 90.0;
/// Sound is judged in stretches of this length.
const STRETCH_SECONDS: f32 = 0.1;
/// Where bass and kick are.
const LOWS_HZ: f32 = 120.0;
/// How far the sum should stay below full scale, for what mastering or a louder part adds.
pub const HEADROOM_DB: f32 = 6.0;
/// The peaks of tracks rarely meet. Added up like noise and raised by this, they come close to those
/// of the sum.
const MEETING_DB: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Other,
    Drums,
    Bass,
    Rhythm,
    Harmony,
    Melody,
    Voice,
    /// Hears the sum of the others, and is left alone.
    Master,
}

impl Role {
    pub const ALL: [Self; 8] = [
        Self::Other,
        Self::Drums,
        Self::Bass,
        Self::Rhythm,
        Self::Harmony,
        Self::Melody,
        Self::Voice,
        Self::Master,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Other => "Other",
            Self::Drums => "Drums",
            Self::Bass => "Bass",
            Self::Rhythm => "Rhythm",
            Self::Harmony => "Harmony",
            Self::Melody => "Melody",
            Self::Voice => "Voice",
            Self::Master => "Master",
        }
    }

    /// How loud it should be, in LUFS, before all are moved together to keep the headroom.
    fn target_db(self) -> f32 {
        match self {
            Self::Voice => -19.0,
            Self::Drums | Self::Melody => -20.0,
            Self::Bass => -21.0,
            Self::Rhythm | Self::Other => -23.5,
            Self::Harmony => -26.0,
            Self::Master => 0.0,
        }
    }

    /// The role a track's name suggests.
    fn guess(name: &str) -> Option<Self> {
        let name = name.to_lowercase();
        let known = [
            (Self::Master, &["master", "mix bus"][..]),
            (Self::Drums, &["drum", "kick", "snare", "perc", "beat"]),
            (Self::Bass, &["bass"]),
            (Self::Voice, &["voice", "vocal", "vox", "mic"]),
            (Self::Harmony, &["harmon", "pad", "string", "ambient"]),
            (Self::Melody, &["melod", "lead", "solo"]),
            (Self::Rhythm, &["rhythm", "chord", "guitar"]),
        ];
        let fits = |words: &[&str]| words.iter().any(|word| name.contains(word));
        known.into_iter().find(|(_, words)| fits(words)).map(|(role, _)| role)
    }
}

#[derive(Default)]
struct Names {
    /// The host's, and one typed instead of it.
    host: String,
    own: String,
}

/// A plugin on a track, as every window sees it.
pub struct Track {
    number: u64,
    names: Mutex<Names>,
    role: AtomicU8,
    /// Whether the role was chosen and not guessed.
    is_chosen: AtomicBool,
    level_db: AtomicF32,
    /// The mean squares of all of it, by ear, and of its lows, the highest peak, and over how many
    /// seconds. All before the level.
    loudness: AtomicF32,
    lows: AtomicF32,
    peak: AtomicF32,
    seconds: AtomicF32,
    is_restarting: AtomicBool,
}

impl Default for Track {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            number: NEXT.fetch_add(1, Ordering::Relaxed),
            names: Mutex::default(),
            role: AtomicU8::new(Role::Other as u8),
            is_chosen: AtomicBool::new(false),
            level_db: AtomicF32::new(0.0),
            loudness: AtomicF32::new(0.0),
            lows: AtomicF32::new(0.0),
            peak: AtomicF32::new(0.0),
            seconds: AtomicF32::new(0.0),
            is_restarting: AtomicBool::new(false),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

impl Track {
    pub fn number(&self) -> u64 {
        self.number
    }

    pub fn name(&self) -> String {
        let names = lock(&self.names);
        match (names.own.is_empty(), names.host.is_empty()) {
            (false, _) => names.own.clone(),
            (true, false) => names.host.clone(),
            (true, true) => format!("Track {}", self.number),
        }
    }

    /// An empty one goes back to the host's.
    pub fn rename(&self, name: &str) {
        let one_line = name.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut names = lock(&self.names);
        names.own = if one_line == names.host { String::new() } else { one_line };
        drop(names);
        self.guess_role();
    }

    /// The name the host has for the track.
    pub fn tell_name(&self, name: &str) {
        lock(&self.names).host = name.to_owned();
        self.guess_role();
    }

    fn guess_role(&self) {
        if !self.is_chosen.load(Ordering::Relaxed)
            && let Some(role) = Role::guess(&self.name())
        {
            self.role.store(role as u8, Ordering::Relaxed);
        }
    }

    pub fn role(&self) -> Role {
        Role::ALL[self.role.load(Ordering::Relaxed) as usize]
    }

    pub fn choose_role(&self, role: Role) {
        self.role.store(role as u8, Ordering::Relaxed);
        self.is_chosen.store(true, Ordering::Relaxed);
    }

    pub fn level_db(&self) -> f32 {
        self.level_db.load(Ordering::Relaxed)
    }

    pub fn set_level(&self, db: f32) {
        self.level_db.store(db.clamp(*LEVELS_DB.start(), *LEVELS_DB.end()), Ordering::Relaxed);
    }

    /// Forgets what was measured.
    pub fn measure_again(&self) {
        self.is_restarting.store(true, Ordering::Relaxed);
        self.seconds.store(0.0, Ordering::Relaxed);
    }

    /// What was measured so far, before the level.
    pub fn measured(&self) -> Measured {
        let power_db = |power: &AtomicF32| 0.5 * gain_to_db(power.load(Ordering::Relaxed));
        Measured {
            role: self.role(),
            seconds: self.seconds.load(Ordering::Relaxed),
            loudness_db: power_db(&self.loudness),
            lows_db: power_db(&self.lows),
            peak_db: gain_to_db(self.peak.load(Ordering::Relaxed)),
        }
    }

    /// For the project: the level, the role if it was chosen, and a name that was typed.
    pub fn save(&self) -> String {
        let role = match self.is_chosen.load(Ordering::Relaxed) {
            true => self.role().name(),
            false => "-",
        };
        format!("{} {role} {}", self.level_db(), lock(&self.names).own)
    }

    pub fn restore(&self, text: &str) {
        let mut words = text.splitn(3, ' ');
        let level: f32 = words.next().and_then(|word| word.parse().ok()).unwrap_or(0.0);
        self.set_level(if level.is_finite() { level } else { 0.0 });
        let role = words.next().unwrap_or("-");
        let role = Role::ALL.into_iter().find(|known| known.name() == role);
        self.is_chosen.store(role.is_some(), Ordering::Relaxed);
        self.role.store(role.unwrap_or(Role::Other) as u8, Ordering::Relaxed);
        lock(&self.names).own = words.next().unwrap_or("").to_owned();
        self.guess_role();
    }
}

/// The plugins that are loaded. Hosts that run each in a process of its own keep them apart.
#[derive(Default)]
pub struct Tracks(Mutex<Vec<Weak<Track>>>);

impl Tracks {
    /// Those of this process.
    pub fn shared() -> &'static Self {
        static SHARED: Tracks = Tracks(Mutex::new(Vec::new()));
        &SHARED
    }

    pub fn join(&self, track: &Arc<Track>) {
        let mut tracks = lock(&self.0);
        tracks.retain(|other| other.strong_count() > 0);
        let own = Arc::downgrade(track);
        if !tracks.iter().any(|other| other.ptr_eq(&own)) {
            tracks.push(own);
        }
    }

    /// In the order of their roles, and for each as they were loaded.
    pub fn all(&self) -> Vec<Arc<Track>> {
        let mut tracks: Vec<_> = lock(&self.0).iter().filter_map(Weak::upgrade).collect();
        let place = |role: Role| match role {
            Role::Other => Role::Voice as u8,
            role => role as u8,
        };
        tracks.sort_by_key(|track| (place(track.role()), track.number));
        tracks
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Measured {
    pub role: Role,
    pub seconds: f32,
    pub loudness_db: f32,
    pub lows_db: f32,
    pub peak_db: f32,
}

impl Measured {
    pub fn is_enough(&self) -> bool {
        self.seconds >= LEAST_SECONDS
    }
}

/// How high the sum of peaks probably gets, each with its level.
fn sum_peak_db(peaks_db: impl Iterator<Item = f32>) -> f32 {
    let power: f32 = peaks_db.map(|peak| db_to_gain(peak).powi(2)).sum();
    0.5 * gain_to_db(power) + MEETING_DB
}

/// The level for each track by its role and loudness, all low enough together to keep the headroom.
/// Nothing for tracks that weren't heard for long enough, and for the master.
pub fn balance(tracks: &[Measured]) -> Vec<Option<f32>> {
    let level = |track: &Measured| {
        let is_meant = track.is_enough() && track.role != Role::Master;
        is_meant.then(|| track.role.target_db() - track.loudness_db)
    };
    let levels: Vec<Option<f32>> = tracks.iter().map(level).collect();
    let peaks =
        tracks.iter().zip(&levels).filter_map(|(track, level)| Some(track.peak_db + (*level)?));
    let too_high = (sum_peak_db(peaks) + HEADROOM_DB).max(0.0);
    let limit = |level: f32| (level - too_high).clamp(*LEVELS_DB.start(), *LEVELS_DB.end());
    levels.into_iter().map(|level| level.map(limit)).collect()
}

/// What stands out in the mix as it is, for tracks with these names and levels.
pub fn advice(tracks: &[(String, f32, Measured)]) -> String {
    let heard: Vec<_> = tracks.iter().filter(|(_, _, track)| track.is_enough()).collect();
    if heard.is_empty() {
        return "Play the song. After a few seconds of each track, click Balance.".to_owned();
    }
    let is_part = |track: &Measured| track.role != Role::Master;
    let master = heard.iter().find(|(_, _, track)| !is_part(track));
    let parts: Vec<_> = heard.iter().filter(|(_, _, track)| is_part(track)).collect();
    let peak = |(_, level, track): &(String, f32, Measured)| track.peak_db + level;
    let sum = match master {
        Some(master) => peak(master),
        None => sum_peak_db(parts.iter().map(|track| peak(track))),
    };
    let loudest = parts.iter().max_by(|a, b| peak(a).total_cmp(&peak(b)));
    if sum > -1.0
        && let Some(loudest) = loudest
    {
        let about = if master.is_some() { "peaks" } else { "probably peaks" };
        return format!(
            "The sum {about} at {sum:+.1} dB, which is too loud. {} takes the most room.",
            loudest.0
        );
    }
    let mut lows: Vec<(f32, &str)> =
        parts.iter().map(|(name, level, track)| (track.lows_db + level, name.as_str())).collect();
    lows.sort_by(|a, b| b.0.total_cmp(&a.0));
    if let [(first, one), (second, other), ..] = lows[..]
        && first - second < 6.0
        && second > -36.0
    {
        return format!("{one} and {other} share the lows. Cut those of one with an EQ.");
    }
    format!("The sum stays about {:.0} dB below full scale.", -sum)
}

/// The audio thread's side of a track: measures it, then sets its level.
pub struct Channel {
    sample_rate: f32,
    weights: [Coefficients; 2],
    ear: Ear,
    low_pass: Coefficients,
    lows: [[Svf; 2]; 2],
    /// Of the stretch that isn't over yet: loudness, lows, peak and how many frames.
    sums: [f32; 2],
    peak: f32,
    count: usize,
    level: Smooth,
}

impl Channel {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            weights: ear_weights(sample_rate),
            ear: Ear::default(),
            low_pass: Coefficients::low_pass(sample_rate, LOWS_HZ, 0.707),
            lows: Default::default(),
            sums: [0.0; 2],
            peak: 0.0,
            count: 0,
            level: Smooth::new(sample_rate, 20.0),
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.sample_rate);
    }

    /// Sound only counts while the song plays, or tuning up would be part of the mix.
    pub fn process(&mut self, track: &Track, plays: bool, left: &mut [f32], right: &mut [f32]) {
        if plays {
            self.measure(track, left, right);
        }
        // The master only listens, whatever it was before.
        let level_db = if track.role() == Role::Master { 0.0 } else { track.level_db() };
        self.level.set(db_to_gain(level_db));
        if level_db == 0.0 && self.level.is_settled() {
            return;
        }
        for (left, right) in left.iter_mut().zip(right) {
            let gain = self.level.next();
            *left *= gain;
            *right *= gain;
        }
    }

    fn measure(&mut self, track: &Track, left: &[f32], right: &[f32]) {
        if track.is_restarting.swap(false, Ordering::Relaxed) {
            for value in [&track.loudness, &track.lows, &track.peak, &track.seconds] {
                value.store(0.0, Ordering::Relaxed);
            }
            (self.sums, self.peak, self.count) = ([0.0; 2], 0.0, 0);
        }
        for (left, right) in left.iter().zip(right) {
            let frame: Frame = [*left, *right].map(|x| if x.is_finite() { x } else { 0.0 });
            self.sums[0] += self.ear.hear_frames(&self.weights, &[frame]);
            for (filters, sample) in self.lows.iter_mut().zip(frame) {
                let low = filters.iter_mut().fold(sample, |x, f| f.process(&self.low_pass, x));
                self.sums[1] += 0.5 * low * low;
            }
            self.peak = self.peak.max(frame[0].abs()).max(frame[1].abs());
            self.count += 1;
            if self.count as f32 >= STRETCH_SECONDS * self.sample_rate {
                self.end_stretch(track);
            }
        }
    }

    fn end_stretch(&mut self, track: &Track) {
        let powers = self.sums.map(|sum| sum / self.count as f32);
        if 0.5 * gain_to_db(powers[0]) > PAUSE_DB {
            let seconds =
                (track.seconds.load(Ordering::Relaxed) + STRETCH_SECONDS).min(SPAN_SECONDS);
            let share = STRETCH_SECONDS / seconds;
            for (mean, power) in [&track.loudness, &track.lows].into_iter().zip(powers) {
                let old = mean.load(Ordering::Relaxed);
                mean.store(old + share * (power - old), Ordering::Relaxed);
            }
            track.peak.fetch_max(self.peak, Ordering::Relaxed);
            track.seconds.store(seconds, Ordering::Relaxed);
        }
        (self.sums, self.peak, self.count) = ([0.0; 2], 0.0, 0);
    }
}
