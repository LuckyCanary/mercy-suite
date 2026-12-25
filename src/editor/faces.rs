//! Which knobs and chips each effect shows, the same for the first of its kind and its copies.

use std::sync::Arc;

use nice_plug::prelude::{BoolParam, Param};

use super::controls::{Control, Origin};
use crate::dsp::Stage;
use crate::dsp::modulation::Source;
use crate::files::FileSlot;
use crate::modulation::{FollowerParams, LfoParams, MacroParams, NoteParams, source_name};
use crate::params::*;
use crate::triggers::{Action, Condition, TriggerParams};

/// The controls on one effect's card.
#[derive(Default)]
pub struct Face<'a> {
    pub knobs: Vec<Control<'a>>,
    /// Small switches, from the right of the title.
    pub chips: Vec<Control<'a>>,
    /// How many places behind the knobs stay free for something else.
    pub aside: usize,
    /// The files the effect plays, by what each is.
    pub files: Vec<(&'static str, &'a Arc<FileSlot>)>,
    /// Knobs that do nothing as things are, by their labels.
    pub idle: Vec<&'static str>,
}

impl<'a> Face<'a> {
    fn knob<P: Param>(mut self, label: &'static str, param: &'a P) -> Self {
        self.knobs.push(Control { label, setting: param.into(), origin: Origin::Minimum });
        self
    }

    fn centred_knob<P: Param>(mut self, label: &'static str, param: &'a P) -> Self {
        self.knobs.push(Control { label, setting: param.into(), origin: Origin::Centre });
        self
    }

    fn chip(mut self, label: &'static str, param: &'a BoolParam) -> Self {
        self.chips.push(Control { label, setting: param.into(), origin: Origin::Minimum });
        self
    }
}

macro_rules! faces {
    ($($stage:ident $effect:ident,)*) => {
        impl Link {
            pub fn face<'a>(&'a self, layer: &'a LayerParams) -> Face<'a> {
                match self {
                    $(Link::First(Stage::$stage) => $effect(&layer.$effect),)*
                    Link::Copy(knobs) => match &**knobs {
                        $(EffectParams::$stage(params) => $effect(params),)*
                    },
                }
            }
        }
    };
}

faces! {
    Gate gate,
    Eq eq,
    Compressor compressor,
    Sustainer sustainer,
    Wah wah,
    Drive drive,
    Crusher crusher,
    Amp amp,
    Cabinet cabinet,
    Pitch pitch,
    Sequencer sequencer,
    SynthVoice synth_voice,
    Swell swell,
    Vocoder vocoder,
    RingMod ring_mod,
    Modulator modulator,
    Tremolo tremolo,
    Glitch glitch,
    Delay delay,
    Reverb reverb,
    Width width,
    Split split,
    Return rejoin,
    Autotune autotune,
    Acoustic acoustic,
}

pub fn trim(params: &EightfoldParams) -> Face<'_> {
    let p = &params.trim;
    let face = Face::default()
        .chip("Follow my tempo", &params.tempo.follow)
        .centred_knob("Input gain", &p.gain)
        .centred_knob("Input", &p.input)
        .knob("Output", &p.output);
    Face { aside: 3, ..face }
}

/// The names of each layer's lowest and highest frequency.
const RANGE_NAMES: [[&str; 2]; crate::dsp::LAYERS] =
    [["1 lowest", "1 highest"], ["2 lowest", "2 highest"], ["3 lowest", "3 highest"]];

pub fn ranges(p: &EightfoldParams) -> Face<'_> {
    let mut face = Face { aside: 5, ..Face::default() };
    for (layer, [lowest, highest]) in p.layers.iter().zip(RANGE_NAMES) {
        face = face.knob(lowest, &layer.mix.lowest).knob(highest, &layer.mix.highest);
        if !layer.mix.on.value() {
            face.idle.extend([lowest, highest]);
        }
    }
    face
}

pub fn limiter(p: &LimiterParams) -> Face<'_> {
    Face::default()
        .chip("True peak", &p.true_peak)
        .knob("Gain", &p.gain)
        .knob("Ceiling", &p.ceiling)
        .knob("Release", &p.release)
}

pub fn auto_level(p: &AutoLevelParams) -> Face<'_> {
    let face =
        Face::default().chip("Lock", &p.lock).knob("Lowest", &p.lowest).knob("Highest", &p.highest);
    Face { aside: 2, ..face }
}

pub fn lfo(p: &LfoParams) -> Face<'_> {
    let face = Face::default().chip("Sync", &p.sync).knob("Shape", &p.shape);
    let face =
        if p.sync.value() { face.knob("Length", &p.length) } else { face.knob("Rate", &p.rate) };
    Face { aside: 2, ..face }
}

pub fn follower(p: &FollowerParams) -> Face<'_> {
    Face::default()
        .knob("Sensitivity", &p.sensitivity)
        .knob("Attack", &p.attack)
        .knob("Release", &p.release)
}

pub fn note(p: &NoteParams) -> Face<'_> {
    Face::default()
        .knob("Threshold", &p.threshold)
        .knob("Attack", &p.attack)
        .knob("Decay", &p.decay)
}

pub fn macros(p: &MacroParams) -> Face<'_> {
    let sources = Source::ALL.into_iter().skip(Source::Macro1 as usize);
    let knobs = sources.zip(p.all());
    knobs.fold(Face::default(), |face, (source, knob)| face.knob(source_name(source), knob))
}

pub fn trigger(p: &TriggerParams) -> Face<'_> {
    let when = p.when.value();
    let face = Face::default().knob("When", &p.when);
    let face = match when {
        Condition::Louder | Condition::Softer => face.knob("Level", &p.level).knob("Gap", &p.gap),
        Condition::Harder => face.knob("Harder by", &p.harder),
        Condition::Above => face.knob("Lowest", &p.low),
        Condition::Below => face.knob("Highest", &p.high),
        Condition::Between => face.knob("Lowest", &p.low).knob("Highest", &p.high),
        Condition::Faster | Condition::Slower => face.knob("Speed", &p.speed),
        Condition::Held | Condition::Silence => face.knob("After", &p.seconds),
        Condition::Song => face.knob("Last", &p.length).knob("Of every", &p.every),
    };
    let face = if when == Condition::Song {
        face
    } else {
        let face = face.knob("Stays on", &p.act);
        let face = match p.act.value() {
            Action::Time => face.knob("Time", &p.time),
            Action::Beats => face.knob("Length", &p.length),
            Action::While | Action::Toggle => face,
        };
        face.knob("Starts", &p.start).knob("Shortest", &p.shortest)
    };
    Face { aside: 3, ..face.knob("Fade", &p.fade).knob("Layer", &p.layer) }
}

fn gate(p: &GateParams) -> Face<'_> {
    Face { aside: 5, ..Face::default() }
        .knob("Threshold", &p.threshold)
        .knob("Close", &p.close)
        .knob("Ratio", &p.ratio)
        .knob("Range", &p.range)
        .knob("Attack", &p.attack)
        .knob("Hold", &p.hold)
        .knob("Release", &p.release)
        .knob("Key", &p.key)
}

fn eq(p: &EqParams) -> Face<'_> {
    // Two rows, the lows above the highs.
    let face = Face::default()
        .knob("Low cut", &p.low_cut)
        .knob("Low slope", &p.low_slope)
        .centred_knob("Low", &p.low)
        .knob("Low freq", &p.low_frequency)
        .centred_knob("Mid", &p.mid)
        .knob("Mid freq", &p.mid_frequency)
        .knob("Mid Q", &p.mid_q)
        .knob("Resonance", &p.resonance)
        .knob("High cut", &p.high_cut)
        .knob("High slope", &p.high_slope)
        .centred_knob("High", &p.high)
        .knob("High freq", &p.high_frequency)
        .centred_knob("Mid 2", &p.second_mid)
        .knob("Mid 2 freq", &p.second_mid_frequency)
        .knob("Mid 2 Q", &p.second_mid_q);
    Face { aside: 7, ..face }
}

fn compressor(p: &CompressorParams) -> Face<'_> {
    let mut face = Face { aside: 4, ..Face::default() }
        .chip("HPF", &p.sidechain_filter)
        .chip("Sidechain", &p.by_sidechain);
    if !p.by_sidechain.value() {
        face = face.chip("Auto makeup", &p.auto_makeup);
    }
    if p.kind.value() != CompressorType::Optical {
        face = face.chip("Auto release", &p.auto_release);
    }
    if !p.sidechain_filter.value() {
        face.idle.push("HPF freq");
    }
    face.knob("Type", &p.kind)
        .knob("Threshold", &p.threshold)
        .knob("Ratio", &p.ratio)
        .knob("Attack", &p.attack)
        .knob("Release", &p.release)
        .knob("Makeup", &p.makeup)
        .knob("HPF freq", &p.low_cut)
        .knob("Mix", &p.mix)
}

fn sustainer(p: &SustainerParams) -> Face<'_> {
    Face::default()
        .chip("Freeze", &p.freeze)
        .knob("Sustain", &p.sustain)
        .knob("Bloom", &p.bloom)
        .knob("Harmonic", &p.harmonic)
        .knob("Bloom time", &p.bloom_time)
        .knob("Freeze level", &p.freeze_level)
}

fn wah(p: &WahParams) -> Face<'_> {
    let (manual, envelope) = (p.manual.value(), p.envelope.value());
    let mut face = Face::default().chip("Manual", &p.manual);
    if !manual {
        face = face.chip("Envelope", &p.envelope);
        if envelope {
            face = face.chip("Down", &p.down);
        }
    }
    if !matches!(p.kind.value(), WahType::Pedal | WahType::Ladder) {
        face = face.chip("24 dB", &p.steep);
    }
    face = face.chip("Sync", &p.sync).knob("Type", &p.kind);
    if manual {
        face = face.knob("Position", &p.position);
    } else if envelope {
        face = face
            .knob("Sensitivity", &p.sensitivity)
            .knob("Attack", &p.attack)
            .knob("Release", &p.release);
    }
    face = face.knob("Low", &p.low).knob("High", &p.high);
    if manual || envelope {
        face = face.knob("Wave", &p.wave);
    }
    face = if p.sync.value() { face.knob("Rate", &p.division) } else { face.knob("Rate", &p.rate) };
    face.knob("Resonance", &p.resonance).knob("Drive", &p.drive).knob("Mix", &p.mix)
}

fn drive(p: &DriveParams) -> Face<'_> {
    Face::default()
        .knob("Type", &p.kind)
        .knob("Drive", &p.drive)
        .centred_knob("Low cut", &p.low_cut)
        .centred_knob("Lows", &p.lows)
        .centred_knob("Bias", &p.bias)
        .centred_knob("Mid", &p.mid)
        .knob("Tone", &p.tone)
        .centred_knob("Level", &p.level)
        .knob("Quiet boost", &p.quiet)
        .knob("Mix", &p.mix)
}

fn crusher(p: &CrusherParams) -> Face<'_> {
    Face::default()
        .knob("Bits", &p.bits)
        .knob("Downsample", &p.downsample)
        .knob("Follow", &p.follow)
        .knob("Tone", &p.tone)
        .knob("Mix", &p.mix)
}

fn amp(p: &AmpParams) -> Face<'_> {
    let face = Face::default()
        .knob("Type", &p.kind)
        .knob("Gain", &p.gain)
        .knob("Bright", &p.bright)
        .centred_knob("Low cut", &p.low_cut)
        .centred_knob("Bias", &p.bias)
        .centred_knob("Bass", &p.bass)
        .centred_knob("Mid", &p.mid)
        .centred_knob("Treble", &p.treble)
        .centred_knob("Presence", &p.presence)
        .knob("Master", &p.master)
        .knob("Sag", &p.sag)
        .centred_knob("Level", &p.level)
        .knob("Mix", &p.mix);
    // A capture has the rest of the real amp built in.
    let idle = if p.capture.file.is_ready() {
        vec!["Type", "Bright", "Low cut", "Bias", "Presence", "Master", "Sag"]
    } else {
        Vec::new()
    };
    Face { files: vec![("Capture", &p.capture.file)], idle, ..face }
}

fn cabinet(p: &CabinetParams) -> Face<'_> {
    let face = Face::default()
        .knob("Type", &p.kind)
        .knob("Mic type", &p.mic_kind)
        .knob("Mic", &p.mic)
        .knob("Distance", &p.distance)
        .centred_knob("Presence", &p.presence)
        .knob("Low cut", &p.low_cut)
        .knob("High cut", &p.high_cut)
        .knob("Mic 2", &p.second_mic)
        .knob("Place 2", &p.second_place)
        .knob("Blend 1-2", &p.blend)
        .centred_knob("Level 2", &p.second)
        .centred_knob("Align 2", &p.align)
        .knob("Mix", &p.mix);
    let [first, second] = p.responses.each_ref().map(|response| &response.file);
    let mut idle = match (first.is_ready(), second.is_ready()) {
        (true, true) => vec![],
        (false, false) if p.second_mic.value() == SecondMic::Off => {
            vec!["Place 2", "Blend 1-2", "Level 2", "Align 2"]
        }
        (false, false) => vec!["Level 2", "Align 2"],
        // The first alone takes no notice of the second's level.
        (true, false) => vec!["Blend 1-2", "Level 2", "Align 2"],
        (false, true) => vec!["Blend 1-2", "Align 2"],
    };
    if first.is_ready() || second.is_ready() {
        // The recordings have a cabinet and microphones of their own.
        idle.extend(["Type", "Mic type", "Mic", "Distance", "Mic 2", "Place 2"]);
    } else if p.mic_kind.value() == MicType::Room {
        idle.push("Distance");
    }
    Face { files: vec![("Speaker 1", first), ("Speaker 2", second)], idle, ..face }
}

fn pitch(p: &PitchParams) -> Face<'_> {
    if p.kind.value() != PitchType::Shift {
        return Face::default()
            .knob("Type", &p.kind)
            .knob("1 down", &p.first)
            .knob("2 down", &p.second)
            .knob("Dry", &p.dry)
            .knob("Tone", &p.tone);
    }
    let face = Face::default().chip("Poly", &p.poly);
    let face = if p.poly.value() { face.chip("Fast", &p.fast) } else { face };
    face.knob("Type", &p.kind)
        .centred_knob("Semitones", &p.semitones)
        .centred_knob("Fine", &p.fine)
        .centred_knob("Pan", &p.pan)
        .knob("Key", &p.key)
        .knob("Scale", &p.scale)
        .knob("Loose", &p.loose)
        .centred_knob("Voice 2", &p.semitones_2)
        .knob("Level 2", &p.level_2)
        .centred_knob("Pan 2", &p.pan_2)
        .centred_knob("Voice 3", &p.semitones_3)
        .knob("Level 3", &p.level_3)
        .centred_knob("Pan 3", &p.pan_3)
        .knob("Mix", &p.mix)
}

fn sequencer(p: &SequencerParams) -> Face<'_> {
    // The number of steps stays in its place, or the bars would move while they are drawn.
    let idle = if p.pattern.value() == StepPattern::Drawn { vec![] } else { vec!["Steps"] };
    Face { aside: 6, idle, ..Face::default() }
        .knob("Pattern", &p.pattern)
        .knob("Steps", &p.count)
        .knob("Rate", &p.division)
        .knob("Glide", &p.glide)
        .knob("Mix", &p.mix)
}

fn synth_voice(p: &SynthVoiceParams) -> Face<'_> {
    Face::default()
        .knob("Wave", &p.wave)
        .knob("Body", &p.body)
        .knob("Dynamics", &p.dynamics)
        .centred_knob("Octave", &p.octave)
        .knob("Sub", &p.sub)
        .knob("Detune", &p.detune)
        .knob("Glide", &p.glide)
        .knob("Vibrato", &p.vibrato)
        .knob("Vib Rate", &p.vibrato_rate)
        .knob("Scoop", &p.scoop)
        .knob("Breath", &p.breath)
        .knob("Chiff", &p.chiff)
        .knob("Attack", &p.attack)
        .knob("Decay", &p.decay)
        .knob("Release", &p.release)
        .knob("Mix", &p.mix)
}

fn swell(p: &SwellParams) -> Face<'_> {
    Face::default().knob("Threshold", &p.threshold).knob("Attack", &p.attack)
}

fn vocoder(p: &VocoderParams) -> Face<'_> {
    Face::default()
        .chip("32 bands", &p.fine)
        .knob("Clarity", &p.clarity)
        .centred_knob("Formant", &p.formant)
        .knob("Response", &p.response)
        .knob("Hiss", &p.hiss)
        .knob("Gate", &p.gate)
        .knob("Mix", &p.mix)
}

fn ring_mod(p: &RingModParams) -> Face<'_> {
    let face = Face::default().chip("Follow note", &p.follow).knob("Mode", &p.mode);
    let face = if p.follow.value() {
        face.centred_knob("Interval", &p.interval)
    } else {
        face.knob("Frequency", &p.frequency)
    };
    face.knob("Feedback", &p.feedback).knob("Mix", &p.mix)
}

fn modulator(p: &ModulatorParams) -> Face<'_> {
    let kind = p.kind.value();
    if kind == ModulatorType::Rotary {
        return Face::default()
            .chip("Fast", &p.fast)
            .chip("Brake", &p.brake)
            .knob("Type", &p.kind)
            .knob("Depth", &p.depth)
            .knob("Drive", &p.drive)
            .knob("Ramp", &p.ramp)
            .knob("Distance", &p.distance)
            .knob("Spread", &p.spread)
            .knob("Mix", &p.mix);
    }
    let face = Face::default().chip("Sync", &p.sync).knob("Type", &p.kind);
    let face =
        if p.sync.value() { face.knob("Rate", &p.length) } else { face.knob("Rate", &p.rate) };
    let face = face.knob("Depth", &p.depth);
    let face = match kind {
        ModulatorType::Chorus | ModulatorType::Vintage | ModulatorType::Ensemble => {
            face.knob("Low cut", &p.low_cut).knob("Tone", &p.tone)
        }
        ModulatorType::Flanger => {
            face.knob("Centre", &p.centre).centred_knob("Feedback", &p.feedback)
        }
        ModulatorType::Phaser => face
            .knob("Stages", &p.stages)
            .knob("Centre", &p.centre)
            .centred_knob("Feedback", &p.feedback),
        ModulatorType::Vibe => face.knob("Centre", &p.centre),
        ModulatorType::Tape | ModulatorType::Rotary => face,
    };
    face.knob("Mix", &p.mix)
}

fn tremolo(p: &TremoloParams) -> Face<'_> {
    let face = Face::default().chip("Pan", &p.pan).chip("Sync", &p.sync).knob("Type", &p.kind);
    let face =
        if p.sync.value() { face.knob("Rate", &p.division) } else { face.knob("Rate", &p.rate) };
    let face = face.knob("Starts", &p.restart).knob("Depth", &p.depth);
    match p.kind.value() {
        TremoloType::Pattern => {
            let face = face.knob("Pattern", &p.pattern).knob("Length", &p.length);
            Face { aside: 4, ..face.knob("Smooth", &p.smooth) }
        }
        TremoloType::Pump => face.knob("Release", &p.release).knob("Shape", &p.shape),
        _ => face.knob("Shape", &p.shape),
    }
}

fn glitch(p: &GlitchParams) -> Face<'_> {
    Face::default()
        .chip("Hold", &p.hold)
        .knob("Mode", &p.mode)
        .knob("Slice", &p.division)
        .knob("Stop time", &p.stop)
}

fn delay(p: &DelayParams) -> Face<'_> {
    let face = Face { aside: 4, ..Face::default() }
        .chip("Ping-pong", &p.ping_pong)
        .chip("Sync", &p.sync)
        .knob("Type", &p.kind);
    let face =
        if p.sync.value() { face.knob("Time", &p.division) } else { face.knob("Time", &p.time) };
    face.knob("Feedback", &p.feedback)
        .knob("Low cut", &p.low_cut)
        .knob("Tone", &p.tone)
        .knob("Modulation", &p.modulation)
        .knob("Head 2", &p.second_head)
        .knob("Place 2", &p.second_place)
        .knob("Ducking", &p.ducking)
        .knob("Mix", &p.mix)
}

fn reverb(p: &ReverbParams) -> Face<'_> {
    Face::default()
        .chip("Freeze", &p.freeze)
        .knob("Type", &p.kind)
        .knob("Pre-delay", &p.pre_delay)
        .knob("Size", &p.size)
        .knob("Decay", &p.decay)
        .knob("Damping", &p.damping)
        .knob("Low cut", &p.low_cut)
        .knob("High cut", &p.high_cut)
        .knob("Modulation", &p.modulation)
        .knob("Shimmer", &p.shimmer)
        .knob("Ducking", &p.ducking)
        .knob("Mix", &p.mix)
}

fn autotune(p: &AutotuneParams) -> Face<'_> {
    Face { aside: 4, ..Face::default() }
        .knob("Key", &p.key)
        .knob("Scale", &p.scale)
        .knob("Speed", &p.speed)
        .knob("Vibrato", &p.vibrato)
        .knob("Amount", &p.amount)
        .knob("Mix", &p.mix)
}

fn acoustic(p: &AcousticParams) -> Face<'_> {
    Face::default()
        .knob("Type", &p.kind)
        .knob("Body", &p.body)
        .centred_knob("Tone", &p.tone)
        .knob("Attack", &p.attack)
        .knob("Pairs", &p.pairs)
        .knob("Mix", &p.mix)
}

fn split(p: &SplitParams) -> Face<'_> {
    Face::default().centred_knob("Mix", &p.mix).centred_knob("Spread", &p.spread)
}

fn rejoin(p: &ReturnParams) -> Face<'_> {
    Face::default().centred_knob("Level", &p.level).chip("Last only", &p.last_only)
}

fn width(p: &WidthParams) -> Face<'_> {
    Face::default()
        .knob("Type", &p.kind)
        .knob("Width", &p.width)
        .knob("Time", &p.time)
        .knob("Mono below", &p.mono_below)
}
