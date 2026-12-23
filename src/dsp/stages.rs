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
use super::pitch::PitchShifter;
use super::pump::Pump;
use super::reverb::Reverb;
use super::ring_mod::RingMod;
use super::rotary::Rotary;
use super::saturation::Saturation;
use super::sequencer::Sequencer;
use super::slot::Slot;
use super::sustainer::Sustainer;
use super::swell::Swell;
use super::synth_filter::SynthFilter;
use super::synth_voice::SynthVoice;
use super::trance_gate::TranceGate;
use super::tremolo::Tremolo;
use super::vocoder::Vocoder;
use super::wah::Wah;
use super::width::Width;
use super::{Frame, Order};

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

            /// Runs one effect, which fades out while it is `held` off.
            pub fn process(
                &mut self,
                stage: Stage,
                held: bool,
                settings: &LayerSettings,
                frames: &mut [Frame],
            ) {
                match stage {
                    $(Stage::$stage => {
                        let (on, settings) = &settings.$slot;
                        self.$slot.process(*on && !held, settings, frames);
                    })*
                }
            }

            pub fn is_off(&self, stage: Stage) -> bool {
                match stage {
                    $(Stage::$stage => self.$slot.is_off(),)*
                }
            }

            pub fn switch_off(&mut self) {
                $(self.$slot.switch_off();)*
            }

            pub fn reset(&mut self) {
                $(self.$slot.reset();)*
            }
        }

        impl LayerSettings {
            fn is_on(&self, stage: Stage) -> bool {
                match stage {
                    $(Stage::$stage => self.$slot.0,)*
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
}

/// Which effects, by their index in [`Stage::ALL`], have to move to turn `from` into `to`. The
/// rest already follow each other in the right order. Those that are switched on stay in place
/// where possible, since moving one interrupts it.
pub fn moving(from: &Order, to: &Order, settings: &LayerSettings) -> [bool; Stage::ALL.len()] {
    const COUNT: usize = Stage::ALL.len();
    let mut place = [0; COUNT];
    for (index, stage) in to.iter().enumerate() {
        place[*stage as usize] = index;
    }
    // The heaviest run of effects whose places rise, by the effect it ends with.
    let mut weights = [0; COUNT];
    let mut previous = [None; COUNT];
    let mut last = 0;
    for (end, stage) in from.iter().enumerate() {
        let before = (0..end)
            .filter(|earlier| place[from[*earlier] as usize] < place[*stage as usize])
            .max_by_key(|earlier| weights[*earlier]);
        let own = if settings.is_on(*stage) { COUNT } else { 1 };
        weights[end] = own + before.map_or(0, |before| weights[before]);
        previous[end] = before;
        if weights[end] > weights[last] {
            last = end;
        }
    }
    let mut moving = [true; COUNT];
    let mut kept = Some(last);
    while let Some(index) = kept {
        moving[from[index] as usize] = false;
        kept = previous[index];
    }
    moving
}
