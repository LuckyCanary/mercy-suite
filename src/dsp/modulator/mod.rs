//! Chorus, flanger, phaser and rotary speaker: one effect that moves the sound, with a type.

mod chorus;
mod flanger;
mod phaser;
mod rotary;

use super::slot::{Effect, Fader};
use super::{BLOCK, Frame, lerp};
use chorus::Chorus;
pub use chorus::{ChorusKind, ChorusSettings};
use flanger::Flanger;
pub use flanger::{FlangerKind, FlangerSettings};
use phaser::Phaser;
pub use phaser::{PhaserKind, PhaserSettings};
use rotary::Rotary;
pub use rotary::{RotarySettings, RotarySpeed};

#[derive(Clone)]
pub enum ModulatorSettings {
    Chorus(ChorusSettings),
    Flanger(FlangerSettings),
    Phaser(PhaserSettings),
    Rotary(RotarySettings),
}

impl ModulatorSettings {
    /// Whether one can go on from the other without a break.
    fn is_same_type(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Chorus(a), Self::Chorus(b)) => a.kind == b.kind,
            (Self::Flanger(a), Self::Flanger(b)) => a.kind == b.kind,
            (Self::Phaser(a), Self::Phaser(b)) => a.kind == b.kind,
            (Self::Rotary(_), Self::Rotary(_)) => true,
            _ => false,
        }
    }
}

pub struct Modulator {
    chorus: Chorus,
    flanger: Flanger,
    phaser: Phaser,
    rotary: Rotary,
    /// What is heard, which after a change of type is the old one until it has faded out.
    playing: Option<ModulatorSettings>,
    fader: Fader,
}

impl Modulator {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            chorus: Chorus::new(sample_rate),
            flanger: Flanger::new(sample_rate),
            phaser: Phaser::new(sample_rate),
            rotary: Rotary::new(sample_rate),
            playing: None,
            fader: Fader::new(sample_rate),
        }
    }

    fn forget_sound(&mut self) {
        self.chorus.reset();
        self.flanger.reset();
        self.phaser.reset();
        self.rotary.reset();
    }
}

impl Effect for Modulator {
    type Settings = ModulatorSettings;
    const REPEATS: bool = true;

    /// A rotary speaker is a blend of two sounds that are much alike, the others of two that
    /// aren't.
    fn even_power(settings: &ModulatorSettings) -> bool {
        !matches!(settings, ModulatorSettings::Rotary(_))
    }

    fn mix(settings: &mut ModulatorSettings) -> Option<&mut f32> {
        Some(match settings {
            ModulatorSettings::Chorus(settings) => &mut settings.mix,
            ModulatorSettings::Flanger(settings) => &mut settings.mix,
            ModulatorSettings::Phaser(settings) => &mut settings.mix,
            ModulatorSettings::Rotary(settings) => &mut settings.mix,
        })
    }

    fn process(&mut self, settings: &ModulatorSettings, frames: &mut [Frame]) {
        let goes_on = self.playing.as_ref().is_none_or(|playing| playing.is_same_type(settings));
        self.fader.set(goes_on);
        if goes_on {
            self.playing = Some(settings.clone());
        } else if self.fader.is_off() {
            self.forget_sound();
            self.playing = Some(settings.clone());
            self.fader.set(true);
        }

        let fades = !self.fader.is_fully_on();
        let mut before = [[0.0; 2]; BLOCK];
        let mut amounts = [1.0; BLOCK];
        if fades {
            before[..frames.len()].copy_from_slice(frames);
            for (frame, amount) in frames.iter_mut().zip(&mut amounts) {
                // What goes in fades too, or the first echo of the new type would click.
                *amount = self.fader.next();
                *frame = frame.map(|sample| sample * *amount);
            }
        }
        match self.playing.as_ref().unwrap_or(settings) {
            ModulatorSettings::Chorus(settings) => self.chorus.process(settings, frames),
            ModulatorSettings::Flanger(settings) => self.flanger.process(settings, frames),
            ModulatorSettings::Phaser(settings) => self.phaser.process(settings, frames),
            ModulatorSettings::Rotary(settings) => self.rotary.process(settings, frames),
        }
        if fades {
            for ((frame, before), amount) in frames.iter_mut().zip(before).zip(amounts) {
                *frame = [0, 1].map(|side| lerp(before[side], frame[side], amount));
            }
        }
    }

    fn reset(&mut self) {
        self.forget_sound();
        self.playing = None;
        self.fader.reset();
    }

    fn latency(&self, settings: &ModulatorSettings) -> usize {
        match settings {
            ModulatorSettings::Flanger(settings) => self.flanger.latency(settings),
            _ => 0,
        }
    }

    fn longest_latency(&self) -> usize {
        self.flanger.longest_latency()
    }

    fn align(&mut self, phase: f32) {
        self.chorus.align(phase);
        self.flanger.align(phase);
        self.phaser.align(phase);
    }
}
