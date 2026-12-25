//! The sources that move knobs by themselves. Each layer has its own, which all listen to the
//! input as played, before any effect.

use std::f32::consts::{PI, TAU};

use super::onsets::Onsets;
use super::pitch::tracker::Tracker;
use super::smooth::Smooth;
use super::stages::EffectSettings;
use super::tremolo::STEPS;
use super::triggers::{OnLayer, Sight, TRIGGERS, TriggerSettings, Triggers, presence};
use super::{db_to_gain, keep, lerp};

pub const MACROS: usize = 8;

/// The LFOs go from -1 to 1, the others from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Lfo1,
    Lfo2,
    Envelope,
    Note,
    Pitch,
    Macro1,
    Macro2,
    Macro3,
    Macro4,
    Macro5,
    Macro6,
    Macro7,
    Macro8,
    Trigger1,
    Trigger2,
    Trigger3,
}

impl Source {
    pub const ALL: [Source; 5 + MACROS + TRIGGERS] = [
        Source::Lfo1,
        Source::Lfo2,
        Source::Envelope,
        Source::Note,
        Source::Pitch,
        Source::Macro1,
        Source::Macro2,
        Source::Macro3,
        Source::Macro4,
        Source::Macro5,
        Source::Macro6,
        Source::Macro7,
        Source::Macro8,
        Source::Trigger1,
        Source::Trigger2,
        Source::Trigger3,
    ];

    pub fn goes_both_ways(self) -> bool {
        matches!(self, Source::Lfo1 | Source::Lfo2)
    }

    pub fn is_trigger(self) -> bool {
        matches!(self, Source::Trigger1 | Source::Trigger2 | Source::Trigger3)
    }
}

/// Where every source is now, by [`Source::ALL`].
pub type Values = [f32; Source::ALL.len()];

/// The knobs of one effect, some of which sources move. The audio thread reads them for every
/// block, so that must neither wait nor allocate.
pub trait MovedKnobs: Send + Sync {
    fn uses(&self, source: Source) -> bool;

    /// Whether the effect is on, and its settings, which must be those of its effect.
    fn read(&self, sources: &Values, tempo: f32) -> (bool, EffectSettings);

    /// How many beats the effect's wave lasts, if it follows the tempo, as last read.
    fn cycle(&self, tempo: f32) -> Option<f64>;
}

#[derive(Clone, Copy, PartialEq)]
pub enum LfoWave {
    Sine,
    Triangle,
    Rise,
    Fall,
    Square,
    /// A new level at random for each cycle.
    Hold,
    /// The same, gliding from one to the next.
    Drift,
    /// The drawn steps, one after the other.
    Steps,
    /// The same as points of a curve.
    Curve,
}

impl LfoWave {
    /// Its level in a cycle at `phase`, from 0 to 1, or nothing if every cycle is another.
    pub fn at(self, phase: f32, drawn: &[f32; STEPS]) -> Option<f32> {
        Some(match self {
            Self::Sine => (TAU * phase).sin(),
            Self::Triangle => 1.0 - 4.0 * ((phase + 0.25).fract() - 0.5).abs(),
            Self::Rise => 2.0 * phase - 1.0,
            Self::Fall => 1.0 - 2.0 * phase,
            Self::Square => {
                if phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Self::Steps => drawn[(phase * STEPS as f32) as usize % STEPS],
            Self::Curve => {
                // Each point is in the middle of its step.
                let place = phase * STEPS as f32 + STEPS as f32 - 0.5;
                let step = place as usize;
                let round = 0.5 - 0.5 * (PI * place.fract()).cos();
                lerp(drawn[step % STEPS], drawn[(step + 1) % STEPS], round)
            }
            Self::Hold | Self::Drift => return None,
        })
    }
}

#[derive(Clone, Copy)]
pub enum LfoRate {
    Hertz(f32),
    /// The length of a cycle, which then also starts where the song has it.
    Beats(f64),
}

#[derive(Clone)]
pub struct LfoSettings {
    pub wave: LfoWave,
    /// For the waves that are drawn, from -1 to 1.
    pub drawn: [f32; STEPS],
    pub rate: LfoRate,
}

#[derive(Clone)]
pub struct FollowerSettings {
    /// At 0 only full-scale sound counts as loudest, at 1 sound at -40 dB does.
    pub sensitivity: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
}

#[derive(Clone)]
pub struct NoteSettings {
    pub threshold_db: f32,
    pub attack_ms: f32,
    pub decay_ms: f32,
}

#[derive(Clone)]
pub struct SourceSettings {
    pub lfos: [LfoSettings; 2],
    pub follower: FollowerSettings,
    pub note: NoteSettings,
    pub triggers: [TriggerSettings; TRIGGERS],
}

impl SourceSettings {
    /// Whether a trigger decides when the layer is heard.
    pub fn switch_the_layer(&self) -> bool {
        self.triggers.iter().any(|trigger| trigger.layer != OnLayer::Nothing)
    }
}

/// Rounds the corners off jumps, so that a knob crosses its way in several blocks.
const LFO_GLIDE_MS: f32 = 2.0;

struct Lfo {
    /// In whole cycles since the start, of the song or of the sound.
    position: f64,
    seed: u64,
    glide: Smooth,
}

impl Lfo {
    fn new(sample_rate: f32, seed: u64) -> Self {
        Self { position: 0.0, seed, glide: Smooth::new(sample_rate, LFO_GLIDE_MS) }
    }

    /// Where it is at the end of the next `seconds`. `song` is where these start, in beats.
    fn advance(
        &mut self,
        settings: &LfoSettings,
        song: Option<f64>,
        tempo: f32,
        seconds: f64,
        count: usize,
    ) -> f32 {
        self.position += match settings.rate {
            LfoRate::Hertz(hz) => f64::from(hz) * seconds,
            LfoRate::Beats(beats) => {
                if let Some(song) = song {
                    self.position = song / beats;
                }
                f64::from(tempo) / 60.0 * seconds / beats
            }
        };
        let phase = self.position.rem_euclid(1.0) as f32;
        let level = settings.wave.at(phase, &settings.drawn).unwrap_or_else(|| {
            let round = 0.5 - 0.5 * (PI * phase).cos();
            let later = if settings.wave == LfoWave::Drift { round } else { 0.0 };
            lerp(self.random(0), self.random(1), later)
        });
        self.glide.set(level);
        self.glide.advance(count)
    }

    /// The level of a later cycle. It depends on nothing but the cycle, so the same place in a
    /// song always sounds the same.
    fn random(&self, later: i64) -> f32 {
        let cycle = self.position.floor() as i64 + later;
        // SplitMix64, which scatters neighbouring numbers.
        let mut bits = (cycle as u64).wrapping_add(self.seed).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        bits = (bits ^ (bits >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        bits = (bits ^ (bits >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        bits ^= bits >> 31;
        bits as f32 / u64::MAX as f32 * 2.0 - 1.0
    }
}

/// The peaks looked back over reach across half a wave of the lowest note, or the level would
/// wobble along with it and distort what it moves.
const PEAK_SECONDS: f32 = 0.005;
const PEAKS: usize = 4;

/// How loud the playing is.
pub(super) struct Follower {
    sample_rate: f32,
    chunk: usize,
    left: usize,
    /// The highest level in each of the last chunks, the one being heard first.
    peaks: [f32; PEAKS],
    level: f32,
}

impl Follower {
    pub fn new(sample_rate: f32) -> Self {
        let chunk = (PEAK_SECONDS * sample_rate) as usize;
        Self { sample_rate, chunk, left: chunk, peaks: [0.0; PEAKS], level: 0.0 }
    }

    pub fn advance(&mut self, settings: &FollowerSettings, input: &[f32]) -> f32 {
        let attack = keep(self.sample_rate, settings.attack_ms);
        let release = keep(self.sample_rate, settings.release_ms);
        for sample in input {
            if self.left == 0 {
                self.left = self.chunk;
                self.peaks.rotate_right(1);
                self.peaks[0] = 0.0;
            }
            self.left -= 1;
            self.peaks[0] = self.peaks[0].max(sample.abs());
            let peak = self.peaks.iter().fold(0.0f32, |most, peak| most.max(*peak));
            let keep = if peak > self.level { attack } else { release };
            self.level = peak + (self.level - peak) * keep;
        }
        (self.level * 100f32.powf(settings.sensitivity)).min(1.0)
    }

    pub fn reset(&mut self) {
        self.peaks = [0.0; PEAKS];
        self.level = 0.0;
    }
}

/// Rises and falls once for every note.
struct NoteEnvelope {
    sample_rate: f32,
    onsets: Onsets,
    rising: bool,
    value: f32,
}

impl NoteEnvelope {
    fn new(sample_rate: f32) -> Self {
        Self { sample_rate, onsets: Onsets::new(sample_rate), rising: false, value: 0.0 }
    }

    fn advance(&mut self, settings: &NoteSettings, input: &[f32]) -> f32 {
        let threshold = db_to_gain(settings.threshold_db);
        let rise = 1000.0 / (settings.attack_ms * self.sample_rate);
        // Down to a twentieth by the end of the decay.
        let fall = keep(self.sample_rate, settings.decay_ms / 3.0);
        for sample in input {
            self.rising |= self.onsets.hear(sample.abs(), threshold);
            if self.rising {
                self.value = (self.value + rise).min(1.0);
                self.rising = self.value < 1.0;
            } else {
                self.value *= fall;
            }
        }
        self.value
    }

    fn reset(&mut self) {
        self.onsets.reset();
        self.rising = false;
        self.value = 0.0;
    }
}

/// The pitch source is at 0 here, a guitar's low E an octave down, and at 1 five octaves up, at
/// the highest E.
const LOWEST_NOTE_HZ: f32 = 41.2;
const PITCH_OCTAVES: f32 = 5.0;

/// How high the note played is, held until the next.
struct Pitch {
    sample_rate: f32,
    tracker: Tracker,
    note: f32,
    glide: Smooth,
}

impl Pitch {
    fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            tracker: Tracker::new(sample_rate),
            note: 0.0,
            glide: Smooth::new(sample_rate, 10.0),
        }
    }

    fn advance(&mut self, input: &[f32]) -> f32 {
        for sample in input {
            self.tracker.push(*sample);
        }
        if let Some(period) = self.tracker.period() {
            let octaves = (self.sample_rate / period / LOWEST_NOTE_HZ).log2();
            self.note = (octaves / PITCH_OCTAVES).clamp(0.0, 1.0);
        }
        self.glide.set(self.note);
        self.glide.advance(input.len())
    }

    fn reset(&mut self) {
        self.tracker.reset();
        self.note = 0.0;
        self.glide.reset();
    }
}

/// How much of a layer its triggers let through, from 0 to 1.
pub fn layer_presence(settings: &SourceSettings, values: &Values) -> f32 {
    let first = Source::Trigger1 as usize;
    presence(&settings.triggers, std::array::from_fn(|index| values[first + index]))
}

/// One layer's sources. Those that move nothing stand still and cost nothing.
pub struct Sources {
    sample_rate: f32,
    used: [bool; Source::ALL.len()],
    /// Nothing happened since the last reset. Layers that are off are reset for every block.
    is_reset: bool,
    /// Where the song is at the start of the next block, in beats, if it plays.
    song: Option<f64>,
    lfos: [Lfo; 2],
    follower: Follower,
    note: NoteEnvelope,
    pitch: Pitch,
    macros: [Smooth; MACROS],
    triggers: Triggers,
    /// Where they were at the end of the last block.
    now: Values,
}

impl Sources {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            used: [false; Source::ALL.len()],
            is_reset: true,
            song: None,
            lfos: [Lfo::new(sample_rate, 1), Lfo::new(sample_rate, 1 << 32)],
            follower: Follower::new(sample_rate),
            note: NoteEnvelope::new(sample_rate),
            pitch: Pitch::new(sample_rate),
            macros: std::array::from_fn(|_| Smooth::new(sample_rate, 10.0)),
            triggers: Triggers::new(sample_rate),
            now: [0.0; Source::ALL.len()],
        }
    }

    pub fn run_only(&mut self, is_used: impl Fn(Source) -> bool) {
        self.used = Source::ALL.map(is_used);
    }

    pub fn align(&mut self, beats: f64) {
        self.song = Some(beats);
    }

    /// Moves on by a block of input, in mono, and returns where the sources are at its end.
    /// Those that are `watched` run even if they move nothing.
    pub fn advance(
        &mut self,
        settings: &SourceSettings,
        macros: &[f32; MACROS],
        input: &[f32],
        tempo: f32,
        watched: bool,
    ) -> Values {
        self.is_reset = false;
        let count = input.len();
        let seconds = count as f64 / f64::from(self.sample_rate);
        let song = self.song.take();
        let mut values = [0.0; Source::ALL.len()];
        for ((source, value), used) in Source::ALL.into_iter().zip(&mut values).zip(self.used) {
            if !(used || watched) {
                continue;
            }
            *value = match source {
                Source::Lfo1 => {
                    self.lfos[0].advance(&settings.lfos[0], song, tempo, seconds, count)
                }
                Source::Lfo2 => {
                    self.lfos[1].advance(&settings.lfos[1], song, tempo, seconds, count)
                }
                Source::Envelope => self.follower.advance(&settings.follower, input),
                Source::Note => self.note.advance(&settings.note, input),
                Source::Pitch => self.pitch.advance(input),
                // They all listen together, below.
                Source::Trigger1 | Source::Trigger2 | Source::Trigger3 => 0.0,
                _ => {
                    let index = source as usize - Source::Macro1 as usize;
                    self.macros[index].set(macros[index]);
                    self.macros[index].advance(count)
                }
            };
        }
        let first = Source::Trigger1 as usize;
        let used = std::array::from_fn(|index| {
            let on_layer = settings.triggers[index].layer != OnLayer::Nothing;
            watched || on_layer || self.used[first + index]
        });
        if used.contains(&true) {
            let threshold = settings.note.threshold_db;
            let on = self.triggers.advance(&settings.triggers, used, threshold, input, song, tempo);
            values[first..].copy_from_slice(&on);
        }
        self.now = values;
        values
    }

    pub fn now(&self) -> Values {
        self.now
    }

    pub fn sights(&self, settings: &SourceSettings) -> [Sight; TRIGGERS] {
        self.triggers.sights(&settings.triggers)
    }

    pub fn reset(&mut self) {
        self.song = None;
        if std::mem::replace(&mut self.is_reset, true) {
            return;
        }
        self.now = [0.0; Source::ALL.len()];
        for lfo in &mut self.lfos {
            lfo.position = 0.0;
            lfo.glide.reset();
        }
        self.follower.reset();
        self.note.reset();
        self.pitch.reset();
        self.triggers.reset();
        for glide in &mut self.macros {
            glide.reset();
        }
    }
}
