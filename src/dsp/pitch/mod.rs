mod autotune;
mod divider;
mod mono;
mod octaves;
mod poly;
mod skirts;
pub(super) mod tracker;
mod whole;

use std::f32::consts::{FRAC_PI_4, SQRT_2, TAU};

use super::delay_line::DelayLine;
use super::slot::{Effect, Fader};
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::{Frame, mix_gains};
pub use autotune::{Autotune, AutotuneSettings};
use divider::Divider;
use mono::Splicer;
use octaves::Octaves;
use poly::PhaseVocoder;
use tracker::Tracker;
pub use whole::sung_pitch;

/// The shifted copies played together, for harmonies and organ stops.
pub const VOICES: usize = 3;
/// Two octaves up.
const HIGHEST_RATIO: f32 = 4.0;
/// How far behind the guitar each voice comes when it is as loose as it gets, and how far it is
/// off, in semitones. All differ, or they would sound like one player again.
const LATE_SECONDS: [f32; VOICES] = [0.018, 0.031, 0.024];
const LATEST_SECONDS: f32 = 0.032;
const OFF_SEMITONES: [f32; VOICES] = [0.05, -0.07, 0.09];
/// Each voice also drifts in pitch by two slow waves that never line up, up to this far.
const DRIFT_SEMITONES: f32 = 0.09;
const DRIFT_HZ: [[f32; 2]; VOICES] = [[0.31, 0.83], [0.43, 0.71], [0.37, 0.97]];

#[derive(Clone, Copy)]
pub struct Voice {
    pub semitones: f32,
    /// 0 leaves the voice out.
    pub level: f32,
    /// From -1 on the left to 1 on the right.
    pub pan: f32,
}

impl Voice {
    #[cfg(test)]
    pub const OUT: Self = Self { semitones: 0.0, level: 0.0, pan: 0.0 };

    /// The level on either side. The loudness stays even from side to side.
    fn levels(self) -> Frame {
        if self.pan == 0.0 {
            return [self.level; 2];
        }
        let angle = (self.pan + 1.0) * FRAC_PI_4;
        [angle.cos(), angle.sin()].map(|side| self.level * SQRT_2 * side)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum PitchKind {
    /// Copies at any interval, by `shifting`, `voices`, `scale` and `mix`.
    Shift,
    /// The octaves below chords as well as single notes, by `octaves`.
    Octaves,
    /// The octaves below single notes, as analog pedals make them, by `octaves`.
    Analog,
}

/// How copies at any interval are made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shifting {
    /// Single notes, with no delay.
    Mono,
    /// Chords as well, a frame of sound late.
    Poly,
    /// Chords as well, a quarter of a frame late.
    Fast,
}

/// The levels go from 0 to 1.
#[derive(Clone, Default)]
pub struct OctaveSettings {
    /// The octave below.
    pub first: f32,
    /// Two octaves below.
    pub second: f32,
    pub dry: f32,
    /// Rounds off the octaves below.
    pub tone_hz: f32,
}

#[derive(Clone)]
pub struct PitchSettings {
    pub kind: PitchKind,
    pub octaves: OctaveSettings,
    pub shifting: Shifting,
    pub voices: [Voice; VOICES],
    /// Keeps the voices in a key: each interval is moved by a semitone where the note it lands
    /// on is outside the scale, as a player harmonising in that key would.
    pub scale: Option<Scale>,
    /// From 0, where the voices follow the guitar exactly, to 1, where each comes late and drifts
    /// a little out of tune like a player of its own.
    pub loose: f32,
    pub mix: f32,
}

#[derive(Clone, Copy)]
pub struct Scale {
    /// The key note, in semitones above C.
    pub key: u8,
    /// Which of the twelve notes above the key are in the scale, the key itself in bit 0.
    pub notes: u16,
}

impl Scale {
    fn has(self, note: i32) -> bool {
        self.notes & (1 << (note - i32::from(self.key)).rem_euclid(12)) != 0
    }

    /// The interval nearest to `semitones` that lands in the scale from `played`. A third stays
    /// a third, major or minor, and a fifth may narrow to the scale's flattened one.
    fn fit(self, played: i32, semitones: i32) -> i32 {
        if self.has(played + semitones) {
            return semitones;
        }
        let octaves = semitones.div_euclid(12) * 12;
        // The other size of the same interval: a minor for a major second, third, sixth or
        // seventh and the other way round, a sharpened fourth, a flattened fifth.
        let other = match semitones.rem_euclid(12) {
            1 => 2,
            2 => 1,
            3 => 4,
            4 => 3,
            5 => 6,
            6 => 7,
            7 => 6,
            8 => 9,
            9 => 8,
            10 => 11,
            11 => 10,
            _ => return semitones,
        };
        if self.has(played + octaves + other) {
            return octaves + other;
        }
        // Scales with wider gaps: the nearest note in them, the lower first.
        for step in [-1, 1, -2, 2] {
            if self.has(played + semitones + step) {
                return semitones + step;
            }
        }
        semitones
    }
}

/// What plays, by its place in [`PitchShifter::modes`].
const MONO: usize = 0;
const POLY: usize = 1;
const FAST: usize = 2;
const OCTAVES: usize = 3;
const ANALOG: usize = 4;
const MODES: usize = 5;

/// Plays up to three shifted copies of the sound beside the original, or the octaves below it. Mono follows
/// single notes with no delay; Poly and Fast also shift chords, and delay the plugin.
pub struct PitchShifter {
    ratios: [Smooth; VOICES],
    levels: [[Smooth; 2]; VOICES],
    loose: Smooth,
    drift: [[f32; 2]; VOICES],
    mix: Smooth,
    /// How much of each is heard, so a change fades instead of clicking.
    modes: [Fader; MODES],
    /// Whether each still holds sound from before it was last left, which it must forget.
    stale: [bool; MODES],
    splicer: Splicer,
    vocoder: PhaseVocoder,
    fast: PhaseVocoder,
    /// The original sound, delayed as much as the voices of Poly or Fast.
    dry: [DelayLine; 2],
    octaves: Octaves,
    divider: Divider,
    /// Of one down, two down and the original.
    octave_levels: [Smooth; 3],
    tone: Glide,
    /// For the octaves below, of Octaves and of Analog.
    tone_filters: [[Svf; 2]; 2],
    /// Finds the note played, for keeping the voices in a key.
    tracker: Tracker,
    sample_rate: f32,
    /// The last note heard, as a MIDI note number.
    played: Option<i32>,
}

impl PitchShifter {
    pub fn new(sample_rate: f32) -> Self {
        let vocoder = PhaseVocoder::new(sample_rate);
        Self {
            ratios: std::array::from_fn(|_| Smooth::new(sample_rate, 20.0)),
            levels: std::array::from_fn(|_| {
                std::array::from_fn(|_| Smooth::new(sample_rate, 20.0))
            }),
            // The voices bend while it moves, so it takes its time.
            loose: Smooth::new(sample_rate, 150.0),
            drift: Default::default(),
            mix: Smooth::new(sample_rate, 20.0),
            modes: std::array::from_fn(|_| Fader::new(sample_rate)),
            stale: [false; MODES],
            splicer: Splicer::new(sample_rate, Tracker::new(sample_rate)),
            dry: std::array::from_fn(|_| DelayLine::new(vocoder.latency())),
            vocoder,
            fast: PhaseVocoder::fast(sample_rate),
            octaves: Octaves::new(sample_rate),
            divider: Divider::new(sample_rate),
            octave_levels: std::array::from_fn(|_| Smooth::new(sample_rate, 20.0)),
            tone: Glide::default(),
            tone_filters: Default::default(),
            tracker: Tracker::new(sample_rate),
            sample_rate,
            played: None,
        }
    }

    /// Makes what is about to be heard forget the sound from before it was last left. Returns which
    /// of them are heard.
    fn wake(&mut self) -> [bool; MODES] {
        let heard = self.modes.each_ref().map(|mode| !mode.is_off());
        if self.stale[POLY] && self.stale[FAST] && (heard[POLY] || heard[FAST]) {
            self.dry.iter_mut().for_each(DelayLine::clear);
        }
        for mode in 0..heard.len() {
            if heard[mode] && self.stale[mode] {
                match mode {
                    MONO => self.splicer.reset(),
                    POLY => self.vocoder.reset(),
                    FAST => self.fast.reset(),
                    OCTAVES => self.octaves.reset(),
                    _ => self.divider.reset(),
                }
                if let Some(filters) = mode.checked_sub(OCTAVES) {
                    self.tone_filters[filters] = Default::default();
                }
            }
            self.stale[mode] = !heard[mode];
        }
        heard
    }
}

impl Effect for PitchShifter {
    type Settings = PitchSettings;
    const REPEATS: bool = true;
    const EVEN_POWER: bool = true;

    fn mix(settings: &mut PitchSettings) -> Option<&mut f32> {
        // The octaves have levels of their own.
        (settings.kind == PitchKind::Shift).then_some(&mut settings.mix)
    }

    fn process(&mut self, settings: &PitchSettings, frames: &mut [Frame]) {
        if settings.scale.is_some() {
            for frame in frames.iter() {
                self.tracker.push(0.5 * (frame[0] + frame[1]));
            }
            // Chords and silence have no note; the voices stay on the last one.
            if let Some(period) = self.tracker.period() {
                let note = 69.0 + 12.0 * (self.sample_rate / period / 440.0).log2();
                self.played = Some(note.round() as i32);
            }
        }
        let seconds = frames.len() as f32 / self.sample_rate;
        for (index, voice) in settings.voices.into_iter().enumerate() {
            let semitones = match (settings.scale, self.played) {
                (Some(scale), Some(played)) => {
                    let whole = voice.semitones.round();
                    let fine = voice.semitones - whole;
                    scale.fit(played, whole as i32) as f32 + fine
                }
                _ => voice.semitones,
            };
            let mut wave = 0.0;
            for (phase, hz) in self.drift[index].iter_mut().zip(DRIFT_HZ[index]) {
                *phase = (*phase + hz * seconds).fract();
                wave += 0.5 * (*phase * TAU).sin();
            }
            let off = settings.loose * (OFF_SEMITONES[index] + DRIFT_SEMITONES * wave);
            self.ratios[index].set(((semitones + off) / 12.0).exp2().min(HIGHEST_RATIO));
            for (level, target) in self.levels[index].iter_mut().zip(voice.levels()) {
                level.set(target);
            }
        }
        self.loose.set(settings.loose);
        self.mix.set(settings.mix);
        let playing = match settings.kind {
            PitchKind::Shift => match settings.shifting {
                Shifting::Mono => MONO,
                Shifting::Poly => POLY,
                Shifting::Fast => FAST,
            },
            PitchKind::Octaves => OCTAVES,
            PitchKind::Analog => ANALOG,
        };
        for (index, mode) in self.modes.iter_mut().enumerate() {
            mode.set(index == playing);
        }
        let heard = self.wake();
        let OctaveSettings { first, second, dry, tone_hz } = settings.octaves;
        for (level, target) in self.octave_levels.iter_mut().zip([first, second, dry]) {
            level.set(target);
        }
        if heard[OCTAVES] || heard[ANALOG] {
            let tone = Coefficients::low_pass(self.sample_rate, tone_hz, BUTTERWORTH_Q);
            self.tone.aim(tone, frames.len());
        } else {
            self.tone.reset();
        }
        if heard[OCTAVES] {
            self.octaves.tidy();
        }
        if heard[ANALOG] {
            self.divider.listen(frames);
        }

        for frame in frames {
            let ratios = self.ratios.each_mut().map(Smooth::next);
            let levels = self.levels.each_mut().map(|sides| sides.each_mut().map(Smooth::next));
            let loose = self.loose.next() * self.sample_rate;
            let late = LATE_SECONDS.map(|seconds| seconds * loose);
            let (dry, wet) = mix_gains(self.mix.next());
            let shares = self.modes.each_mut().map(Fader::next);
            let input = *frame;
            *frame = [0.0; 2];
            let mut add = |mode: usize, sound: Frame| {
                for (sample, sound) in frame.iter_mut().zip(sound) {
                    *sample += shares[mode] * sound;
                }
            };

            if heard[MONO] {
                let shifted = self.splicer.process(ratios, levels, late, input);
                add(MONO, std::array::from_fn(|side| dry * input[side] + wet * shifted[side]));
            }
            if heard[POLY] || heard[FAST] {
                for (line, sample) in self.dry.iter_mut().zip(input) {
                    line.push(sample);
                }
            }
            for (mode, vocoder) in [(POLY, &mut self.vocoder), (FAST, &mut self.fast)] {
                if heard[mode] {
                    let shifted = vocoder.process(ratios, levels, late, input);
                    let dries = self.dry.each_ref().map(|line| line.read(vocoder.latency()));
                    add(mode, std::array::from_fn(|side| dry * dries[side] + wet * shifted[side]));
                }
            }
            if heard[OCTAVES] || heard[ANALOG] {
                let mono = 0.5 * (input[0] + input[1]);
                let [first, second, dry] = self.octave_levels.each_mut().map(Smooth::next);
                let tone = self.tone.next();
                let mut round = |filters: usize, below: f32| {
                    let filters = &mut self.tone_filters[filters];
                    filters.iter_mut().fold(below, |sound, filter| filter.process(&tone, sound))
                };
                if heard[OCTAVES] {
                    let octaves = self.octaves.process(mono);
                    let below = round(0, first * octaves[0] + second * octaves[1]);
                    add(OCTAVES, input.map(|sample| dry * sample + below));
                }
                if heard[ANALOG] {
                    let octaves = self.divider.process(mono);
                    let below = round(1, first * octaves[0] + second * octaves[1]);
                    add(ANALOG, input.map(|sample| dry * sample + below));
                }
            }
        }
    }

    fn reset(&mut self) {
        let voices = self.ratios.iter_mut().chain(self.levels.as_flattened_mut());
        for smooth in voices.chain(&mut self.octave_levels).chain([&mut self.mix, &mut self.loose])
        {
            smooth.reset();
        }
        for mode in &mut self.modes {
            mode.reset();
        }
        self.tone.reset();
        self.stale = [true; MODES];
    }

    fn latency(&self, settings: &PitchSettings) -> usize {
        match (settings.kind, settings.shifting) {
            (PitchKind::Shift, Shifting::Poly) => self.vocoder.latency(),
            (PitchKind::Shift, Shifting::Fast) => self.fast.latency(),
            _ => 0,
        }
    }

    fn longest_latency(&self) -> usize {
        self.vocoder.latency()
    }
}
