use std::f32::consts::TAU;

use super::delay_line::{DelayLine, Tap};
use super::ducker::Ducker;
use super::shaper::{Curve, Shape};
use super::slot::{Effect, Fader};
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::{BLOCK, Frame, lerp, mix_gains};

pub const MAX_DELAY_SECONDS: f32 = 4.0;
/// Full Modulation sways the delay time like a worn tape machine: a slow wow and a quick flutter,
/// in extra seconds of delay.
const WOW: (f32, f32) = (0.5, 0.0025);
const FLUTTER: (f32, f32) = (6.3, 0.00015);

#[derive(Clone, Copy, PartialEq)]
pub enum DelayKind {
    /// Every repeat as clean as the first.
    Digital,
    /// Each repeat is recorded again, so loud ones get thicker and all a little darker.
    Tape,
    /// The chips of old pedals: dark from the first repeat on, and rougher.
    Analog,
}

/// What the sound goes through each time it is written: how hard it is driven, how far down the
/// lower half of the wave clips, and two low-passes.
struct Colour {
    drive: f32,
    lopsided: f32,
    top_hz: f32,
    qs: [f32; 2],
}

const TAPE: Colour = Colour { drive: 1.8, lopsided: 1.0, top_hz: 7_000.0, qs: [0.5, 0.6] };
/// The filters of a fourth-order Butterworth.
const ANALOG: Colour = Colour { drive: 2.5, lopsided: 0.7, top_hz: 3_000.0, qs: [0.541, 1.307] };

#[derive(Clone, PartialEq)]
pub struct DelaySettings {
    pub kind: DelayKind,
    /// At most [`MAX_DELAY_SECONDS`].
    pub seconds: f32,
    pub feedback: f32,
    pub tone_hz: f32,
    pub mix: f32,
    pub ping_pong: bool,
    pub modulation: f32,
    /// Keeps the bass from piling up in the repeats.
    pub low_cut_hz: f32,
    /// How far the echoes step back while something is played, from 0 to 1.
    pub ducking: f32,
    /// The level of a second playback head, from 0 to 1, and where it sits, as a share of the
    /// delay time. It is heard but not repeated.
    pub second_head: f32,
    pub second_place: f32,
}

/// One colour with what it remembers of either side.
struct Coloured {
    colour: Colour,
    amount: Smooth,
    tops: [Coefficients; 2],
    curves: [Curve; 2],
    filters: [[Svf; 2]; 2],
}

impl Coloured {
    fn new(sample_rate: f32, colour: Colour) -> Self {
        Self {
            tops: colour.qs.map(|q| Coefficients::low_pass(sample_rate, colour.top_hz, q)),
            colour,
            amount: Smooth::new(sample_rate, 20.0),
            curves: Default::default(),
            filters: Default::default(),
        }
    }

    /// What it changes about the sound.
    fn change(&mut self, sound: Frame) -> Frame {
        let amount = self.amount.next();
        if amount == 0.0 {
            return [0.0; 2];
        }
        let Colour { drive, lopsided, .. } = self.colour;
        std::array::from_fn(|side| {
            let driven = drive * sound[side];
            let bent = self.curves[side].process_lopsided(Shape::Soft, driven, lopsided) / drive;
            let tops = self.tops.iter().zip(&mut self.filters[side]);
            amount * (tops.fold(bent, |x, (c, filter)| filter.process(c, x)) - sound[side])
        })
    }

    fn reset(&mut self) {
        self.amount.reset();
        self.curves = Default::default();
        self.filters = Default::default();
    }
}

pub struct Delay {
    sample_rate: f32,
    /// In octaves.
    low_cut: Smooth,
    low_cut_filter: Glide,
    tap: Tap,
    second_tap: Tap,
    second_head: Smooth,
    second_filters: [[Svf; 2]; 2],
    tape: Coloured,
    analog: Coloured,
    ducker: Ducker,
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
            low_cut: Smooth::new(sample_rate, 20.0),
            low_cut_filter: Glide::default(),
            tap: Tap::new(sample_rate),
            second_tap: Tap::new(sample_rate),
            second_head: Smooth::new(sample_rate, 20.0),
            second_filters: Default::default(),
            tape: Coloured::new(sample_rate, TAPE),
            analog: Coloured::new(sample_rate, ANALOG),
            ducker: Ducker::new(sample_rate),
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
    /// The longest an echo can be waited for.
    const RINGS_OUT: Option<f32> = Some(MAX_DELAY_SECONDS + 0.1);
    const EVEN_POWER: bool = true;

    fn is_same(one: &DelaySettings, other: &DelaySettings) -> bool {
        one == other
    }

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
        self.low_cut.set(settings.low_cut_hz.log2());
        let low_cut_hz = self.low_cut.advance(frames.len()).exp2();
        let low_cut = Coefficients::high_pass(self.sample_rate, low_cut_hz, BUTTERWORTH_Q);
        self.low_cut_filter.aim(low_cut, frames.len());
        let share = |kind| if settings.kind == kind { 1.0 } else { 0.0 };
        self.tape.amount.set(share(DelayKind::Tape));
        self.analog.amount.set(share(DelayKind::Analog));
        self.second_head.set(settings.second_head);
        let second_place = settings.second_place.clamp(0.0, 1.0);
        let second_delay = (second_place * delay as f32).round() as usize;

        let mut echoes = [[0.0; 2]; BLOCK];
        let echoes = &mut echoes[..frames.len()];
        for (frame, heard) in frames.iter().zip(echoes.iter_mut()) {
            let tone = self.tone_filter.next();
            let low_cut_now = self.low_cut_filter.next();
            self.tap.advance(delay);
            self.second_tap.advance(second_delay);
            let second_head = self.second_head.next();
            for (phase, (hz, _)) in self.phases.iter_mut().zip([WOW, FLUTTER]) {
                *phase = (*phase + hz / self.sample_rate).fract();
            }
            let modulation = self.modulation.next();
            let mut echo = [0.0; 2];
            let mut second = [0.0; 2];
            for (channel, ((echo, line), [low_cut, high_cut])) in
                echo.iter_mut().zip(&self.lines).zip(&mut self.filters).enumerate()
            {
                // The right side runs a quarter cycle behind, which widens the sway.
                let sway = |phase: f32| 0.5 - 0.5 * ((phase + 0.25 * channel as f32) * TAU).cos();
                let extra =
                    modulation * (WOW.1 * sway(self.phases[0]) + FLUTTER.1 * sway(self.phases[1]));
                let filtered = low_cut.process(&low_cut_now, self.tap.read_further(line, extra));
                *echo = high_cut.process(&tone, filtered);
                if second_head > 0.0 {
                    let read = self.second_tap.read_further(line, second_place * extra);
                    let [low_cut, high_cut] = &mut self.second_filters[channel];
                    let filtered = low_cut.process(&low_cut_now, read);
                    second[channel] = second_head * high_cut.process(&tone, filtered);
                }
            }

            // Ping-pong starts everything on the left, then swaps sides on every repeat.
            let cross = self.ping_pong.next();
            let feedback = self.feedback.next();
            let [left, right] = *frame;
            let mono = 0.5 * (left + right);
            let written = [
                lerp(left, mono, cross) + feedback * lerp(echo[0], echo[1], cross),
                lerp(right, 0.0, cross) + feedback * lerp(echo[1], echo[0], cross),
            ];
            let (tape, analog) = (self.tape.change(written), self.analog.change(written));
            for (side, line) in self.lines.iter_mut().enumerate() {
                line.push(written[side] + tape[side] + analog[side]);
            }
            *heard = [echo[0] + second[0], echo[1] + second[1]];
        }

        self.ducker.process(settings.ducking, frames, echoes);
        for (frame, echo) in frames.iter_mut().zip(echoes) {
            let (dry, wet) = mix_gains(self.mix.next());
            *frame = [dry * frame[0] + wet * echo[0], dry * frame[1] + wet * echo[1]];
        }
    }

    fn reset(&mut self) {
        self.tap.reset();
        self.second_tap.reset();
        self.second_head.reset();
        self.second_filters = Default::default();
        self.low_cut.reset();
        self.low_cut_filter.reset();
        self.tape.reset();
        self.analog.reset();
        self.ducker.reset();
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
