//! Roughly what the effects cost, for telling what is heavy and what still fits. Only how the
//! numbers compare matters, as the load the plugin measures says how fast a computer is.

use crate::dsp::Stage;
use crate::files::Status;
use crate::params::{EightfoldParams, LayerParams, Link};

/// Of the plugin without any effects, in percent of a core like all others here.
pub const EMPTY: f32 = 0.4;
/// Of a typical capture in both channels, from the test `capture_cost`.
pub const CAPTURE: f32 = 32.0;
const SPEAKER: f32 = 1.3;

/// From the test `copy_cost`.
pub fn of_stage(stage: Stage) -> f32 {
    match stage {
        Stage::Amp => 7.2,
        Stage::Acoustic => 4.0,
        Stage::Drive | Stage::Saturation => 3.0,
        Stage::Pitch | Stage::Vocoder | Stage::Reverb => 2.2,
        Stage::Sequencer | Stage::SynthVoice => 1.8,
        Stage::Octaver | Stage::Sustainer | Stage::Autotune => 1.3,
        Stage::Gate | Stage::Chorus | Stage::Rotary => 0.5,
        Stage::Cabinet | Stage::Delay | Stage::Flanger => 0.4,
        Stage::Filter
        | Stage::Eq
        | Stage::Compressor
        | Stage::Wah
        | Stage::Crusher
        | Stage::Swell
        | Stage::SynthFilter
        | Stage::RingMod
        | Stage::Phaser
        | Stage::Tremolo
        | Stage::TranceGate
        | Stage::Glitch
        | Stage::Pump
        | Stage::Width
        | Stage::Split
        | Stage::Return => 0.2,
    }
}

/// Of an effect while it is on, with the files it plays.
pub fn of(link: &Link, layer: &LayerParams) -> f32 {
    let plays = |status| matches!(status, Status::Ready | Status::Loading);
    let files = link.files(layer).iter().filter(|file| plays(file.status())).count();
    match link.stage() {
        Stage::Amp if files > 0 => CAPTURE,
        stage => of_stage(stage) + files as f32 * SPEAKER,
    }
}

/// Every effect that plays with its layer and the holder of its subchain, the heaviest first.
pub fn playing(params: &EightfoldParams) -> Vec<(usize, Link, f32)> {
    let mut all = Vec::new();
    for (index, layer) in params.layers.iter().enumerate() {
        if !layer.mix.on.value() {
            continue;
        }
        let links = params.links(index).into_iter();
        let on = links.filter(|link| {
            let subchain = params.subchain_with(index, link);
            link.switch(layer).value()
                && subchain.is_none_or(|subchain| subchain.holder.switch(layer).value())
                && !params.is_left_out(index, link)
        });
        all.extend(on.map(|link| {
            let cost = of(&link, layer);
            (index, link, cost)
        }));
    }
    all.sort_by(|a, b| b.2.total_cmp(&a.2));
    all
}

pub fn of_all(params: &EightfoldParams) -> f32 {
    EMPTY + playing(params).iter().map(|(.., cost)| cost).sum::<f32>()
}
