//! A split sends the sound down a path of its own beside the chain: its subchain. Both go on side
//! by side until the next return, or the end of the layer, where they are added up again.

use super::delay_line::{DelayLine, Tap};
use super::run::EffectId;
use super::slot::Effect;
use super::smooth::Smooth;
use super::{BLOCK, Frame, db_to_gain};

#[derive(Clone)]
pub struct SplitSettings {
    /// From 0, only the chain, over 0.5, as much of both, to 1, only the path.
    pub mix: f32,
    /// Moves the chain and the path to opposite sides. At 1 the path is all the way right, at -1
    /// all the way left.
    pub spread: f32,
}

/// Leaves the sound as it is. What it does takes the effects after it, so the layer does that with
/// the [`Path`] in its [`Group`](super::subchain::Group).
pub struct Split;

impl Split {
    pub fn new(_sample_rate: f32) -> Self {
        Self
    }
}

impl Effect for Split {
    type Settings = SplitSettings;

    fn mix(settings: &mut SplitSettings) -> Option<&mut f32> {
        Some(&mut settings.mix)
    }

    fn process(&mut self, _settings: &SplitSettings, _frames: &mut [Frame]) {}

    fn reset(&mut self) {}
}

#[derive(Clone)]
pub struct ReturnSettings {
    /// Brings back only the path split off last, and leaves the others to later returns.
    pub last_only: bool,
    pub level_db: f32,
}

/// Where paths come back, which the layer sees to. The level is that of the sum.
pub struct Return {
    level: Smooth,
}

impl Return {
    pub fn new(sample_rate: f32) -> Self {
        Self { level: Smooth::new(sample_rate, 20.0) }
    }
}

impl Effect for Return {
    type Settings = ReturnSettings;

    fn process(&mut self, settings: &ReturnSettings, frames: &mut [Frame]) {
        self.level.set(db_to_gain(settings.level_db));
        for frame in frames {
            let level = self.level.next();
            *frame = frame.map(|sample| sample * level);
        }
    }

    fn reset(&mut self) {
        self.level.reset();
    }
}

/// What a split sent down its path, until it is back.
pub struct Path {
    pub frames: [Frame; BLOCK],
    /// The return it comes back at, or None for the end of the layer. It only changes while the
    /// path is silent.
    pub joins: Option<EffectId>,
    /// Its place in the order while it is on its way.
    pub open: Option<usize>,
    /// How late its sound is by now.
    pub late: usize,
    lines: [DelayLine; 2],
    wait: Tap,
    spread: Smooth,
    /// Lets the first sound into the lines slowly, or it would come out of them with a click.
    enter: f32,
    step: f32,
}

impl Path {
    pub fn new(longest: usize, sample_rate: f32) -> Self {
        Self {
            frames: [[0.0; 2]; BLOCK],
            joins: None,
            open: None,
            late: 0,
            lines: std::array::from_fn(|_| DelayLine::new(longest)),
            wait: Tap::new(sample_rate),
            spread: Smooth::new(sample_rate, 20.0),
            enter: 0.0,
            step: 1000.0 / (20.0 * sample_rate),
        }
    }

    pub fn move_into(&mut self, longer: &mut Self) {
        for (own, longer) in self.lines.iter_mut().zip(&mut longer.lines) {
            own.move_into(longer);
        }
    }

    pub fn spread(&mut self, spread: f32) {
        self.spread.set(spread);
    }

    /// The next of its frames, `wait` samples later, and the gains of the chain and the path on
    /// both sides.
    pub fn next(&mut self, index: usize, wait: usize) -> (Frame, [Frame; 2]) {
        self.wait.advance(wait);
        self.enter = (self.enter + self.step).min(1.0);
        for (line, sample) in self.lines.iter_mut().zip(self.frames[index]) {
            line.push(sample * self.enter);
        }
        let sides = |pan: f32| [(1.0 - pan).min(1.0), (1.0 + pan).min(1.0)];
        let spread = self.spread.next();
        (self.lines.each_ref().map(|line| self.wait.read(line)), [sides(-spread), sides(spread)])
    }

    /// For a sound that starts along with the path.
    pub fn start_over(&mut self) {
        self.forget();
        self.enter = 1.0;
    }

    pub fn forget(&mut self) {
        self.lines.iter_mut().for_each(DelayLine::clear);
        self.wait.reset();
        self.spread.reset();
        self.enter = 0.0;
    }
}
