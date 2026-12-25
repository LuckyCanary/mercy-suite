use std::f32::consts::TAU;

use crate::dsp::delay_line::DelayLine;
use crate::dsp::shaper::Curve;
use crate::dsp::slot::Effect;
use crate::dsp::smooth::Smooth;
use crate::dsp::svf::{BUTTERWORTH_Q, Coefficients, Svf};
use crate::dsp::{Frame, db_to_gain, keep, lerp};

/// Below this the drum plays, above it the horn.
const CROSSOVER_HZ: f32 = 800.0;
/// Turns a second, slow (chorale) and fast (tremolo), for the horn and the drum.
const HORN_HZ: [f32; 2] = [0.83, 6.7];
const DRUM_HZ: [f32; 2] = [0.7, 5.9];
/// How much longer than the light horn the heavy drum takes to change speed.
const DRUM_RAMP: f32 = 5.0;
/// At full depth: how far the horn's mouth swings towards and away from a microphone, in seconds
/// of sound travel, and how much louder and quieter it gets.
const HORN_SWING_SECONDS: f32 = 0.000_5;
const HORN_LOUDNESS: f32 = 0.6;
const DRUM_SWING_SECONDS: f32 = 0.000_2;
const DRUM_LOUDNESS: f32 = 0.35;
/// The delay the swing moves around, so it never reaches zero.
const CENTRE_SECONDS: f32 = 0.002;
/// How much of the changes in loudness a distant microphone misses.
const DISTANCE_EVENS: f32 = 0.65;
/// What a distant microphone also hears of the horn from the walls of the cabinet: how much later,
/// how much further round it left the horn, in turns, and how loud.
const REFLECTIONS: [(f32, f32, f32); 2] = [(0.001_9, 0.37, 0.4), (0.003_7, 0.68, 0.25)];
/// The drive from which on all of the sound goes through the tube stage.
const FULL_DRIVE_DB: f32 = 6.0;
/// How much of the drive the level behind the tube stage takes back, in shares of its dB. The rest
/// makes up for the peaks it rounds off, so chords stay about as loud.
const TAKEN_BACK: f32 = 0.85;

#[derive(Clone, Copy, PartialEq)]
pub enum RotarySpeed {
    Slow,
    Fast,
    /// Both come to a halt.
    Brake,
}

#[derive(Clone)]
pub struct RotarySettings {
    pub speed: RotarySpeed,
    /// How long the horn takes to change speed.
    pub ramp_ms: f32,
    /// Into the tube amplifier in front of the crossover. Clean at 0.
    pub drive_db: f32,
    /// Of the microphones, from right at the cabinet (0) to further into the room (1).
    pub distance: f32,
    /// From both microphones in one place (0) to opposite sides of the cabinet (1).
    pub spread: f32,
    pub depth: f32,
    pub mix: f32,
}

/// How the microphones hear a rotor.
#[derive(Clone, Copy)]
struct Hearing {
    /// How far it swings towards them and away, in samples.
    swing: f32,
    loudness: f32,
    /// In turns.
    apart: f32,
    /// How much of the reflections they hear.
    reflections: f32,
}

/// One spinning speaker heard by two microphones.
struct Rotor {
    line: DelayLine,
    phase: f32,
    speed: f32,
}

impl Rotor {
    fn new(sample_rate: f32) -> Self {
        let reflected = REFLECTIONS[1].0;
        let longest = (CENTRE_SECONDS + HORN_SWING_SECONDS + reflected) * sample_rate + 2.0;
        Self { line: DelayLine::new(longest as usize), phase: 0.0, speed: 0.0 }
    }

    /// Left and right, for one sample of input.
    fn process(&mut self, input: f32, sample_rate: f32, hearing: Hearing) -> Frame {
        self.line.push(input);
        self.phase = (self.phase + self.speed / sample_rate).fract();
        let centre = CENTRE_SECONDS * sample_rate;
        [0.0, hearing.apart].map(|place| {
            // Facing a microphone it is nearer and louder.
            let hear = |late: f32, turned: f32| {
                let facing = ((self.phase + place + turned) * TAU).sin();
                let delay = centre + late * sample_rate - hearing.swing * facing;
                (1.0 + hearing.loudness * facing) * self.line.read_between(delay)
            };
            let mut heard = hear(0.0, 0.0);
            if hearing.reflections > 0.0 {
                for (late, turned, level) in REFLECTIONS {
                    heard += hearing.reflections * level * hear(late, turned);
                }
            }
            heard
        })
    }
}

/// A rotating speaker cabinet with its amplifier: a horn for the highs and a drum for the lows,
/// each spinning, which sweeps the pitch a little and the loudness a lot, and moves the sound from
/// side to side.
pub struct Rotary {
    sample_rate: f32,
    crossover: Coefficients,
    filter: Svf,
    horn: Rotor,
    drum: Rotor,
    tube: Curve,
    drive: Smooth,
    makeup: Smooth,
    /// How much of the sound goes through the tube stage.
    driven: Smooth,
    distance: Smooth,
    spread: Smooth,
    depth: Smooth,
    mix: Smooth,
    started: bool,
}

impl Rotary {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            crossover: Coefficients::low_pass(sample_rate, CROSSOVER_HZ, BUTTERWORTH_Q),
            filter: Svf::default(),
            horn: Rotor::new(sample_rate),
            drum: Rotor::new(sample_rate),
            tube: Curve::default(),
            drive: Smooth::new(sample_rate, 20.0),
            makeup: Smooth::new(sample_rate, 20.0),
            driven: Smooth::new(sample_rate, 20.0),
            distance: Smooth::new(sample_rate, 50.0),
            spread: Smooth::new(sample_rate, 50.0),
            depth: Smooth::new(sample_rate, 50.0),
            mix: Smooth::new(sample_rate, 20.0),
            started: false,
        }
    }
}

impl Effect for Rotary {
    type Settings = RotarySettings;

    fn process(&mut self, settings: &RotarySettings, frames: &mut [Frame]) {
        let rate = self.sample_rate;
        let (horn_target, drum_target) = match settings.speed {
            RotarySpeed::Slow => (HORN_HZ[0], DRUM_HZ[0]),
            RotarySpeed::Fast => (HORN_HZ[1], DRUM_HZ[1]),
            RotarySpeed::Brake => (0.0, 0.0),
        };
        let horn_ramp = keep(rate, settings.ramp_ms);
        let drum_ramp = keep(rate, DRUM_RAMP * settings.ramp_ms);
        // Switched on, it is already turning at the chosen speed.
        if !self.started {
            self.horn.speed = horn_target;
            self.drum.speed = drum_target;
            self.started = true;
        }
        self.drive.set(db_to_gain(settings.drive_db));
        self.makeup.set(db_to_gain(-TAKEN_BACK * settings.drive_db));
        self.driven.set((settings.drive_db / FULL_DRIVE_DB).min(1.0));
        self.distance.set(settings.distance);
        self.spread.set(settings.spread);
        self.depth.set(settings.depth);
        self.mix.set(settings.mix);

        for frame in frames {
            self.horn.speed = horn_target + horn_ramp * (self.horn.speed - horn_target);
            self.drum.speed = drum_target + drum_ramp * (self.drum.speed - drum_target);
            let (drive, makeup) = (self.drive.next(), self.makeup.next());
            let driven = self.driven.next();
            let (distance, spread) = (self.distance.next(), self.spread.next());
            let (depth, mix) = (self.depth.next(), self.mix.next());
            let mut mono = 0.5 * (frame[0] + frame[1]);
            if driven > 0.0 {
                mono = lerp(mono, makeup * self.tube.process(drive * mono), driven);
            }
            let low = self.filter.process(&self.crossover, mono);
            let high = mono - low;
            let evened = depth * (1.0 - DISTANCE_EVENS * distance);
            let hearing = |swing_seconds: f32, loudness: f32, reflections: f32| Hearing {
                swing: depth * swing_seconds * rate,
                loudness: evened * loudness,
                apart: 0.5 * spread,
                reflections,
            };
            let for_horn = hearing(HORN_SWING_SECONDS, HORN_LOUDNESS, distance);
            let horn = self.horn.process(high, rate, for_horn);
            let drum =
                self.drum.process(low, rate, hearing(DRUM_SWING_SECONDS, DRUM_LOUDNESS, 0.0));
            for ((sample, horn), drum) in frame.iter_mut().zip(horn).zip(drum) {
                *sample = lerp(*sample, horn + drum, mix);
            }
        }
    }

    fn reset(&mut self) {
        self.filter = Svf::default();
        self.horn.line.clear();
        self.drum.line.clear();
        self.started = false;
        self.tube = Curve::default();
        for smooth in [
            &mut self.drive,
            &mut self.makeup,
            &mut self.driven,
            &mut self.distance,
            &mut self.spread,
            &mut self.depth,
            &mut self.mix,
        ] {
            smooth.reset();
        }
    }
}
