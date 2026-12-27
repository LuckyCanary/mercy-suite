//! Plays captures of real amps and pedals made with Neural Amp Modeler.

use nam_rs::{Error, Model, NamModel};

use super::resample::Detour;
use super::{BLOCK, Frame, db_to_gain, gain_to_db, lerp};

/// Real ones hold a few megabytes at most.
const LARGEST_FILE: usize = 16 << 20;
/// The rates a capture may have been made at, in hertz.
const RATES: std::ops::RangeInclusive<f64> = 32_000.0..=192_000.0;
/// A capture that takes a larger share of the time its sound lasts, for one side, is refused.
const MOST_LOAD: f64 = 0.5;

/// The analog level in dBu that full scale stands for at the player's interface, typical of an
/// instrument input. The input gain can't tell: it evens out how hard someone plays, whatever
/// voltage that was.
const INTERFACE_DBU: f32 = 12.0;
/// No file moves the level further than this, whatever it says.
const MOST_CALIBRATION_DB: f32 = 20.0;

/// Captures work on so many samples at once. What is left over of a run costs several times more, so
/// it waits for the next where the rates differ. Elsewhere [`BLOCK`] is a multiple of it.
const TOGETHER: usize = 16;

/// The gains into the capture at which its loudness is measured, in dB.
const LOWEST_GAIN: f32 = -40.0;
const GAIN_STEP: f32 = 8.0;
const GAINS: usize = 11;
/// The level of the sound for that, which should come out as loud as it went in. The same as in
/// the built-in amps.
const REFERENCE: f32 = 0.15;
/// The share of its level below which a sound is not raised any further.
const QUIETEST: f32 = 1e-3;

/// How long the sides have to be the same until only one is worked out.
const ALIKE_SECONDS: f32 = 1.0;
/// How long the second side then listens before it is heard again, to remember what was played.
const WARM_UP_SECONDS: f32 = 0.05;
const FADE_SECONDS: f32 = 0.03;

/// The capture for one side, at its own rate.
struct Side {
    model: Model,
    /// What the capture makes of silence, which would thump whenever it comes or goes.
    offset: f32,
    detour: Option<Detour>,
}

impl Side {
    fn process(&mut self, samples: &mut [f32]) {
        let mut play = |sounds: &mut [f32]| {
            self.model.process_buffer(sounds);
            sounds.iter_mut().for_each(|sound| *sound -= self.offset);
        };
        match &mut self.detour {
            Some(detour) => detour.process(samples, play),
            None => play(samples),
        }
        // A broken capture must not reach the effects behind it, nor stay broken.
        if samples.iter().any(|sample| !sample.is_finite()) {
            samples.fill(0.0);
            self.reset();
        }
    }

    fn reset(&mut self) {
        self.model.reset();
        if let Some(detour) = &mut self.detour {
            detour.reset();
        }
    }
}

pub struct Capture {
    sides: [Side; 2],
    calibration_db: f32,
    /// How much louder each of the gains makes the sound, in dB.
    loudness: [f32; GAINS],
    /// Samples until the second side is no longer worked out, as long as both stay the same.
    apart: usize,
    /// Samples until it is heard.
    warm_up: usize,
    /// How much of its own sound the second side has, instead of the first's.
    own: f32,
    is_new: bool,
    sample_rate: f32,
}

impl Capture {
    /// Takes a moment, since it plays the capture to find out how loud it is.
    pub fn new(file: &[u8], sample_rate: f32) -> Result<Self, String> {
        if file.len() > LARGEST_FILE {
            return Err("file too large".to_owned());
        }
        let explain = |error: Error| match error {
            Error::Json(_) => "not a capture, or a damaged one".to_owned(),
            other => other.to_string(),
        };
        let file = NamModel::from_slice(file).map_err(explain)?;
        let rate = file.expected_sample_rate();
        if !RATES.contains(&rate) {
            return Err(format!("made for a sample rate of {rate} Hz"));
        }
        let mut model = Model::from_nam(&file).map_err(explain)?;
        let offset = model.process_sample(0.0);
        let loudness = measure(&mut model, rate)?;
        let outer = f64::from(sample_rate);
        let side = |model| Side {
            model,
            offset,
            detour: (outer != rate).then(|| Detour::new(outer, rate, BLOCK, TOGETHER)),
        };
        let second = Model::from_nam(&file).map_err(explain)?;
        let calibration = model.input_level_dbu().map_or(0.0, |level| INTERFACE_DBU - level);
        let calibration_db = if calibration.is_finite() {
            calibration.clamp(-MOST_CALIBRATION_DB, MOST_CALIBRATION_DB)
        } else {
            0.0
        };
        Ok(Self {
            sides: [side(model), side(second)],
            calibration_db,
            loudness,
            apart: 0,
            warm_up: 0,
            own: 0.0,
            is_new: true,
            sample_rate,
        })
    }

    /// The most a capture can delay the sound, in samples.
    pub fn longest_latency(sample_rate: f32) -> usize {
        Detour::latency(f64::from(sample_rate), *RATES.start(), TOGETHER)
    }

    pub fn latency(&self) -> usize {
        self.sides[0].detour.as_ref().map_or(0, Detour::delay)
    }

    /// The gains into the capture and behind it, which evens out the loudness.
    fn gains(&self, gain_db: f32) -> [f32; 2] {
        let gain_db = gain_db + self.calibration_db;
        let place = ((gain_db - LOWEST_GAIN) / GAIN_STEP).clamp(0.0, (GAINS - 1) as f32);
        let index = (place as usize).min(GAINS - 2);
        let louder = lerp(self.loudness[index], self.loudness[index + 1], place - index as f32);
        [db_to_gain(gain_db), db_to_gain(-louder)]
    }

    /// Replaces up to [`BLOCK`] frames, while the gain moves from the first to the second, in dB
    /// from how the capture was made.
    pub fn process(&mut self, gain_db: [f32; 2], frames: &mut [Frame]) {
        let count = frames.len();
        let [from, to] = gain_db.map(|gain| self.gains(gain));
        let gain = |which: usize, index: usize| {
            lerp(from[which], to[which], (index + 1) as f32 / count as f32)
        };
        let differ = frames.iter().any(|[left, right]| left != right);
        let was_idle = self.apart == 0 && self.own == 0.0;
        if differ {
            self.apart = (ALIKE_SECONDS * self.sample_rate) as usize;
            if self.is_new {
                self.own = 1.0;
            } else if was_idle {
                self.sides[1].reset();
                self.warm_up = (WARM_UP_SECONDS * self.sample_rate) as usize;
            }
        } else {
            self.apart = self.apart.saturating_sub(count);
        }
        self.is_new = false;

        let mut sounds = [[0.0; BLOCK]; 2];
        for (index, frame) in frames.iter().enumerate() {
            for (sounds, sample) in sounds.iter_mut().zip(frame) {
                sounds[index] = gain(0, index) * sample;
            }
        }
        let [left, right] = &mut sounds;
        self.sides[0].process(&mut left[..count]);
        if self.apart > 0 || self.own > 0.0 {
            self.sides[1].process(&mut right[..count]);
        }
        self.warm_up = self.warm_up.saturating_sub(count);
        let wanted = if self.apart > 0 && self.warm_up == 0 { 1.0 } else { 0.0 };
        let step = 1.0 / (FADE_SECONDS * self.sample_rate);
        for (index, frame) in frames.iter_mut().enumerate() {
            self.own += (wanted - self.own).clamp(-step, step);
            let (left, right) = (left[index], right[index]);
            *frame = [left, lerp(left, right, self.own)].map(|sample| gain(1, index) * sample);
        }
    }

    pub fn reset(&mut self) {
        self.sides.iter_mut().for_each(Side::reset);
        (self.apart, self.warm_up, self.own, self.is_new) = (0, 0, 0.0, true);
    }
}

/// Plays a chord at each of the gains, and returns how much louder it comes out than it went in
/// without the gain.
fn measure(model: &mut Model, rate: f64) -> Result<[f32; GAINS], String> {
    let chord = |index: usize| {
        let t = index as f64 / rate;
        let partials = [110.0, 164.8, 220.0, 329.6, 440.0, 659.3, 1_318.5];
        partials.iter().map(|hz| (t * hz * std::f64::consts::TAU).sin()).sum::<f64>() as f32
    };
    let level =
        |sound: &[f32]| (sound.iter().map(|x| x * x).sum::<f32>() / sound.len() as f32).sqrt();
    let mut chord: Vec<f32> = (0..(0.1 * rate) as usize).map(chord).collect();
    // As loud as a sine at the reference.
    let scale = REFERENCE * std::f32::consts::FRAC_1_SQRT_2 / level(&chord);
    chord.iter_mut().for_each(|sample| *sample *= scale);
    let before = level(&chord);

    let mut least_load = f64::MAX;
    let mut loudness = [0.0; GAINS];
    for (index, loudness) in loudness.iter_mut().enumerate() {
        let gain = db_to_gain(LOWEST_GAIN + GAIN_STEP * index as f32);
        let mut sound: Vec<f32> = chord.iter().map(|sample| gain * sample).collect();
        let start = std::time::Instant::now();
        sound.chunks_mut(BLOCK).for_each(|run| model.process_buffer(run));
        let load = start.elapsed().as_secs_f64() / (sound.len() as f64 / rate);
        least_load = least_load.min(load);
        // Once it has settled, and without any offset.
        let settled = &mut sound[chord.len() / 4..];
        let offset = settled.iter().sum::<f32>() / settled.len() as f32;
        settled.iter_mut().for_each(|sample| *sample -= offset);
        let after = level(settled);
        if !after.is_finite() {
            return Err("a damaged capture".to_owned());
        }
        *loudness = gain_to_db(after.max(QUIETEST * before) / before);
    }
    if least_load > MOST_LOAD {
        return Err("too heavy for this computer".to_owned());
    }
    model.reset();
    Ok(loudness)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A capture file. The weights stand for nothing real.
    pub fn file(architecture: &str, config: &str, rate: u32, more: &str) -> Vec<u8> {
        let with = |weights: &str| {
            format!(
                r#"{{"version": "0.5.4", "architecture": "{architecture}", "config": {config},
                "sample_rate": {rate}, "weights": [{weights}]{more}}}"#
            )
            .into_bytes()
        };
        let model = NamModel::from_slice(&with("")).unwrap();
        // It knows best how many there should be.
        let Err(Error::WeightCountMismatch { expected, .. }) = Model::from_nam(&model) else {
            panic!("a model without weights");
        };
        let mut state = 1u32;
        let weights = (0..expected).map(|index| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            // The last is the level.
            let weight = state as f32 / u32::MAX as f32 - 0.5;
            if index + 1 == expected { "0.5".to_owned() } else { weight.to_string() }
        });
        with(&weights.collect::<Vec<_>>().join(","))
    }

    pub fn wavenet(rate: u32, more: &str) -> Vec<u8> {
        let config = r#"{"layers": [{"input_size": 1, "condition_size": 1, "head_size": 1,
            "channels": 3, "kernel_size": 3, "dilations": [1, 2, 4], "activation": "Tanh",
            "gated": false, "head_bias": false}], "head": null, "head_scale": 0.5}"#;
        file("WaveNet", config, rate, more)
    }

    /// Leaves the sound as it is.
    pub fn wire(rate: u32, more: &str) -> Vec<u8> {
        format!(
            r#"{{"version": "0.5.4", "architecture": "Linear", "sample_rate": {rate},
            "config": {{"receptive_field": 1, "bias": false}}, "weights": [1.0]{more}}}"#
        )
        .into_bytes()
    }

    #[test]
    fn damaged_captures_are_refused_without_a_panic() {
        let error = |file: &[u8]| Capture::new(file, 48_000.0).err();
        let good = wavenet(48_000, "");
        assert_eq!(error(&good), None);
        for length in (0..good.len()).step_by(7) {
            assert!(error(&good[..length]).is_some());
        }
        for at in 0..good.len() {
            for value in *b"0-9e,x\"[" {
                let mut bad = good.clone();
                bad[at] = value;
                error(&bad);
            }
        }
        assert!(error(&wire(100, "")).unwrap().contains("100 Hz"));
        assert!(error(&"[".repeat(100_000).into_bytes()).is_some());
        let text = String::from_utf8(wire(48_000, "")).unwrap();
        assert!(error(text.replace("1.0]", "1e30]").as_bytes()).is_some(), "overflows");
        assert!(error(text.replace("0.5.4", "9.9.9").as_bytes()).unwrap().contains("9.9.9"));
        assert!(error(text.replace("1.0]", "0.0]").as_bytes()).is_none(), "silence is a sound");
    }
}
