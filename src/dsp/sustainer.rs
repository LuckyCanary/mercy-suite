use std::f32::consts::{PI, TAU};

use super::fft::{Complex, Fft};
use super::pitch::tracker::Tracker;
use super::slot::Effect;
use super::smooth::Smooth;
use super::{Frame, db_to_gain, keep};

/// At full Sustain a note is held until it has died away by this much.
const MOST_SUSTAIN_DB: f32 = 48.0;
/// A note that dies away this much (12 dB) past its Sustain's range is let go gently, as one that
/// fades under the floor is; held on, the last of the note and the hiss under it would be raised
/// by the whole range for good, and a bloom would ring on by itself.
const LET_GO: f32 = 0.25;
/// Quieter than this (-80 dB) is noise, which is never raised. A note that fades this far is let
/// go gently over `FADE_MS`, since it hasn't been muted, only played quietly.
const FLOOR: f32 = 1e-4;
const FADE_MS: f32 = 400.0;
/// A note that falls by this much (12 dB) within `MUTE_SECONDS` has been muted, not left to ring.
/// A ringing string loses at most a few dB in that time.
const MUTE_DROP: f32 = 0.25;
/// The level is the loudest peak in the last `LEVEL_CHUNKS` chunks of this length: steady through
/// the waves of the lowest notes, yet quick to fall when a string is damped.
const CHUNK_SECONDS: f32 = 0.005;
const LEVEL_CHUNKS: usize = 4;
/// A mute is a fall within this many chunks (30 ms).
const MUTE_CHUNKS: usize = 6;
/// How long a held note rings as played before it starts to bloom.
const BLOOM_DELAY_SECONDS: f32 = 0.3;
/// A pitch change this large (in semitones) is a new note.
const NEW_NOTE_SEMITONES: f32 = 0.7;
/// The size of the frozen sound's spectrum, about 85 ms at 48 kHz: long enough to hold a chord's
/// notes apart.
const FREEZE_SECONDS: f32 = 0.085;
/// How quickly the frozen pad comes in and goes.
const FREEZE_FADE_MS: f32 = 150.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Harmonic {
    Octave,
    /// An octave and a fifth up, where guitar feedback often settles.
    Twelfth,
    TwoOctaves,
}

impl Harmonic {
    fn ratio(self) -> f32 {
        match self {
            Self::Octave => 2.0,
            Self::Twelfth => 3.0,
            Self::TwoOctaves => 4.0,
        }
    }
}

#[derive(Clone)]
pub struct SustainerSettings {
    /// How much of a note's decay is held back, from 0 to 1.
    pub sustain: f32,
    /// How far a held note turns into its feedback harmonic, from 0 to 1.
    pub bloom: f32,
    pub harmonic: Harmonic,
    pub bloom_seconds: f32,
    /// Holds what is playing now as an endless pad.
    pub freeze: bool,
    pub freeze_level: f32,
}

/// Holds notes at the level they were picked until they are muted, lets a held note bloom into
/// feedback the way an amp at volume does, and freezes a chord into a pad to play over.
pub struct Sustainer {
    sample_rate: f32,
    level: f32,
    chunk: usize,
    chunk_left: usize,
    chunk_peak: f32,
    /// The latest chunk peaks, newest at `newest`.
    peaks: [f32; LEVEL_CHUNKS],
    /// The level at the end of each recent chunk, newest at `newest`.
    levels: [f32; MUTE_CHUNKS],
    newest: usize,
    /// The loudest the note has been since it was picked.
    peak: f32,
    muted: bool,
    /// Falls almost at once at a new pick, so it is never raised by the gain the last note had
    /// reached; falls more gently at a mute, and rises slowly as a note dies away.
    gain: f32,
    gain_rise: f32,
    pick_fall: f32,
    mute_fall: f32,
    fade_fall: f32,
    /// Let go because the note faded under the floor, not because it was muted.
    faded: bool,

    tracker: Tracker,
    pitch: Option<f32>,
    /// Seconds the same note has been held.
    held: f32,
    bloom: f32,
    bloom_phase: f32,

    fft: Fft,
    /// The last frame and hop of input, in mono, oldest first from `write`.
    recent: Vec<f32>,
    write: usize,
    /// The frozen spectrum: each bin's magnitude, phase, and turn per hop.
    frozen: Vec<f32>,
    phases: Vec<f32>,
    turns: Vec<f32>,
    spectrum: Vec<Complex>,
    window: Vec<f32>,
    /// Overlapping frames of the pad, added up, read from `read`.
    pad: Vec<f32>,
    read: usize,
    until_frame: usize,
    was_frozen: bool,
    freeze_fade: Smooth,
}

impl Sustainer {
    pub fn new(sample_rate: f32) -> Self {
        let size = (FREEZE_SECONDS * sample_rate).log2().round().exp2() as usize;
        let window = (0..size).map(|i| 0.5 - 0.5 * (TAU * i as f32 / size as f32).cos()).collect();
        Self {
            sample_rate,
            level: 0.0,
            chunk: (CHUNK_SECONDS * sample_rate) as usize,
            chunk_left: 0,
            chunk_peak: 0.0,
            peaks: [0.0; LEVEL_CHUNKS],
            levels: [0.0; MUTE_CHUNKS],
            newest: 0,
            peak: 0.0,
            muted: true,
            gain: 1.0,
            gain_rise: keep(sample_rate, 20.0),
            pick_fall: keep(sample_rate, 0.5),
            mute_fall: keep(sample_rate, 10.0),
            fade_fall: keep(sample_rate, FADE_MS),
            faded: false,
            tracker: Tracker::new(sample_rate),
            pitch: None,
            held: 0.0,
            bloom: 0.0,
            bloom_phase: 0.0,
            fft: Fft::new(size),
            recent: vec![0.0; size + size / 4],
            write: 0,
            frozen: vec![0.0; size / 2 + 1],
            phases: vec![0.0; size / 2 + 1],
            turns: vec![0.0; size / 2 + 1],
            spectrum: vec![Complex::ZERO; size],
            window,
            pad: vec![0.0; size],
            read: 0,
            until_frame: 0,
            was_frozen: false,
            freeze_fade: Smooth::new(sample_rate, FREEZE_FADE_MS),
        }
    }

    /// Fills `spectrum` with the frame of recent input that starts `start` samples in.
    fn analyse(&mut self, start: usize) {
        let length = self.recent.len();
        for (i, bin) in self.spectrum.iter_mut().enumerate() {
            let sample = self.recent[(self.write + start + i) % length];
            *bin = Complex::new(sample * self.window[i], 0.0);
        }
        self.fft.forward(&mut self.spectrum);
    }

    /// Keeps the magnitudes of the latest frame of input, and how far each bin's phase turns in
    /// a hop, measured against the frame a hop before. That is each bin's true frequency, so the
    /// pad holds every note steady instead of beating between bins.
    fn capture(&mut self) {
        let size = self.spectrum.len();
        let hop = self.recent.len() - size;
        self.analyse(0);
        for (turn, bin) in self.turns.iter_mut().zip(&self.spectrum) {
            *turn = bin.arg();
        }
        self.analyse(hop);
        for k in 0..self.frozen.len() {
            let bin = self.spectrum[k];
            let expected = TAU * k as f32 * hop as f32 / size as f32;
            let off = bin.arg() - self.turns[k] - expected;
            self.turns[k] = expected + (off + PI).rem_euclid(TAU) - PI;
            self.frozen[k] = bin.norm();
            self.phases[k] = bin.arg();
        }
    }

    /// Adds the pad's next frame: the frozen magnitudes, each phase a hop further on.
    fn add_frame(&mut self) {
        let size = self.spectrum.len();
        let half = size / 2;
        for k in 0..=half {
            self.phases[k] = (self.phases[k] + self.turns[k]).rem_euclid(TAU);
        }
        self.spectrum[0] = Complex::new(self.frozen[0], 0.0);
        self.spectrum[half] = Complex::new(self.frozen[half], 0.0);
        for k in 1..half {
            let bin = Complex::from_angle(self.phases[k]).scale(self.frozen[k]);
            self.spectrum[k] = bin;
            self.spectrum[size - k] = bin.conj();
        }
        self.fft.inverse(&mut self.spectrum);
        // Hann on the way in and out, four frames overlapping, sums to 1.5.
        let scale = 1.0 / (size as f32 * 1.5);
        for i in 0..size {
            let at = (self.read + i) % size;
            self.pad[at] += self.spectrum[i].re * self.window[i] * scale;
        }
    }
}

impl Effect for Sustainer {
    type Settings = SustainerSettings;

    fn process(&mut self, settings: &SustainerSettings, frames: &mut [Frame]) {
        let most_gain = db_to_gain(MOST_SUSTAIN_DB * settings.sustain);
        let bloom_rise = 1.0 / (settings.bloom_seconds * self.sample_rate);
        let bloom_fall = 1.0 / (0.05 * self.sample_rate);
        let ratio = settings.harmonic.ratio();
        let hop = self.spectrum.len() / 4;

        if settings.freeze && !self.was_frozen {
            self.capture();
        }
        self.was_frozen = settings.freeze;
        self.freeze_fade.set(if settings.freeze { settings.freeze_level } else { 0.0 });

        for frame in frames.iter_mut() {
            let mono = 0.5 * (frame[0] + frame[1]);
            self.chunk_peak = self.chunk_peak.max(mono.abs());
            // The level rises at once and is otherwise worked out once a chunk.
            self.level = self.level.max(self.chunk_peak);
            if self.chunk_left == 0 {
                self.chunk_left = self.chunk;
                self.newest = (self.newest + 1) % MUTE_CHUNKS;
                self.peaks[self.newest % LEVEL_CHUNKS] = self.chunk_peak;
                self.chunk_peak = 0.0;
                self.level = self.peaks.iter().fold(0.0, |most, peak| most.max(*peak));
                // The oldest level kept, from 30 ms ago.
                let before = self.levels[(self.newest + 1) % MUTE_CHUNKS];
                self.levels[self.newest] = self.level;

                // A new pick: the level jumps past what the note had fallen to.
                if self.level > FLOOR && self.level > 2.0 * before {
                    self.peak = self.level;
                    self.muted = false;
                    self.faded = false;
                }
                if self.level < MUTE_DROP * before {
                    self.muted = true;
                    self.faded = false;
                } else if !self.muted
                    && (self.level < FLOOR || self.level * most_gain < LET_GO * self.peak)
                {
                    self.muted = true;
                    self.faded = true;
                }
            }
            self.chunk_left -= 1;
            self.peak = self.peak.max(self.level);
            let wanted = if self.muted {
                1.0
            } else {
                (self.peak / self.level.max(FLOOR)).clamp(1.0, most_gain)
            };
            let keep = match (wanted < self.gain, self.muted) {
                (false, _) => self.gain_rise,
                (true, false) => self.pick_fall,
                (true, true) if self.faded => self.fade_fall,
                (true, true) => self.mute_fall,
            };
            self.gain = wanted + keep * (self.gain - wanted);
            let gain = self.gain;

            self.tracker.push(mono);
            match self.tracker.period() {
                Some(period) if !self.muted => {
                    let pitch = (self.sample_rate / period).log2();
                    if self.pitch.is_none_or(|old| 12.0 * (pitch - old).abs() > NEW_NOTE_SEMITONES)
                    {
                        self.held = 0.0;
                    }
                    self.pitch = Some(pitch);
                }
                _ if self.muted => self.pitch = None,
                _ => {}
            }
            self.held += 1.0 / self.sample_rate;
            let blooming = self.pitch.is_some() && self.held > BLOOM_DELAY_SECONDS;
            self.bloom = if blooming {
                (self.bloom + bloom_rise).min(1.0)
            } else {
                (self.bloom - bloom_fall).max(0.0)
            };
            // Eased in and out, as feedback swells.
            let amount = settings.bloom * self.bloom * self.bloom * (3.0 - 2.0 * self.bloom);
            let feedback = match self.pitch {
                Some(pitch) if amount > 0.0 => {
                    let hz = (ratio * pitch.exp2()).min(0.45 * self.sample_rate);
                    self.bloom_phase = (self.bloom_phase + hz / self.sample_rate).fract();
                    // As loud as the held note, which it takes over from.
                    (self.bloom_phase * TAU).sin() * self.peak * std::f32::consts::SQRT_2 * 0.7
                }
                _ => 0.0,
            };

            self.recent[self.write] = mono;
            self.write = (self.write + 1) % self.recent.len();
            let fade = self.freeze_fade.next();
            let mut pad = 0.0;
            if fade > 0.0 || settings.freeze {
                if self.until_frame == 0 {
                    self.add_frame();
                    self.until_frame = hop;
                }
                self.until_frame -= 1;
                pad = self.pad[self.read] * fade;
            }
            self.pad[self.read] = 0.0;
            self.read = (self.read + 1) % self.pad.len();

            for sample in frame.iter_mut() {
                *sample = *sample * gain * (1.0 - 0.7 * amount) + feedback * amount + pad;
            }
        }
    }

    fn reset(&mut self) {
        self.level = 0.0;
        self.peak = 0.0;
        self.chunk_left = 0;
        self.chunk_peak = 0.0;
        self.peaks = [0.0; LEVEL_CHUNKS];
        self.levels = [0.0; MUTE_CHUNKS];
        self.muted = true;
        self.gain = 1.0;
        self.tracker.reset();
        self.pitch = None;
        self.bloom = 0.0;
        self.pad.fill(0.0);
        self.until_frame = 0;
        self.was_frozen = false;
        self.freeze_fade.reset();
    }
}
