//! A subchain is made of the copies that belong to one effect, their holder. They work on nothing
//! but its sound, which is then blended with what went into it.

use std::sync::Arc;

use super::delay_line::{DelayLine, Tap};
use super::run::EffectId;
use super::slot::Fader;
use super::smooth::Smooth;
use super::split::{Path, SplitSettings};
use super::{Frame, lerp, mix_gains};

/// Where the blend comes from for holders without a mix of their own. The audio thread reads it for
/// every block, so that must neither wait nor allocate.
pub trait Amount: Send + Sync {
    /// From 0 to 1.
    fn get(&self) -> f32;
}

/// An effect's own mix.
#[derive(Clone, Copy)]
pub struct Mix {
    pub amount: f32,
    /// Whether it keeps the power even, rather than the sum: see [`mix_gains`].
    pub even_power: bool,
}

/// What a layer keeps for a holder. It stays when the subchain is emptied, so that the holder can
/// take its mix back without a click.
pub struct Group {
    pub holder: EffectId,
    amount: Arc<dyn Amount>,
    fader: Fader,
    blend: Smooth,
    even_power: bool,
    /// What goes into the holder, which has to wait for what comes out of the subchain.
    dry: [DelayLine; 2],
    wait: Tap,
    /// Lets the first sound into the lines slowly, or it would come out of them with a click.
    enter: f32,
    step: f32,
    /// For a split, whose subchain is a path beside the effects that follow it.
    pub path: Option<Box<Path>>,
}

impl Group {
    /// For a holder and subchain that delay the sound by up to `longest` samples.
    pub fn new(
        holder: EffectId,
        amount: Arc<dyn Amount>,
        longest: usize,
        sample_rate: f32,
    ) -> Self {
        let mut blend = Smooth::new(sample_rate, 20.0);
        // Until now the holder mixed for itself, and it lets go of that just as slowly.
        blend.set(1.0);
        Self {
            holder,
            amount,
            fader: Fader::new(sample_rate),
            blend,
            even_power: false,
            dry: std::array::from_fn(|_| DelayLine::new(longest)),
            wait: Tap::new(sample_rate),
            enter: 0.0,
            step: 1000.0 / (20.0 * sample_rate),
            path: None,
        }
    }

    /// For a split, with up to `longest` samples of delay until its path is back.
    pub fn new_split(
        holder: EffectId,
        amount: Arc<dyn Amount>,
        longest: usize,
        sample_rate: f32,
    ) -> Self {
        let mut group = Self::new(holder, amount, longest, sample_rate);
        // The sound goes on without the path at first, which then fades in.
        group.fader.switch_off();
        group.blend.reset();
        group.enter = 1.0;
        group.path = Some(Box::new(Path::new(longest, sample_rate)));
        group
    }

    /// Takes over the longer lines and the blend of a newer one, and leaves its own there.
    pub fn renew(&mut self, newer: &mut Self) {
        for (own, longer) in self.dry.iter_mut().zip(&mut newer.dry) {
            own.move_into(longer);
        }
        if let (Some(own), Some(longer)) = (&mut self.path, &mut newer.path) {
            own.move_into(longer);
        }
        std::mem::swap(&mut self.amount, &mut newer.amount);
    }

    /// Whether anything of the holder and its subchain is heard in the next block.
    pub fn switch(&mut self, on: bool) -> bool {
        self.fader.set(on);
        !self.fader.is_off()
    }

    pub fn is_off(&self) -> bool {
        self.fader.is_off()
    }

    /// Adds the path of a split to the sound it left, which is `late` samples late by now. The
    /// earlier of the two waits for the other. Returns how late the sum is.
    pub fn rejoin(&mut self, settings: &SplitSettings, late: usize, frames: &mut [Frame]) -> usize {
        let Some(mut path) = self.path.take() else { return late };
        path.open = None;
        let together = if self.is_off() {
            self.pass(frames);
            late
        } else {
            let together = late.max(path.late);
            self.blend.set(settings.mix);
            path.spread(settings.spread);
            for (index, frame) in frames.iter_mut().enumerate() {
                let blend = self.blend.next();
                let on = self.fader.next();
                self.wait.advance(together - late);
                self.push(*frame);
                let (sent, [stays, goes]) = path.next(index, together - path.late);
                for (side, sample) in frame.iter_mut().enumerate() {
                    let chain = self.wait.read(&self.dry[side]);
                    let sum = (1.0 - blend) * stays[side] * chain + blend * goes[side] * sent[side];
                    *sample = lerp(chain, sum, on);
                }
            }
            together
        };
        self.path = Some(path);
        together
    }

    /// Keeps up with the sound while the holder is off.
    pub fn pass(&mut self, frames: &[Frame]) {
        for frame in frames {
            self.push(*frame);
        }
    }

    /// Blends what came out, `latency` samples late, with what went in. `mix` is that of the
    /// holder, if it has one, and an empty subchain leaves the mixing to the holder.
    pub fn blend(
        &mut self,
        is_empty: bool,
        mix: Option<Mix>,
        latency: usize,
        before: &[Frame],
        frames: &mut [Frame],
    ) {
        if is_empty {
            self.blend.set(1.0);
        } else {
            let mix = mix.unwrap_or_else(|| Mix { amount: self.amount.get(), even_power: false });
            self.blend.set(mix.amount);
            self.even_power = mix.even_power;
        }
        for (frame, before) in frames.iter_mut().zip(before) {
            let blend = self.blend.next();
            let (dry, wet) = if self.even_power { mix_gains(blend) } else { (1.0 - blend, blend) };
            let on = self.fader.next();
            self.wait.advance(latency);
            self.push(*before);
            for (sample, line) in frame.iter_mut().zip(&self.dry) {
                let before = self.wait.read(line);
                *sample = lerp(before, dry * before + wet * *sample, on);
            }
        }
    }

    fn push(&mut self, frame: Frame) {
        self.enter = (self.enter + self.step).min(1.0);
        for (line, sample) in self.dry.iter_mut().zip(frame) {
            line.push(sample * self.enter);
        }
    }

    pub fn switch_off(&mut self) {
        self.fader.switch_off();
        self.forget();
    }

    pub fn reset(&mut self) {
        self.fader.reset();
        self.forget();
    }

    fn forget(&mut self) {
        self.blend.reset();
        self.wait.reset();
        self.enter = 1.0;
        if let Some(path) = &mut self.path {
            path.start_over();
        }
        for line in &mut self.dry {
            line.clear();
        }
    }
}
