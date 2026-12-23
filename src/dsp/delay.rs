use std::f32::consts::TAU;

use super::delay_line::{DelayLine, Tap};
use super::slot::{Effect, Fader};
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::{Frame, lerp, mix_gains};

pub const MAX_DELAY_SECONDS: f32 = 4.0;
/// Keeps the bass from piling up in the repeats.
const LOW_CUT_HZ: f32 = 60.0;
/// Full Modulation sways the delay time like a worn tape machine: a slow wow and a quick flutter,
/// in extra seconds of delay.
const WOW: (f32, f32) = (0.5, 0.0025);
const FLUTTER: (f32, f32) = (6.3, 0.00015);

#[derive(Clone)]
pub struct DelaySettings {
    /// At most [`MAX_DELAY_SECONDS`].
    pub seconds: f32,
    pub feedback: f32,
    pub tone_hz: f32,
    pub mix: f32,
    pub ping_pong: bool,
    pub modulation: f32,
}

pub struct Delay {
    sample_rate: f32,
    low_cut: Coefficients,
    tap: Tap,
    modulation: Smooth,
    /// Of the wow and the flutter.
    phases: [f32; 2],
    feedback: Smooth,
    /// In octaves.
    tone: Smooth,
    tone_filter: Glide,
    mix: Smooth,
    ping_pong: Fader,
    lines: [DelayLine; 2],
    filters: [[Svf; 2]; 2],
}

impl Delay {
    pub fn new(sample_rate: f32) -> Self {
        let longest = ((MAX_DELAY_SECONDS + WOW.1 + FLUTTER.1) * sample_rate) as usize + 1;
        Self {
            sample_rate,
            low_cut: Coefficients::high_pass(sample_rate, LOW_CUT_HZ, BUTTERWORTH_Q),
            tap: Tap::new(sample_rate),
            modulation: Smooth::new(sample_rate, 50.0),
            phases: [0.0; 2],
            feedback: Smooth::new(sample_rate, 20.0),
            tone: Smooth::new(sample_rate, 20.0),
            tone_filter: Glide::default(),
            mix: Smooth::new(sample_rate, 20.0),
            ping_pong: Fader::new(sample_rate),
            lines: std::array::from_fn(|_| DelayLine::new(longest)),
            filters: Default::default(),
        }
    }
}

impl Effect for Delay {
    type Settings = DelaySettings;
    const REPEATS: bool = true;
    const EVEN_POWER: bool = true;

    fn mix(settings: &mut DelaySettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, settings: &DelaySettings, frames: &mut [Frame]) {
        self.feedback.set(settings.feedback);
        self.tone.set(settings.tone_hz.log2());
        self.mix.set(settings.mix);
        self.ping_pong.set(settings.ping_pong);
        self.modulation.set(settings.modulation * self.sample_rate);
        let seconds = settings.seconds.min(MAX_DELAY_SECONDS);
        // Reading happens before writing, which already is one sample of delay.
        let delay = ((seconds * self.sample_rate).round() as usize).max(1) - 1;
        let tone_hz = self.tone.advance(frames.len()).exp2();
        let tone = Coefficients::low_pass(self.sample_rate, tone_hz, BUTTERWORTH_Q);

        self.tone_filter.aim(tone, frames.len());

        for frame in frames {
            let tone = self.tone_filter.next();
            self.tap.advance(delay);
            for (phase, (hz, _)) in self.phases.iter_mut().zip([WOW, FLUTTER]) {
                *phase = (*phase + hz / self.sample_rate).fract();
            }
            let modulation = self.modulation.next();
            let mut echo = [0.0; 2];
            for (channel, ((echo, line), [low_cut, high_cut])) in
                echo.iter_mut().zip(&self.lines).zip(&mut self.filters).enumerate()
            {
                // The right side runs a quarter cycle behind, which widens the sway.
                let sway = |phase: f32| 0.5 - 0.5 * ((phase + 0.25 * channel as f32) * TAU).cos();
                let extra =
                    modulation * (WOW.1 * sway(self.phases[0]) + FLUTTER.1 * sway(self.phases[1]));
                let filtered = low_cut.process(&self.low_cut, self.tap.read_further(line, extra));
                *echo = high_cut.process(&tone, filtered);
            }

            // Ping-pong starts everything on the left, then swaps sides on every repeat.
            let cross = self.ping_pong.next();
            let feedback = self.feedback.next();
            let [left, right] = *frame;
            let mono = 0.5 * (left + right);
            self.lines[0].push(lerp(left, mono, cross) + feedback * lerp(echo[0], echo[1], cross));
            self.lines[1].push(lerp(right, 0.0, cross) + feedback * lerp(echo[1], echo[0], cross));

            let (dry, wet) = mix_gains(self.mix.next());
            *frame = [dry * left + wet * echo[0], dry * right + wet * echo[1]];
        }
    }

    fn reset(&mut self) {
        self.tap.reset();
        self.modulation.reset();
        self.feedback.reset();
        self.tone.reset();
        self.tone_filter.reset();
        self.mix.reset();
        self.ping_pong.reset();
        for line in &mut self.lines {
            line.clear();
        }
        self.filters = Default::default();
    }
}
