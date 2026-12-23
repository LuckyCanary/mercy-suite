use super::layer::Heard;
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{Coefficients, Svf};
use super::{BLOCK, Frame, db_to_gain, keep, mix_gains};

const BANDS: usize = 16;
const LOWEST_HZ: f32 = 120.0;
const HIGHEST_HZ: f32 = 7_500.0;
/// Each band is two filters in a row, which keeps neighbouring bands apart.
const BAND_Q: f32 = 3.5;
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

#[derive(Clone)]
pub struct VocoderSettings {
    pub response_ms: f32,
    pub hiss: f32,
    /// The voice quieter than this is breath and room noise, and is shut out.
    pub gate_db: f32,
    pub mix: f32,
}

/// Makes the guitar talk: splits voice and guitar into the same bands, and gives each guitar band
/// the loudness of that band of the voice. The guitar's notes then carry the voice's vowels and
/// consonants. Each band is measured against the guitar's own level there, so the words stay
/// clear as notes die away.
pub struct Vocoder {
    sample_rate: f32,
    bands: [Coefficients; BANDS],
    hiss_filter: Coefficients,
    voice_filters: [[Svf; 2]; BANDS],
    guitar_filters: [[[Svf; 2]; 2]; BANDS],
    voice_levels: [f32; BANDS],
    guitar_levels: [f32; BANDS],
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
        let step = (HIGHEST_HZ / LOWEST_HZ).powf(1.0 / (BANDS - 1) as f32);
        Self {
            sample_rate,
            bands: std::array::from_fn(|band| {
                let frequency = LOWEST_HZ * step.powi(band as i32);
                Coefficients::band_pass(sample_rate, frequency, BAND_Q)
            }),
            hiss_filter: Coefficients::high_pass(sample_rate, HISS_HZ, super::svf::BUTTERWORTH_Q),
            voice_filters: Default::default(),
            guitar_filters: Default::default(),
            voice_levels: [0.0; BANDS],
            guitar_levels: [0.0; BANDS],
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

        for (index, frame) in frames.iter_mut().enumerate() {
            let voice = self.voice[index];
            follow(&mut self.voice_level, voice.abs(), 0.0, voice_release);
            let open = if self.voice_level > gate_threshold { 1.0 } else { 0.0 };
            self.gate = open + self.gate_keep * (self.gate - open);

            let mut talking = [0.0; 2];
            for band in 0..BANDS {
                let c = &self.bands[band];
                let [first, second] = &mut self.voice_filters[band];
                let voice_band = second.process(c, first.process(c, voice));
                follow(&mut self.voice_levels[band], voice_band.abs(), attack, release);

                let mut guitar_band = [0.0; 2];
                for (out, (filters, sample)) in
                    guitar_band.iter_mut().zip(self.guitar_filters[band].iter_mut().zip(*frame))
                {
                    let [first, second] = filters;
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
            let noise = self.next_noise();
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
        self.voice_filters = Default::default();
        self.guitar_filters = Default::default();
        self.voice_levels = [0.0; BANDS];
        self.guitar_levels = [0.0; BANDS];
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
