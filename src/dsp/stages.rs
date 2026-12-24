use super::Frame;
use super::acoustic::Acoustic;
use super::amp::Amp;
use super::cabinet::Cabinet;
use super::chorus::Chorus;
use super::compressor::Compressor;
use super::crusher::Crusher;
use super::delay::Delay;
use super::drive::Drive;
use super::eq::Eq as Equalizer;
use super::filter::Filter;
use super::flanger::Flanger;
use super::gate::Gate;
use super::glitch::Glitch;
use super::layer::LayerSettings;
use super::octaver::Octaver;
use super::phaser::Phaser;
use super::pitch::{Autotune, PitchShifter};
use super::pump::Pump;
use super::reverb::Reverb;
use super::ring_mod::RingMod;
use super::rotary::Rotary;
use super::saturation::Saturation;
use super::sequencer::Sequencer;
use super::slot::{AnySlot, Effect, Slot, mix_of};
use super::split::{Return, Split};
use super::subchain::Mix;
use super::sustainer::Sustainer;
use super::swell::Swell;
use super::synth_filter::SynthFilter;
use super::synth_voice::SynthVoice;
use super::trance_gate::TranceGate;
use super::tremolo::Tremolo;
use super::vocoder::Vocoder;
use super::wah::Wah;
use super::width::Width;

/// Declares every effect that can move within the chain, in the default order, and what is done
/// to each of them alike.
macro_rules! stages {
    ($($stage:ident $slot:ident: $effect:ty,)*) => {
        /// An effect that can move within the chain.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Stage {
            $($stage,)*
        }

        impl Stage {
            /// The default order.
            pub const ALL: [Stage; [$(Stage::$stage),*].len()] = [$(Stage::$stage),*];
        }

        pub struct Slots {
            $(pub $slot: Slot<$effect>,)*
        }

        impl Slots {
            pub fn new(sample_rate: f32) -> Self {
                Self { $($slot: Slot::new(sample_rate, <$effect>::new(sample_rate)),)* }
            }

            /// Runs one effect, which fades out while it is `held` off. `alone` leaves out its mix.
            pub fn process(
                &mut self,
                stage: Stage,
                held: bool,
                alone: bool,
                settings: &LayerSettings,
                frames: &mut [Frame],
            ) {
                match stage {
                    $(Stage::$stage => {
                        let (on, settings) = &settings.$slot;
                        let on = *on && !held;
                        if alone {
                            self.$slot.process_alone(on, settings, frames);
                        } else {
                            self.$slot.process(on, settings, frames);
                        }
                    })*
                }
            }

            pub fn latency(&self, stage: Stage, settings: &LayerSettings) -> usize {
                match stage {
                    $(Stage::$stage => self.$slot.latency(settings.$slot.0, &settings.$slot.1),)*
                }
            }

            pub fn get(&self, stage: Stage) -> &dyn AnySlot {
                match stage {
                    $(Stage::$stage => &self.$slot,)*
                }
            }

            pub fn get_mut(&mut self, stage: Stage) -> &mut dyn AnySlot {
                match stage {
                    $(Stage::$stage => &mut self.$slot,)*
                }
            }
        }

        /// The settings of any one effect.
        pub enum EffectSettings {
            $($stage(<$effect as Effect>::Settings),)*
        }

        impl EffectSettings {
            pub fn mix(&self) -> Option<Mix> {
                match self {
                    $(Self::$stage(settings) => mix_of::<$effect>(settings),)*
                }
            }
        }

        /// A slot of its own for a copy of any one effect.
        pub enum CopySlot {
            $($stage(Box<Slot<$effect>>),)*
        }

        impl CopySlot {
            pub fn new(stage: Stage, sample_rate: f32) -> Self {
                match stage {
                    $(Stage::$stage => {
                        let effect = <$effect>::new(sample_rate);
                        Self::$stage(Box::new(Slot::new(sample_rate, effect)))
                    })*
                }
            }

            /// Settings of another effect leave the sound as it is. `alone` leaves out its mix.
            pub fn process(
                &mut self,
                on: bool,
                alone: bool,
                settings: &EffectSettings,
                frames: &mut [Frame],
            ) {
                match (self, settings) {
                    $((Self::$stage(slot), EffectSettings::$stage(settings)) => {
                        if alone {
                            slot.process_alone(on, settings, frames);
                        } else {
                            slot.process(on, settings, frames);
                        }
                    })*
                    _ => debug_assert!(false, "settings of another effect"),
                }
            }

            pub fn latency(&self, on: bool, settings: &EffectSettings) -> usize {
                match (self, settings) {
                    $((Self::$stage(slot), EffectSettings::$stage(settings)) => {
                        slot.latency(on, settings)
                    })*
                    _ => 0,
                }
            }

            pub fn get(&self) -> &dyn AnySlot {
                match self {
                    $(Self::$stage(slot) => &**slot,)*
                }
            }

            pub fn get_mut(&mut self) -> &mut dyn AnySlot {
                match self {
                    $(Self::$stage(slot) => &mut **slot,)*
                }
            }
        }

        impl LayerSettings {
            pub fn is_on(&self, stage: Stage) -> bool {
                match stage {
                    $(Stage::$stage => self.$slot.0,)*
                }
            }

            /// The mix of the first of an effect, if it has one.
            pub fn mix(&self, stage: Stage) -> Option<Mix> {
                match stage {
                    $(Stage::$stage => mix_of::<$effect>(&self.$slot.1),)*
                }
            }

            /// Replaces the switch and settings of the first of an effect.
            pub fn set(&mut self, on: bool, settings: EffectSettings) {
                match settings {
                    $(EffectSettings::$stage(settings) => self.$slot = (on, settings),)*
                }
            }
        }
    };
}

stages! {
    Gate gate: Gate,
    Filter filter: Filter,
    Eq eq: Equalizer,
    Compressor compressor: Compressor,
    Sustainer sustainer: Sustainer,
    Octaver octaver: Octaver,
    Wah wah: Wah,
    Drive drive: Drive,
    Saturation saturation: Saturation,
    Crusher crusher: Crusher,
    Amp amp: Amp,
    Cabinet cabinet: Cabinet,
    Pitch pitch: PitchShifter,
    Sequencer sequencer: Sequencer,
    SynthVoice synth_voice: SynthVoice,
    Swell swell: Swell,
    Vocoder vocoder: Vocoder,
    SynthFilter synth_filter: SynthFilter,
    RingMod ring_mod: RingMod,
    Chorus chorus: Chorus,
    Flanger flanger: Flanger,
    Phaser phaser: Phaser,
    Tremolo tremolo: Tremolo,
    Rotary rotary: Rotary,
    TranceGate trance_gate: TranceGate,
    Glitch glitch: Glitch,
    Delay delay: Delay,
    Reverb reverb: Reverb,
    Pump pump: Pump,
    Width width: Width,
    Split split: Split,
    Return rejoin: Return,
    Autotune autotune: Autotune,
    Acoustic acoustic: Acoustic,
}
