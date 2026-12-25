use super::super::slot::Effect;
use super::super::smooth::Smooth;
use super::super::{Frame, lerp};
use super::mono::Splicer;
use super::tracker::Tracker;
use super::{Scale, VOICES};

/// How much closer, in semitones, another note must be before a note already held gives way, so
/// that one played between two doesn't flutter.
const HOLD: f32 = 0.15;

#[derive(Clone)]
pub struct AutotuneSettings {
    pub scale: Scale,
    /// How long a note takes to reach its pitch. Slow keeps slides and vibrato, 0 makes steps.
    pub speed_ms: f32,
    /// How far towards it, from 0 to 1.
    pub amount: f32,
    pub mix: f32,
}

/// Moves single notes to the nearest one in a scale, without delaying the plugin. Chords have no
/// pitch to correct and pass as they are.
pub struct Autotune {
    sample_rate: f32,
    splicer: Splicer,
    /// The note it moves to, as a MIDI note number.
    target: Option<i32>,
    /// In semitones.
    correction: f32,
    ratio: Smooth,
    mix: Smooth,
}

impl Autotune {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            splicer: Splicer::new(sample_rate, Tracker::prompt(sample_rate)),
            target: None,
            correction: 0.0,
            ratio: Smooth::new(sample_rate, 2.0),
            mix: Smooth::new(sample_rate, 20.0),
        }
    }

    /// The note of the scale nearest to the one played, given between whole notes.
    fn aim(&mut self, scale: Scale, played: f32) -> Option<f32> {
        let far = |note: i32| (note as f32 - played).abs();
        let middle = played.round() as i32;
        let nearest = (middle - 6..=middle + 6)
            .filter(|note| scale.has(*note))
            .min_by(|a, b| far(*a).total_cmp(&far(*b)))?;
        let held = self.target.filter(|held| scale.has(*held) && far(*held) < far(nearest) + HOLD);
        let target = held.unwrap_or(nearest);
        self.target = Some(target);
        Some(target as f32 - played)
    }
}

impl Effect for Autotune {
    type Settings = AutotuneSettings;
    const REPEATS: bool = true;

    fn mix(settings: &mut AutotuneSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &AutotuneSettings, frames: &mut [Frame]) {
        let played = self
            .splicer
            .period()
            .map(|period| 69.0 + 12.0 * (self.sample_rate / period / 440.0).log2());
        let wanted = match played {
            Some(played) => self.aim(settings.scale, played).unwrap_or(0.0),
            None => {
                self.target = None;
                0.0
            }
        };
        let samples = 0.001 * settings.speed_ms * self.sample_rate;
        let keep = if samples > 1.0 { (-(frames.len() as f32) / samples).exp() } else { 0.0 };
        self.correction = wanted + (self.correction - wanted) * keep;
        self.ratio.set((settings.amount * self.correction / 12.0).exp2());
        self.mix.set(settings.mix);
        let mut levels = [[0.0; 2]; VOICES];
        levels[0] = [1.0; 2];
        for frame in frames {
            let mut ratios = [1.0; VOICES];
            ratios[0] = self.ratio.next();
            let tuned = self.splicer.process(ratios, levels, [0.0; VOICES], *frame);
            let mix = self.mix.next();
            for (sample, tuned) in frame.iter_mut().zip(tuned) {
                *sample = lerp(*sample, tuned, mix);
            }
        }
    }

    fn reset(&mut self) {
        self.splicer.reset();
        self.target = None;
        self.correction = 0.0;
        self.ratio.reset();
        self.mix.reset();
    }
}
