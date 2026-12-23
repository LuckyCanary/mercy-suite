use std::sync::Arc;

use super::convolver::Convolver;
use super::delay_line::{DelayLine, Tap};
use super::handover::{Handover, Received};
use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::{BLOCK, Frame, db_to_gain, lerp};

/// How far apart two responses can be moved.
pub const MOST_ALIGN_MS: f32 = 5.0;
/// Where the cuts leave the sound alone.
pub const LOWEST_CUT: f32 = 20.0;
pub const HIGHEST_CUT: f32 = 20_000.0;

#[derive(Clone, Copy, PartialEq)]
pub enum CabinetKind {
    /// One 12" speaker in an open back: loose lows, bright.
    Combo,
    /// Four 12" speakers in a closed box: a firm bass thump and a biting upper mid.
    British,
    /// Two 12" speakers, scooped in the mids and clear on top.
    American,
    /// Eight 10" speakers for bass: deep, with little above 4 kHz.
    Bass,
}

#[derive(Clone)]
pub struct CabinetSettings {
    pub kind: CabinetKind,
    /// The upper mids where pick attack lives, in dB either way.
    pub presence_db: f32,
    pub mix: f32,
    /// In hertz, off at [`LOWEST_CUT`] and [`HIGHEST_CUT`].
    pub low_cut: f32,
    pub high_cut: f32,
    /// Recorded responses to play instead of the built-in cabinet, once there are any.
    pub responses: [Arc<Handover<Convolver>>; 2],
    /// From 0, only the first response, to 1, only the second. A single one always plays alone.
    pub blend: f32,
    /// The level of the second response.
    pub second_db: f32,
    /// How much later the second response starts than the first, or earlier if negative.
    pub align_ms: f32,
}

/// How a cabinet shapes the sound, as filters: the speaker's resonance where the lows give out,
/// a dip in the low mids, the peaks of the cone, and the steep fall above the speaker's range,
/// which takes away the fizz of drive played straight into an interface.
struct Voicing {
    low_hz: f32,
    /// How much the resonance stands out where the lows give out.
    low_q: f32,
    dip_hz: f32,
    dip_db: f32,
    peak_hz: f32,
    peak_db: f32,
    top_hz: f32,
}

impl CabinetKind {
    fn voicing(self) -> Voicing {
        match self {
            Self::Combo => Voicing {
                low_hz: 90.0,
                low_q: 1.2,
                dip_hz: 500.0,
                dip_db: -2.0,
                peak_hz: 2_500.0,
                peak_db: 3.0,
                top_hz: 5_500.0,
            },
            Self::British => Voicing {
                low_hz: 80.0,
                low_q: 1.6,
                dip_hz: 450.0,
                dip_db: -3.0,
                peak_hz: 3_200.0,
                peak_db: 5.0,
                top_hz: 5_000.0,
            },
            Self::American => Voicing {
                low_hz: 70.0,
                low_q: 1.0,
                dip_hz: 400.0,
                dip_db: -5.0,
                peak_hz: 2_200.0,
                peak_db: 2.0,
                top_hz: 6_500.0,
            },
            Self::Bass => Voicing {
                low_hz: 45.0,
                low_q: 1.2,
                dip_hz: 300.0,
                dip_db: -2.0,
                peak_hz: 800.0,
                peak_db: 2.0,
                top_hz: 4_000.0,
            },
        }
    }
}

/// One recorded response, with its place beside the other.
struct Speaker {
    response: Received<Convolver>,
    /// What it plays, to be heard later than it comes.
    lines: [DelayLine; 2],
    wait: Tap,
    gain: Smooth,
}

impl Speaker {
    fn new(sample_rate: f32) -> Self {
        let longest = (MOST_ALIGN_MS * sample_rate / 1_000.0).ceil() as usize;
        Self {
            response: Received::new(sample_rate),
            lines: std::array::from_fn(|_| DelayLine::new(longest)),
            wait: Tap::new(sample_rate),
            gain: Smooth::new(sample_rate, 20.0),
        }
    }

    /// Adds what it makes of the input to the sound.
    fn add(&mut self, late: usize, input: &[Frame], sound: &mut [Frame]) {
        let mut played = [[0.0; 2]; BLOCK];
        let played = &mut played[..input.len()];
        self.response.play(played, |response, frames| {
            frames.copy_from_slice(input);
            response.process(frames);
        });
        for (played, sound) in played.iter().zip(sound) {
            self.wait.advance(late);
            let gain = self.gain.next();
            for ((played, sound), line) in played.iter().zip(sound).zip(&mut self.lines) {
                line.push(*played);
                *sound += gain * self.wait.read(line);
            }
        }
    }

    fn silence(&mut self) {
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.wait.reset();
    }

    fn reset(&mut self) {
        self.response.reset(Convolver::reset);
        self.gain.reset();
        self.silence();
    }
}

/// A filter that can also be left out.
struct Cut {
    /// How much of the filtered sound is heard.
    amount: Smooth,
    /// In octaves, so sweeps feel even.
    frequency: Smooth,
    glide: Glide,
    filters: [Svf; 2],
}

impl Cut {
    fn new(sample_rate: f32) -> Self {
        Self {
            amount: Smooth::new(sample_rate, 20.0),
            frequency: Smooth::new(sample_rate, 20.0),
            glide: Glide::default(),
            filters: Default::default(),
        }
    }

    fn process(
        &mut self,
        on: bool,
        frequency: f32,
        design: impl Fn(f32) -> Coefficients,
        frames: &mut [Frame],
    ) {
        self.amount.set(if on { 1.0 } else { 0.0 });
        self.frequency.set(frequency.log2());
        self.glide.aim(design(self.frequency.advance(frames.len()).exp2()), frames.len());
        for frame in frames {
            let coefficients = self.glide.next();
            let amount = self.amount.next();
            for (sample, filter) in frame.iter_mut().zip(&mut self.filters) {
                *sample = lerp(*sample, filter.process(&coefficients, *sample), amount);
            }
        }
    }

    fn reset(&mut self) {
        self.amount.reset();
        self.frequency.reset();
        self.glide.reset();
        self.filters = Default::default();
    }
}

/// A guitar speaker cabinet, for drive played straight into an interface. It is made of filters,
/// or of the recorded responses of real ones.
pub struct Cabinet {
    sample_rate: f32,
    kind: Option<CabinetKind>,
    /// The presence the filters were last set for, and where it is heading.
    presence_db: f32,
    presence: Smooth,
    /// Low cut, dip, peak, presence, then two low-pass stages for 24 dB an octave.
    coefficients: [Coefficients; 6],
    filters: [[Svf; 6]; 2],
    /// How much of the built-in cabinet is heard.
    built_in: Smooth,
    speakers: [Speaker; 2],
    /// The presence of the recorded ones.
    presences: [Svf; 2],
    low_cut: Cut,
    high_cut: Cut,
    mix: Smooth,
}

impl Cabinet {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            kind: None,
            presence_db: 0.0,
            presence: Smooth::new(sample_rate, 30.0),
            coefficients: [Coefficients::default(); 6],
            filters: Default::default(),
            built_in: Smooth::new(sample_rate, 20.0),
            speakers: std::array::from_fn(|_| Speaker::new(sample_rate)),
            presences: Default::default(),
            low_cut: Cut::new(sample_rate),
            high_cut: Cut::new(sample_rate),
            mix: Smooth::new(sample_rate, 20.0),
        }
    }

    fn aim(&mut self, kind: CabinetKind, presence_db: f32) {
        let rate = self.sample_rate;
        let v = kind.voicing();
        self.coefficients = [
            Coefficients::high_pass(rate, v.low_hz, v.low_q),
            Coefficients::bell(rate, v.dip_hz, 0.8, v.dip_db),
            Coefficients::bell(rate, v.peak_hz, 1.2, v.peak_db),
            Coefficients::bell(rate, 4_000.0, 0.7, presence_db),
            Coefficients::low_pass(rate, v.top_hz, 0.54),
            Coefficients::low_pass(rate, v.top_hz, 1.31),
        ];
        self.kind = Some(kind);
        self.presence_db = presence_db;
    }

    pub fn shape_built_in(&mut self, kind: CabinetKind, presence_db: f32, frames: &mut [Frame]) {
        // A different cabinet is a different box: it changes at once, as switching one would.
        if self.kind != Some(kind) || (presence_db - self.presence_db).abs() > 0.05 {
            self.aim(kind, presence_db);
        }
        for frame in frames {
            for (sample, filters) in frame.iter_mut().zip(&mut self.filters) {
                *sample = filters
                    .iter_mut()
                    .zip(&self.coefficients)
                    .fold(*sample, |sound, (filter, c)| filter.process(c, sound));
            }
        }
    }

    /// What the recorded speakers make of the input, or silence without any.
    fn play_responses(&mut self, settings: &CabinetSettings, input: &[Frame]) -> [Frame; BLOCK] {
        let mut sound = [[0.0; 2]; BLOCK];
        let both = self.speakers.iter().all(|speaker| speaker.response.now().is_some());
        let blend = if both { [1.0 - settings.blend, settings.blend] } else { [1.0; 2] };
        let gains = [blend[0], blend[1] * db_to_gain(settings.second_db)];
        let late = settings.align_ms * self.sample_rate / 1_000.0;
        let lates = if both { [-late, late] } else { [0.0; 2] };
        let mut any = false;
        for ((speaker, gain), late) in self.speakers.iter_mut().zip(gains).zip(lates) {
            speaker.gain.set(gain);
            if speaker.response.is_playing() {
                speaker.add(late.max(0.0).round() as usize, input, &mut sound[..input.len()]);
                any = true;
            } else {
                speaker.silence();
            }
        }
        if any {
            let presence = &self.coefficients[3];
            for frame in &mut sound[..input.len()] {
                for (sample, filter) in frame.iter_mut().zip(&mut self.presences) {
                    *sample = filter.process(presence, *sample);
                }
            }
        }
        sound
    }
}

impl Effect for Cabinet {
    type Settings = CabinetSettings;

    fn mix(settings: &mut CabinetSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &CabinetSettings, frames: &mut [Frame]) {
        let mut dry = [[0.0; 2]; BLOCK];
        let dry = &mut dry[..frames.len()];
        dry.copy_from_slice(frames);
        self.presence.set(settings.presence_db);
        let presence = self.presence.advance(frames.len());
        for (speaker, response) in self.speakers.iter_mut().zip(&settings.responses) {
            speaker.response.update(response);
        }
        let recorded = self.speakers.iter().any(|speaker| speaker.response.now().is_some());
        self.built_in.set(if recorded { 0.0 } else { 1.0 });
        // The filters also run while they can't be heard: they cost next to nothing, and are
        // ready when a file is taken away.
        self.shape_built_in(settings.kind, presence, frames);
        let responses = self.play_responses(settings, dry);
        for (frame, played) in frames.iter_mut().zip(&responses) {
            let built_in = self.built_in.next();
            for (sample, played) in frame.iter_mut().zip(played) {
                *sample = built_in * *sample + played;
            }
        }

        let rate = self.sample_rate;
        let (low, high) = (settings.low_cut, settings.high_cut);
        let high_pass = |hz| Coefficients::high_pass(rate, hz, BUTTERWORTH_Q);
        let low_pass = |hz| Coefficients::low_pass(rate, hz, BUTTERWORTH_Q);
        self.low_cut.process(low > 1.001 * LOWEST_CUT, low, high_pass, frames);
        self.high_cut.process(high < 0.999 * HIGHEST_CUT, high, low_pass, frames);
        self.mix.set(settings.mix);
        for (frame, dry) in frames.iter_mut().zip(dry) {
            let mix = self.mix.next();
            for (sample, dry) in frame.iter_mut().zip(dry) {
                *sample = lerp(*dry, *sample, mix);
            }
        }
    }

    fn reset(&mut self) {
        self.filters = Default::default();
        self.presences = Default::default();
        self.built_in.reset();
        self.speakers.iter_mut().for_each(Speaker::reset);
        self.low_cut.reset();
        self.high_cut.reset();
        self.mix.reset();
        self.presence.reset();
        self.kind = None;
    }
}
