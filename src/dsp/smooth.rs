/// Glides towards its target so knob movements don't click.
pub struct Smooth {
    value: f32,
    target: f32,
    keep: f32,
    primed: bool,
}

impl Smooth {
    pub fn new(sample_rate: f32, milliseconds: f32) -> Self {
        Self {
            value: 0.0,
            target: 0.0,
            keep: (-1000.0 / (milliseconds * sample_rate)).exp(),
            primed: false,
        }
    }

    /// The first target after a [`reset`](Self::reset) is taken over at once.
    pub fn set(&mut self, target: f32) {
        self.target = target;
        if !self.primed {
            self.value = target;
            self.primed = true;
        }
    }

    pub fn next(&mut self) -> f32 {
        self.glide(self.keep)
    }

    /// Moves on by a whole run of frames.
    pub fn advance(&mut self, frames: usize) -> f32 {
        self.glide(self.keep.powi(frames as i32))
    }

    pub fn is_settled(&self) -> bool {
        self.value == self.target
    }

    pub fn reset(&mut self) {
        self.primed = false;
    }

    fn glide(&mut self, keep: f32) -> f32 {
        let distance = self.value - self.target;
        self.value = if distance.abs() < 1e-5 * (1.0 + self.target.abs()) {
            self.target
        } else {
            self.target + distance * keep
        };
        self.value
    }
}
