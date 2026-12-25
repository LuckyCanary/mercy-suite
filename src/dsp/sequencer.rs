use super::Frame;
use super::pitch::{
    OctaveSettings, PitchKind, PitchSettings, PitchShifter, Shifting, VOICES, Voice,
};
use super::slot::Effect;
use super::tremolo::STEPS;

/// Semitones from the played note, one per step, of which the first `count` repeat.
#[derive(Clone, Copy)]
pub struct Steps {
    pub semitones: [i8; STEPS],
    pub count: usize,
}

impl Steps {
    pub fn new(steps: &[i8]) -> Self {
        let mut semitones = [0; STEPS];
        semitones[..steps.len()].copy_from_slice(steps);
        Self { semitones, count: steps.len() }
    }
}

#[derive(Clone)]
pub struct SequencerSettings {
    /// Steps per second.
    pub rate_hz: f32,
    pub steps: Steps,
    /// How much of each step the pitch takes to slide to the next, from 0 to 1.
    pub glide: f32,
    pub mix: f32,
}

/// Steps the pitch of what's played through a pattern in time with the song, so a held note
/// becomes an arpeggio or a trill.
pub struct Sequencer {
    sample_rate: f32,
    /// Where in the whole pattern it is, from 0 to 1.
    phase: f32,
    /// The pitch being played, sliding towards the step's when there's glide.
    semitones: f32,
    /// Single notes only, which it shifts with no delay.
    shifter: PitchShifter,
}

impl Sequencer {
    pub fn new(sample_rate: f32) -> Self {
        Self { sample_rate, phase: 0.0, semitones: 0.0, shifter: PitchShifter::new(sample_rate) }
    }
}

impl Effect for Sequencer {
    type Settings = SequencerSettings;
    const EVEN_POWER: bool = true;

    fn mix(settings: &mut SequencerSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &SequencerSettings, frames: &mut [Frame]) {
        let Steps { semitones, count: steps } = settings.steps;
        let count = steps as f32;
        let position = self.phase * count;
        let target = f32::from(semitones[(position as usize).min(steps - 1)]);
        // Thirds of the glide time, so the slide has all but arrived when the glide is over.
        let glide_samples = settings.glide * self.sample_rate / settings.rate_hz / 3.0;
        let keep =
            if glide_samples < 1.0 { 0.0 } else { (-(frames.len() as f32) / glide_samples).exp() };
        self.semitones = target + keep * (self.semitones - target);

        let mut voices = [Voice::OUT; VOICES];
        voices[0] = Voice { semitones: self.semitones, level: 1.0, pan: 0.0 };
        let (kind, octaves) = (PitchKind::Shift, OctaveSettings::default());
        let pitch = PitchSettings {
            kind,
            octaves,
            shifting: Shifting::Mono,
            voices,
            scale: None,
            loose: 0.0,
            mix: settings.mix,
        };
        self.shifter.process(&pitch, frames);

        let advance = settings.rate_hz / count / self.sample_rate;
        self.phase = (self.phase + advance * frames.len() as f32).fract();
    }

    fn reset(&mut self) {
        self.shifter.reset();
        self.semitones = 0.0;
    }

    fn align(&mut self, phase: f32) {
        self.phase = phase;
    }
}
