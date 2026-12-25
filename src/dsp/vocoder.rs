use super::layer::Heard;
use super::shaper::Curve;
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Svf};
use super::{BLOCK, Frame, db_to_gain, keep, lerp, mix_gains};

/// Coarse, or twice as many.
const BANDS: usize = 16;
const FINE_BANDS: usize = 2 * BANDS;
const LOWEST_HZ: f32 = 120.0;
const HIGHEST_HZ: f32 = 7_500.0;
/// Each band is two filters in a row, which keeps neighbouring bands apart.
const BAND_Q: f32 = 3.5;
const FINE_BAND_Q: f32 = 7.2;
/// Speech above this is mostly hiss (s, t, f), which a guitar can't play, so noise stands in.
const HISS_HZ: f32 = 5_000.0;
/// A band of the guitar is raised by at most this much (20 dB) to match the voice, so a pick
/// that arrives before its band's level has risen doesn't jump out.
const MOST_GAIN: f32 = 10.0;
/// The guitar's level per band rises this fast, so a pick's click raises it straight away and
/// isn't turned up with the gain the quieter note before it needed.
const GUITAR_ATTACK_MS: f32 = 3.0;
/// And falls this slowly. Neighbouring harmonics in a band beat against each other, and following
/// the beats would shake the gain and smear the notes.
const GUITAR_RELEASE_MS: f32 = 30.0;
/// How quickly the voice gate opens and closes.
const GATE_MS: f32 = 20.0;
/// The voice's level, for the gate, holds this long between the peaks of its waveform.
const VOICE_RELEASE_MS: f32 = 50.0;
/// Guitar quieter than this (-60 dB) counts as silent, so its noise isn't raised.
const QUIETEST: f32 = 1e-3;
/// Brings noise's level, as followed, to the voice's hiss level.
const HISS_GAIN: f32 = 1.5;
/// With full clarity the guitar is clipped this hard, measured from its own level, so quiet notes
/// get as many overtones for the words as loud ones.
const CLIP: f32 = 12.0;
/// The level that goes by holds this long between the peaks of a low note.
const CLIP_RELEASE_MS: f32 = 60.0;
/// Speech is unvoiced (s, t, f, k) once this share of it lies above `UNVOICED_HZ`, and surely so at
/// the second one.
const UNVOICED: [f32; 2] = [0.45, 0.7];
const UNVOICED_HZ: f32 = 2_500.0;
const UNVOICED_MS: f32 = 6.0;
/// Noise then takes the place of the guitar in bands above here, and shares those an octave below.
const NOISE_HZ: f32 = 1_500.0;

#[derive(Clone)]
pub struct VocoderSettings {
    pub response_ms: f32,
    pub hiss: f32,
    /// The voice quieter than this is breath and room noise, and is shut out.
    pub gate_db: f32,
    /// Twice as many bands, for finer vowels.
    pub fine: bool,
    /// From 0 to 1: brightens the guitar, and lets noise play the unvoiced sounds.
    pub clarity: f32,
    /// Moves the voice's vowels up or down against the guitar, in semitones.
    pub formant: f32,
    pub mix: f32,
}

/// Makes the guitar talk: splits voice and guitar into the same bands, and gives each guitar band
/// the loudness of that band of the voice. The guitar's notes then carry the voice's vowels and
/// consonants. Each band is measured against the guitar's own level there, so the words stay
/// clear as notes die away.
pub struct Vocoder {
    sample_rate: f32,
    bands: [Coefficients; FINE_BANDS],
    /// The same for the voice, moved by the formant shift.
    voice_bands: [Coefficients; FINE_BANDS],
    /// How much of each band noise may take over.
    noise_shares: [f32; FINE_BANDS],
    /// What the bands were last set for, and none before that.
    set_for: Option<(bool, f32)>,
    clarity: Smooth,
    curves: [Curve; 2],
    clip_level: f32,
    voice_highs: Svf,
    /// The level of the whole voice and of its highs.
    voicing: [f32; 2],
    hiss_filter: Coefficients,
    voice_filters: [[Svf; 2]; FINE_BANDS],
    guitar_filters: [[[Svf; 2]; 2]; FINE_BANDS],
    voice_levels: [f32; FINE_BANDS],
    guitar_levels: [f32; FINE_BANDS],
    guitar_attack: f32,
    guitar_release: f32,
    voice_level: f32,
    gate_keep: f32,
    /// From 0, shut, to 1, open.
    gate: f32,
    voice_hiss: Svf,
    voice_hiss_level: f32,
    noise_filter: Svf,
    noise: u32,
    mix: Smooth,
    /// The voice, from the sidechain, for the frames about to be processed.
    voice: [f32; BLOCK],
}

impl Vocoder {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            bands: Default::default(),
            voice_bands: Default::default(),
            noise_shares: Default::default(),
            set_for: None,
            clarity: Smooth::new(sample_rate, 20.0),
            curves: Default::default(),
            clip_level: 0.0,
            voice_highs: Svf::default(),
            voicing: [0.0; 2],
            hiss_filter: Coefficients::high_pass(sample_rate, HISS_HZ, BUTTERWORTH_Q),
            voice_filters: Default::default(),
            guitar_filters: Default::default(),
            voice_levels: [0.0; FINE_BANDS],
            guitar_levels: [0.0; FINE_BANDS],
            guitar_attack: keep(sample_rate, GUITAR_ATTACK_MS),
            guitar_release: keep(sample_rate, GUITAR_RELEASE_MS),
            voice_level: 0.0,
            gate_keep: keep(sample_rate, GATE_MS),
            gate: 0.0,
            voice_hiss: Svf::default(),
            voice_hiss_level: 0.0,
            noise_filter: Svf::default(),
            noise: 0x1234_5678,
            mix: Smooth::new(sample_rate, 20.0),
            voice: [0.0; BLOCK],
        }
    }

    fn forget_bands(&mut self) {
        self.voice_filters = Default::default();
        self.guitar_filters = Default::default();
        self.voice_levels = Default::default();
        self.guitar_levels = Default::default();
    }

    fn set_bands(&mut self, fine: bool, formant: f32) {
        let (count, q) = if fine { (FINE_BANDS, FINE_BAND_Q) } else { (BANDS, BAND_Q) };
        let step = (HIGHEST_HZ / LOWEST_HZ).powf(1.0 / (count - 1) as f32);
        let moved = (-formant / 12.0).exp2();
        for band in 0..count {
            let hz = LOWEST_HZ * step.powi(band as i32);
            self.bands[band] = Coefficients::band_pass(self.sample_rate, hz, q);
            self.voice_bands[band] = Coefficients::band_pass(self.sample_rate, hz * moved, q);
            self.noise_shares[band] = (1.0 + (hz / NOISE_HZ).log2()).clamp(0.0, 1.0);
        }
        self.set_for = Some((fine, formant));
    }

    fn next_noise(&mut self) -> f32 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        self.noise as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// Follows a level up at `attack` and down at `release`, both as kept per sample.
fn follow(level: &mut f32, input: f32, attack: f32, release: f32) {
    let keep = if input > *level { attack } else { release };
    *level = input + keep * (*level - input);
}

impl Effect for Vocoder {
    type Settings = VocoderSettings;
    const EVEN_POWER: bool = true;

    fn mix(settings: &mut VocoderSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &VocoderSettings, frames: &mut [Frame]) {
        // Vowels open in a few milliseconds and fade more slowly.
        let attack = keep(self.sample_rate, 0.3 * settings.response_ms);
        let release = keep(self.sample_rate, settings.response_ms);
        self.mix.set(settings.mix);
        let gate_threshold = db_to_gain(settings.gate_db);
        let voice_release = keep(self.sample_rate, VOICE_RELEASE_MS);
        // Other bands start from silence, so the sound fades out before they change.
        let is_fine = self.set_for.is_some_and(|(fine, _)| fine);
        let changing = self.set_for.is_some() && is_fine != settings.fine && self.gate > 1e-3;
        if !changing && self.set_for != Some((settings.fine, settings.formant)) {
            if is_fine != settings.fine {
                self.forget_bands();
            }
            self.set_bands(settings.fine, settings.formant);
        }
        let is_fine = self.set_for.is_some_and(|(fine, _)| fine);
        let count = if is_fine { FINE_BANDS } else { BANDS };
        self.clarity.set(settings.clarity);
        let clip_release = keep(self.sample_rate, CLIP_RELEASE_MS);
        let voicing = keep(self.sample_rate, UNVOICED_MS);
        let highs = Coefficients::high_pass(self.sample_rate, UNVOICED_HZ, BUTTERWORTH_Q);

        for (index, frame) in frames.iter_mut().enumerate() {
            let voice = self.voice[index];
            follow(&mut self.voice_level, voice.abs(), 0.0, voice_release);
            let open = if self.voice_level > gate_threshold && !changing { 1.0 } else { 0.0 };
            self.gate = open + self.gate_keep * (self.gate - open);

            let clarity = self.clarity.next();
            let noise = self.next_noise();
            let mut carrier = *frame;
            let mut replaced = 0.0;
            if clarity > 0.0 {
                let high = self.voice_highs.process(&highs, voice);
                for (level, sample) in self.voicing.iter_mut().zip([voice, high]) {
                    *level = sample.abs() + voicing * (*level - sample.abs());
                }
                let share = self.voicing[1] / self.voicing[0].max(1e-6);
                let unvoiced = (share - UNVOICED[0]) / (UNVOICED[1] - UNVOICED[0]);
                replaced = clarity * unvoiced.clamp(0.0, 1.0);

                let peak = frame[0].abs().max(frame[1].abs());
                follow(&mut self.clip_level, peak, 0.0, clip_release);
                let full = self.clip_level.max(QUIETEST);
                for (sample, curve) in carrier.iter_mut().zip(&mut self.curves) {
                    *sample = lerp(*sample, full * curve.process(CLIP * *sample / full), clarity);
                }
            }
            // As loud as the clipped guitar, so both share a scale.
            let stand_in = noise * self.clip_level.max(QUIETEST);

            let mut talking = [0.0; 2];
            for band in 0..count {
                let c = &self.bands[band];
                let [first, second] = &mut self.voice_filters[band];
                let voice_band = {
                    let c = &self.voice_bands[band];
                    second.process(c, first.process(c, voice))
                };
                follow(&mut self.voice_levels[band], voice_band.abs(), attack, release);

                let replaced = replaced * self.noise_shares[band];
                let mut guitar_band = [0.0; 2];
                for (out, (filters, sample)) in
                    guitar_band.iter_mut().zip(self.guitar_filters[band].iter_mut().zip(carrier))
                {
                    let [first, second] = filters;
                    let sample = lerp(sample, stand_in, replaced);
                    *out = second.process(c, first.process(c, sample));
                }
                let guitar_level = guitar_band[0].abs().max(guitar_band[1].abs());
                let (rise, fall) = (self.guitar_attack, self.guitar_release);
                follow(&mut self.guitar_levels[band], guitar_level, rise, fall);

                let gain = (self.voice_levels[band] / self.guitar_levels[band].max(QUIETEST))
                    .min(MOST_GAIN);
                for (talking, guitar) in talking.iter_mut().zip(guitar_band) {
                    *talking += gain * guitar;
                }
            }

            let voice_hiss = self.voice_hiss.process(&self.hiss_filter, voice);
            follow(&mut self.voice_hiss_level, voice_hiss.abs(), attack, release);
            let hiss = self.noise_filter.process(&self.hiss_filter, noise)
                * self.voice_hiss_level
                * settings.hiss
                * HISS_GAIN;

            let (dry, wet) = mix_gains(self.mix.next());
            for (sample, talking) in frame.iter_mut().zip(talking) {
                *sample = dry * *sample + wet * self.gate * (talking + hiss);
            }
        }
    }

    fn reset(&mut self) {
        self.forget_bands();
        self.clarity.reset();
        self.curves = Default::default();
        self.clip_level = 0.0;
        self.voice_highs = Svf::default();
        self.voicing = [0.0; 2];
        self.voice_level = 0.0;
        self.gate = 0.0;
        self.voice_hiss = Svf::default();
        self.voice_hiss_level = 0.0;
        self.noise_filter = Svf::default();
        self.mix.reset();
    }

    fn listen(&mut self, heard: &Heard, late: usize, count: usize) {
        self.voice = heard.voice.latest(late, count);
    }
}
