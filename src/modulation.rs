//! What moves knobs besides the hand: the settings of the sources, and which source moves which
//! knob how far.

use std::fmt;
use std::sync::Arc;

use nice_plug::params::InternalParamMut;
use nice_plug::prelude::*;

use crate::dsp::copies::Knobs;
use crate::dsp::modulation::{
    FollowerSettings, LfoRate, LfoSettings, LfoWave, MACROS, MovedKnobs, NoteSettings, Source,
    SourceSettings, Values,
};
use crate::dsp::{EffectSettings, STEPS, Stage};
use crate::params::{EffectParams, decibels, milliseconds, percent, rate, stage_prefix};
use crate::triggers::TriggersParams;

/// Each source by the name it has in saved states, the one in the window, and what the ids of its
/// settings start with. The macros have no settings of a layer's own.
const SOURCES: [(&str, &str, &str); Source::ALL.len()] = [
    ("lfo1", "LFO 1", "la_"),
    ("lfo2", "LFO 2", "lb_"),
    ("env", "Envelope", "ev_"),
    ("note", "Note", "nt_"),
    ("pitch", "Pitch", ""),
    ("m1", "Macro 1", ""),
    ("m2", "Macro 2", ""),
    ("m3", "Macro 3", ""),
    ("m4", "Macro 4", ""),
    ("m5", "Macro 5", ""),
    ("m6", "Macro 6", ""),
    ("m7", "Macro 7", ""),
    ("m8", "Macro 8", ""),
    ("t1", "Trigger 1", "ta_"),
    ("t2", "Trigger 2", "tb_"),
    ("t3", "Trigger 3", "tc_"),
];

pub fn source_name(source: Source) -> &'static str {
    SOURCES[source as usize].1
}

/// What the ids of a source's settings start with, if it has any.
pub fn source_prefix(source: Source) -> Option<&'static str> {
    Some(SOURCES[source as usize].2).filter(|prefix| !prefix.is_empty())
}

/// A knob in a layer: of the first of an effect, or of the copy with this number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub copy: Option<u32>,
    /// As in the first layer, whichever it is in.
    pub id: String,
}

impl Target {
    /// The effect the knob belongs to. None if only a later version has it.
    pub fn stage(&self) -> Option<Stage> {
        Stage::ALL.into_iter().find(|stage| self.id.starts_with(stage_prefix(*stage)))
    }

    fn read(text: &str) -> Self {
        let copy = text.split_once('_').and_then(|(copy, id)| {
            Some(Self { copy: Some(copy_number(copy)?), id: id.to_owned() })
        });
        copy.unwrap_or_else(|| Self { copy: None, id: text.to_owned() })
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(copy) = self.copy {
            write!(f, "c{copy}_")?;
        }
        f.write_str(&self.id)
    }
}

/// A copy's number from what its settings start with in saved states.
pub fn copy_number(text: &str) -> Option<u32> {
    text.strip_prefix('c')?.parse().ok()
}

/// A source moves a knob by up to `amount` of the knob's whole range, up or down. There is one per
/// source and knob.
#[derive(Clone, Debug, PartialEq)]
pub struct Assignment {
    pub source: Source,
    pub target: Target,
    pub amount: f32,
}

impl Assignment {
    pub fn new(source: Source, target: Target, amount: f32) -> Self {
        Self { source, target, amount: amount.clamp(-1.0, 1.0) }
    }

    /// Whether it moves a knob of this effect: the copy with this number, or the first.
    pub fn is_on(&self, stage: Stage, copy: Option<u32>) -> bool {
        self.target.copy == copy && self.target.stage() == Some(stage)
    }

    /// From an id like `env>dr_dr` or `env>c2_dr_dr`, and its value. None if it is no assignment,
    /// or one by a source only a later version has.
    pub fn read(id: &str, amount: f32) -> Option<Self> {
        let (source, target) = id.split_once('>')?;
        let index = SOURCES.iter().position(|(id, ..)| *id == source)?;
        amount.is_finite().then(|| Self::new(Source::ALL[index], Target::read(target), amount))
    }
}

/// One line each, like the settings in a preset, which versions without them skip as unknown.
pub fn write_assignments(assignments: &[Assignment]) -> String {
    let line = |Assignment { source, target, amount }: &Assignment| {
        format!("{}>{target} {amount}\n", SOURCES[*source as usize].0)
    };
    assignments.iter().map(line).collect()
}

pub fn read_assignments(text: &str) -> Vec<Assignment> {
    let line = |line: &str| {
        let (id, amount) = line.split_once(' ')?;
        Assignment::read(id, amount.trim().parse().ok()?)
    };
    text.lines().filter_map(line).collect()
}

/// What moves one knob of a layer's effect, for the window.
pub struct KnobMoves {
    pub layer: usize,
    pub target: Target,
    /// The knob as it was set.
    pub param: ParamPtr,
    pub pulls: Vec<(Source, f32)>,
    /// Where in its range the knob is right now, from 0 to 1. None while nothing moves its effect.
    pub now: Option<f32>,
}

impl KnobMoves {
    /// How far a source moves it, if it does.
    pub fn pull(&self, source: Source) -> Option<f32> {
        self.pulls.iter().find(|(other, _)| *other == source).map(|(_, amount)| *amount)
    }

    /// Between which positions the sources can move the knob from where it is set.
    pub fn range(&self, set: f32) -> (f32, f32) {
        let (mut low, mut high) = (set, set);
        for (source, amount) in &self.pulls {
            if source.goes_both_ways() {
                low -= amount.abs();
                high += amount.abs();
            } else {
                low += amount.min(0.0);
                high += amount.max(0.0);
            }
        }
        (low.max(0.0), high.min(1.0))
    }
}

/// A switch goes on halfway up and only goes off again this much lower, or a source that hovers
/// around the middle, such as the envelope of a dying note, would make it flutter.
const SWITCH_OFF_BELOW: f32 = 0.1;

struct Knob {
    set: ParamPtr,
    moved: ParamPtr,
    pulls: Vec<(Source, f32)>,
}

impl Knob {
    /// Puts the moved knob where the set one is, and its sources pull it to from there. Equal
    /// steps along the range, rather than the value, feel even on every knob.
    ///
    /// # Safety
    /// The parameters must be alive, and both of the same kind.
    unsafe fn follow(&self, sources: &Values) {
        let offset: f32 =
            self.pulls.iter().map(|(source, amount)| amount * sources[*source as usize]).sum();
        // SAFETY: up to the caller.
        unsafe {
            if offset != 0.0 {
                let mut position = self.set.modulated_normalized_value() + offset;
                if let ParamPtr::BoolParam(moved) = self.moved
                    && (*moved).modulated_plain_value()
                {
                    position += SWITCH_OFF_BELOW;
                }
                self.moved._internal_set_normalized_value(position.clamp(0.0, 1.0));
                return;
            }
            // The exact value, which would not survive the way over its position.
            match (self.set, self.moved) {
                (ParamPtr::FloatParam(set), ParamPtr::FloatParam(moved)) => copy(&*set, &*moved),
                (ParamPtr::IntParam(set), ParamPtr::IntParam(moved)) => copy(&*set, &*moved),
                (ParamPtr::BoolParam(set), ParamPtr::BoolParam(moved)) => copy(&*set, &*moved),
                (ParamPtr::EnumParam(set), ParamPtr::EnumParam(moved)) => copy(&*set, &*moved),
                _ => debug_assert!(false, "knobs of different kinds"),
            }
        }
    }
}

fn copy<P: InternalParamMut>(set: &P, moved: &P) {
    let value = set.modulated_plain_value();
    if moved.modulated_plain_value() != value {
        // SAFETY: nothing listens to changes of these parameters.
        unsafe { moved._internal_set_plain_value(value) };
    }
}

/// An effect some of whose knobs sources move. The parameters the host and the window know stay
/// where they were set. What the effect plays with is a second set, which follows the first, so
/// everything that works for an effect's knobs works for moved ones too. The framework has offsets
/// of its own, but in VST3 it reports the sum to the host, and it leaves out changes to a knob that
/// is held at the end of its range.
pub struct MovedEffect {
    moved: Arc<EffectParams>,
    knobs: Vec<Knob>,
    /// What the set knobs belong to, so they stay alive.
    _owner: Arc<dyn Send + Sync>,
}

impl MovedEffect {
    /// `set` must belong to `owner`. The moved knobs may be those of an earlier one for the same
    /// effect, which then go on from where they are. None if no assignment is for one of the knobs.
    pub fn new<'a>(
        set: &dyn Params,
        owner: Arc<dyn Send + Sync>,
        moved: Arc<EffectParams>,
        assignments: impl Iterator<Item = &'a Assignment> + Clone,
    ) -> Option<Self> {
        let knobs: Vec<Knob> = set
            .param_map()
            .into_iter()
            .zip(moved.params().param_map())
            .map(|((id, set, _), (_, moved, _))| {
                let own = assignments.clone().filter(|assignment| assignment.target.id == id);
                let pulls = own.map(|assignment| (assignment.source, assignment.amount)).collect();
                Knob { set, moved, pulls }
            })
            .collect();
        knobs.iter().any(|knob| !knob.pulls.is_empty()).then_some(Self {
            moved,
            knobs,
            _owner: owner,
        })
    }
}

impl MovedKnobs for MovedEffect {
    fn uses(&self, source: Source) -> bool {
        self.knobs.iter().flat_map(|knob| &knob.pulls).any(|(used, _)| *used == source)
    }

    fn read(&self, sources: &Values, tempo: f32) -> (bool, EffectSettings) {
        for knob in &self.knobs {
            // SAFETY: this owns or shares what both belong to, which are knobs of one effect.
            unsafe { knob.follow(sources) };
        }
        self.moved.read(tempo)
    }

    fn cycle(&self, tempo: f32) -> Option<f64> {
        self.moved.cycle(tempo)
    }
}

/// A layer's own sources.
#[derive(Params)]
pub struct SourceParams {
    #[nested(id_prefix = "la", group = "LFO 1")]
    pub lfo1: LfoParams,
    #[nested(id_prefix = "lb", group = "LFO 2")]
    pub lfo2: LfoParams,
    #[nested(group = "Envelope")]
    pub follower: FollowerParams,
    #[nested(group = "Note")]
    pub note: NoteParams,
}

/// One step of a wave the user draws. Its id ends in its number, from 1.
#[derive(Params)]
pub struct LfoStep {
    #[id = "d"]
    pub value: FloatParam,
}

#[derive(Params)]
pub struct LfoParams {
    #[id = "sh"]
    pub shape: EnumParam<LfoShape>,
    #[nested(array)]
    pub drawn: [LfoStep; STEPS],
    #[id = "sy"]
    pub sync: BoolParam,
    #[id = "rt"]
    pub rate: FloatParam,
    #[id = "ln"]
    pub length: EnumParam<LfoLength>,
}

#[derive(Params)]
pub struct FollowerParams {
    #[id = "ev_sn"]
    pub sensitivity: FloatParam,
    #[id = "ev_at"]
    pub attack: FloatParam,
    #[id = "ev_re"]
    pub release: FloatParam,
}

#[derive(Params)]
pub struct NoteParams {
    #[id = "nt_th"]
    pub threshold: FloatParam,
    #[id = "nt_at"]
    pub attack: FloatParam,
    #[id = "nt_dc"]
    pub decay: FloatParam,
}

/// Knobs without a job of their own, shared by all layers, for the host's automation. They also
/// let it reach the knobs of copies, which it doesn't know.
#[derive(Params)]
pub struct MacroParams {
    #[id = "mc_1"]
    first: FloatParam,
    #[id = "mc_2"]
    second: FloatParam,
    #[id = "mc_3"]
    third: FloatParam,
    #[id = "mc_4"]
    fourth: FloatParam,
    #[id = "mc_5"]
    fifth: FloatParam,
    #[id = "mc_6"]
    sixth: FloatParam,
    #[id = "mc_7"]
    seventh: FloatParam,
    #[id = "mc_8"]
    eighth: FloatParam,
}

impl Default for MacroParams {
    fn default() -> Self {
        let knob = |number: usize| percent(&format!("Macro {number}"), 0.0);
        Self {
            first: knob(1),
            second: knob(2),
            third: knob(3),
            fourth: knob(4),
            fifth: knob(5),
            sixth: knob(6),
            seventh: knob(7),
            eighth: knob(8),
        }
    }
}

impl MacroParams {
    pub fn all(&self) -> [&FloatParam; MACROS] {
        [
            &self.first,
            &self.second,
            &self.third,
            &self.fourth,
            &self.fifth,
            &self.sixth,
            &self.seventh,
            &self.eighth,
        ]
    }
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum LfoShape {
    #[id = "sine"]
    Sine,
    #[id = "tri"]
    Triangle,
    #[id = "up"]
    #[name = "Saw up"]
    Rise,
    #[id = "down"]
    #[name = "Saw down"]
    Fall,
    #[id = "square"]
    Square,
    #[id = "hold"]
    #[name = "Random"]
    Hold,
    #[id = "drift"]
    Drift,
    #[id = "steps"]
    #[name = "Drawn steps"]
    Steps,
    #[id = "curve"]
    #[name = "Drawn curve"]
    Curve,
}

impl LfoShape {
    fn wave(self) -> LfoWave {
        match self {
            Self::Sine => LfoWave::Sine,
            Self::Triangle => LfoWave::Triangle,
            Self::Rise => LfoWave::Rise,
            Self::Fall => LfoWave::Fall,
            Self::Square => LfoWave::Square,
            Self::Hold => LfoWave::Hold,
            Self::Drift => LfoWave::Drift,
            Self::Steps => LfoWave::Steps,
            Self::Curve => LfoWave::Curve,
        }
    }
}

/// How long a cycle lasts, in notes and in bars of four beats. Effects have no use for the long
/// ones, so their own rates are a different list.
#[derive(Enum, Clone, Copy, PartialEq)]
pub enum LfoLength {
    #[id = "16"]
    #[name = "1/16"]
    Sixteenth,
    #[id = "8t"]
    #[name = "1/8 T"]
    EighthTriplet,
    #[id = "8"]
    #[name = "1/8"]
    Eighth,
    #[id = "4t"]
    #[name = "1/4 T"]
    QuarterTriplet,
    #[id = "8d"]
    #[name = "1/8 D"]
    EighthDotted,
    #[id = "4"]
    #[name = "1/4"]
    Quarter,
    #[id = "4d"]
    #[name = "1/4 D"]
    QuarterDotted,
    #[id = "2"]
    #[name = "1/2"]
    Half,
    #[id = "1"]
    #[name = "1 bar"]
    Bar,
    #[id = "2b"]
    #[name = "2 bars"]
    TwoBars,
    #[id = "4b"]
    #[name = "4 bars"]
    FourBars,
    #[id = "8b"]
    #[name = "8 bars"]
    EightBars,
}

impl LfoLength {
    pub fn beats(self) -> f64 {
        match self {
            Self::Sixteenth => 0.25,
            Self::EighthTriplet => 1.0 / 3.0,
            Self::Eighth => 0.5,
            Self::QuarterTriplet => 2.0 / 3.0,
            Self::EighthDotted => 0.75,
            Self::Quarter => 1.0,
            Self::QuarterDotted => 1.5,
            Self::Half => 2.0,
            Self::Bar => 4.0,
            Self::TwoBars => 8.0,
            Self::FourBars => 16.0,
            Self::EightBars => 32.0,
        }
    }
}

impl LfoParams {
    fn new(name: &str) -> Self {
        Self {
            shape: EnumParam::new(format!("{name} Shape"), LfoShape::Sine),
            drawn: std::array::from_fn(|step| {
                // Something to hear and to change when a drawn shape is chosen.
                let sine = (std::f32::consts::TAU * (step as f32 + 0.5) / STEPS as f32).sin();
                let range = FloatRange::Linear { min: -1.0, max: 1.0 };
                let level = (100.0 * sine).round() / 100.0;
                let value = FloatParam::new(format!("{name} Step {}", step + 1), level, range)
                    .with_unit("%")
                    .with_value_to_string(formatters::v2s_f32_percentage(0))
                    .with_string_to_value(formatters::s2v_f32_percentage());
                LfoStep { value }
            }),
            sync: BoolParam::new(format!("{name} Sync"), false),
            rate: rate(&format!("{name} Rate"), 1.0, 0.02, 20.0),
            length: EnumParam::new(format!("{name} Length"), LfoLength::Bar),
        }
    }

    /// The steps as drawn, or those that come closest to the shape, from -1 to 1.
    pub fn steps(&self) -> [f32; STEPS] {
        let LfoSettings { wave, drawn, .. } = self.settings();
        if matches!(wave, LfoWave::Steps | LfoWave::Curve) {
            return drawn;
        }
        std::array::from_fn(|step| {
            wave.at((step as f32 + 0.5) / STEPS as f32, &drawn).unwrap_or(0.0)
        })
    }

    fn settings(&self) -> LfoSettings {
        LfoSettings {
            wave: self.shape.value().wave(),
            drawn: self.drawn.each_ref().map(|step| step.value.value()),
            rate: if self.sync.value() {
                LfoRate::Beats(self.length.value().beats())
            } else {
                LfoRate::Hertz(self.rate.value())
            },
        }
    }
}

impl SourceParams {
    /// The prefix tells the layers' settings apart in the host's lists.
    pub fn new(prefix: &str) -> Self {
        let name = |name: &str| format!("{prefix}{name}");
        Self {
            lfo1: LfoParams::new(&name("LFO 1")),
            lfo2: LfoParams::new(&name("LFO 2")),
            follower: FollowerParams {
                sensitivity: percent(&name("Envelope Sensitivity"), 0.5),
                attack: milliseconds(&name("Envelope Attack"), 10.0, 1.0, 500.0),
                release: milliseconds(&name("Envelope Release"), 150.0, 10.0, 3_000.0),
            },
            note: NoteParams {
                threshold: decibels(&name("Note Threshold"), -50.0, -80.0, -10.0),
                attack: milliseconds(&name("Note Attack"), 5.0, 1.0, 3_000.0),
                decay: milliseconds(&name("Note Decay"), 500.0, 10.0, 10_000.0),
            },
        }
    }

    pub fn settings(&self, triggers: &TriggersParams) -> SourceSettings {
        let Self { lfo1, lfo2, follower, note } = self;
        SourceSettings {
            lfos: [lfo1.settings(), lfo2.settings()],
            follower: FollowerSettings {
                sensitivity: follower.sensitivity.value(),
                attack_ms: follower.attack.value(),
                release_ms: follower.release.value(),
            },
            note: NoteSettings {
                threshold_db: note.threshold.value(),
                attack_ms: note.attack.value(),
                decay_ms: note.decay.value(),
            },
            triggers: triggers.settings(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::f32::consts::TAU;

    use super::*;
    use crate::dsp::chain::Chain;
    use crate::dsp::modulation::Sources;
    use crate::params::{CopyParams, EightfoldParams, Link, read_copies};

    const RATE: f32 = 48_000.0;

    fn sine(hz: f32, level: f32, seconds: f32) -> Vec<f32> {
        let phase = |i: usize| (i as f64 * f64::from(hz) / f64::from(RATE)).fract() as f32;
        (0..(seconds * RATE) as usize).map(|i| level * (TAU * phase(i)).sin()).collect()
    }

    /// Two notes a second.
    fn plucks(level: f32, seconds: f32) -> Vec<f32> {
        let envelope = |i: usize| (-6.0 * (i % 24_000) as f32 / RATE).exp();
        let tone = sine(110.0, level, seconds);
        tone.iter().enumerate().map(|(i, x)| x * envelope(i)).collect()
    }

    fn set(param: ParamPtr, plain: f32) {
        // SAFETY: the tests keep the parameters alive and use them on one thread.
        unsafe { param._internal_set_normalized_value(param.preview_normalized(plain)) };
    }

    fn set_id(params: &dyn Params, id: &str, plain: f32) {
        let map = params.param_map();
        set(map.iter().find(|(known, ..)| known == id).expect(id).1, plain);
    }

    /// The defaults with every effect off and these settings.
    fn with(settings: &[(&str, f32)]) -> EightfoldParams {
        let params = EightfoldParams::default();
        for (id, value) in [("dl_on", 0.0), ("rv_on", 0.0)].iter().chain(settings) {
            set_id(&params, id, *value);
        }
        params
    }

    fn assign(params: &EightfoldParams, id: &str, amount: f32) {
        params.assign(0, Assignment::read(id, amount).expect(id));
    }

    fn first(id: &str) -> Target {
        Target { copy: None, id: id.to_owned() }
    }

    fn moved_value(params: &EightfoldParams, layer: usize, target: &Target) -> Option<f32> {
        let copies = params.copies(layer).into_iter();
        let copies = copies.map(|copy| (Some(copy.number()), Link::Copy(copy.knobs)));
        let first = (None, Link::First(target.stage()?));
        let (_, link) = copies.chain([first]).find(|(copy, _)| *copy == target.copy)?;
        params.moves(layer, &link).into_iter().find(|knob| knob.target == *target)?.now
    }

    fn play_with(params: &EightfoldParams, input: &[f32], buffer: usize) -> Vec<f32> {
        let mut chain = Chain::new(RATE);
        params.attach(chain.publisher(RATE));
        let (mut left, mut right) = (input.to_vec(), input.to_vec());
        for (left, right) in left.chunks_mut(buffer).zip(right.chunks_mut(buffer)) {
            chain.process(&params.settings(120.0), left, right, None);
        }
        left.drain(..chain.latency());
        left
    }

    fn play(params: &EightfoldParams, input: &[f32]) -> Vec<f32> {
        play_with(params, input, 512)
    }

    fn power_db(samples: &[f32]) -> f32 {
        10.0 * (samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32 + 1e-20).log10()
    }

    /// Where a source is after each block of the input.
    fn follow(params: &EightfoldParams, source: Source, input: &[f32]) -> Vec<f32> {
        let mut sources = Sources::new(RATE);
        sources.run_only(|other| other == source);
        let settings = params.settings(120.0).layers[0].sources.clone();
        let macros = params.settings(120.0).macros;
        let blocks = input.chunks(32);
        blocks
            .map(|b| sources.advance(&settings, &macros, b, 120.0, false)[source as usize])
            .collect()
    }

    /// The value of a source `seconds` in.
    fn at(values: &[f32], seconds: f32) -> f32 {
        values[(seconds * RATE / 32.0) as usize - 1]
    }

    #[track_caller]
    fn assert_near(actual: f32, expected: f32, tolerance: f32) {
        assert!((actual - expected).abs() <= tolerance, "{actual} instead of {expected}");
    }

    #[test]
    fn lfos_have_their_shape_and_speed() {
        let silence = vec![0.0; 2 * RATE as usize];
        // At an eighth, three eighths and so on of a cycle that lasts a second.
        for (shape, expected) in [
            (0.0, [0.707, 0.707, -0.707, -0.707]),
            (1.0, [0.5, 0.5, -0.5, -0.5]),
            (2.0, [-0.75, -0.25, 0.25, 0.75]),
            (3.0, [0.75, 0.25, -0.25, -0.75]),
            (4.0, [1.0, 1.0, -1.0, -1.0]),
        ] {
            let params = with(&[("la_rt", 1.0), ("la_sh", shape)]);
            let values = follow(&params, Source::Lfo1, &silence);
            for (index, expected) in expected.into_iter().enumerate() {
                for cycle in 0..2 {
                    let time = cycle as f32 + (2 * index + 1) as f32 / 8.0;
                    assert_near(at(&values, time), expected, 0.03);
                }
            }
        }

        // One high step among low ones, held or as the top of a hill.
        let mut drawn = vec![("la_rt".to_owned(), 1.0), ("la_sh".to_owned(), 7.0)];
        drawn.extend(
            (1..=16).map(|step| (format!("la_d_{step}"), if step == 5 { 1.0 } else { -0.5 })),
        );
        for (shape, beside) in [(7.0, 1.0), (8.0, 0.75)] {
            drawn[1].1 = shape;
            let knobs: Vec<(&str, f32)> = drawn.iter().map(|(id, x)| (id.as_str(), *x)).collect();
            let values = follow(&with(&knobs), Source::Lfo1, &silence);
            for (step, expected) in [(4.5, 1.0), (4.8, beside), (2.5, -0.5), (15.9, -0.5)] {
                assert_near(at(&values, step / 16.0), expected, 0.12);
                assert_near(at(&values, 1.0 + step / 16.0), expected, 0.12);
            }
        }

        let random = with(&[("la_rt", 10.0), ("la_sh", 5.0)]);
        let values = follow(&random, Source::Lfo1, &silence);
        let levels: Vec<f32> = (0..19).map(|i| at(&values, 0.1 * i as f32 + 0.09)).collect();
        for (index, level) in levels.iter().enumerate() {
            assert_near(at(&values, 0.1 * index as f32 + 0.03), *level, 0.01);
            assert!(levels[..index].iter().all(|other| (other - level).abs() > 1e-4));
        }
        let spread = levels.iter().fold(0.0f32, |most, x| most.max(x.abs()));
        assert!((0.6..=1.0).contains(&spread), "random up to {spread}");

        let drift = with(&[("la_rt", 10.0), ("la_sh", 6.0)]);
        let values = follow(&drift, Source::Lfo1, &silence);
        let steepest = values.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(steepest < 0.025, "drift jumps by {steepest}");
    }

    #[test]
    fn a_synced_lfo_follows_the_song() {
        let params = with(&[("la_sy", 1.0), ("la_sh", 2.0), ("la_ln", 9.0)]);
        let settings = params.settings(120.0).layers[0].sources.clone();
        let mut sources = Sources::new(RATE);
        sources.run_only(|source| source == Source::Lfo1);
        // Two bars last eight beats. A sixteenth of the way into the second round.
        for beats in [2.0, 8.5] {
            sources.align(beats);
            for _ in 0..30 {
                sources.advance(&settings, &[0.0; MACROS], &[0.0; 32], 120.0, false);
            }
            let values = sources.advance(&settings, &[0.0; MACROS], &[0.0; 32], 120.0, false);
            let phase = ((beats + 31.0 * 32.0 / 48_000.0 * 2.0) / 8.0).fract() as f32;
            assert_near(values[0], 2.0 * phase - 1.0, 0.01);
        }
    }

    #[test]
    fn the_envelope_follows_the_level_in_its_times() {
        let mut input = vec![0.0; 24_000];
        input.extend(sine(82.0, 0.1, 1.0));
        input.extend(vec![0.0; 48_000]);
        // At half sensitivity -20 dB counts as loudest.
        let params = with(&[("ev_sn", 0.25), ("ev_at", 100.0), ("ev_re", 200.0)]);
        let values = follow(&params, Source::Envelope, &input);
        assert_near(at(&values, 0.5), 0.0, 1e-6);
        let full = at(&values, 1.45);
        assert_near(full, 0.316, 0.01);
        assert_near(at(&values, 0.6) / full, 0.63, 0.05);
        assert_near(at(&values, 1.7 + 0.015) / full, 0.37, 0.05);
        let held = &values[2_100..2_200];
        let (low, high) =
            held.iter().fold((1.0f32, 0.0f32), |(low, high), x| (low.min(*x), high.max(*x)));
        assert!(high - low < 0.01 * high, "a low note wobbles from {low} to {high}");
    }

    #[test]
    fn every_note_starts_the_note_envelope_again() {
        let params = with(&[("nt_at", 50.0), ("nt_dc", 200.0)]);
        let values = follow(&params, Source::Note, &plucks(0.5, 2.0));
        for note in [0.0, 0.5, 1.0, 1.5] {
            assert_near(at(&values, note + 0.026), 0.5, 0.08);
            assert!(at(&values, note + 0.056) > 0.85);
            assert_near(at(&values, note + 0.25), 0.05, 0.02);
        }
        let quiet = follow(&params, Source::Note, &plucks(0.001, 1.0));
        assert!(quiet.iter().all(|x| *x == 0.0), "below the threshold");
    }

    #[test]
    fn the_pitch_source_rises_a_fifth_of_its_way_per_octave() {
        let params = with(&[]);
        for (hz, expected) in [(82.4, 0.2), (164.8, 0.4), (329.6, 0.6)] {
            let mut input = sine(hz, 0.3, 0.5);
            input.extend(vec![0.0; 24_000]);
            let values = follow(&params, Source::Pitch, &input);
            assert_near(at(&values, 0.4), expected, 0.01);
            assert_near(at(&values, 0.9), expected, 0.01);
        }
    }

    #[test]
    fn playing_harder_opens_a_drive() {
        // How far the third harmonic is below the note.
        let grit = |level: f32, amount: f32| {
            let params = with(&[("dr_on", 1.0), ("dr_dr", 0.0)]);
            assign(&params, "env>dr_dr", amount);
            let output = play(&params, &sine(220.0, level, 1.0));
            let tone = |hz: f32| {
                let (mut re, mut im) = (0.0, 0.0);
                for (i, x) in output[24_000..43_200].iter().enumerate() {
                    let (sin, cos) = (TAU * (hz * i as f32 / RATE).fract()).sin_cos();
                    re += x * cos;
                    im += x * sin;
                }
                10.0 * (re * re + im * im).log10()
            };
            tone(660.0) - tone(220.0)
        };
        let with_it = grit(0.3, 1.0) - grit(0.01, 1.0);
        let without = grit(0.3, 0.0) - grit(0.01, 0.0);
        assert!(with_it > without + 6.0, "{with_it} dB with it, {without} dB without");
    }

    /// What is saved, and what the host and the window read, is where the knob was set.
    #[test]
    fn moved_knobs_stay_where_they_were_set() {
        let params = with(&[("eq_on", 1.0), ("eq_hc", 1_000.0), ("mc_3", 1.0)]);
        assign(&params, "lfo1>eq_hc", 0.3);
        assign(&params, "m3>eq_lc", 0.5);
        let read = |params: &EightfoldParams| -> Vec<(f32, f32)> {
            let map = params.param_map();
            // SAFETY: `params` is borrowed for the whole call.
            map.iter()
                .map(|(_, param, _)| unsafe {
                    (param.unmodulated_plain_value(), param.modulated_normalized_value())
                })
                .collect()
        };
        let before = read(&params);
        play(&params, &sine(110.0, 0.3, 0.3));
        assert_eq!(before, read(&params));
        // Half the range of a logarithmic knob from 20 to 2,000 Hz is 200 Hz.
        assert_near(moved_value(&params, 0, &first("eq_lc")).unwrap(), 0.5, 1e-3);
        let set = params.layers[0].eq.high_cut.unmodulated_normalized_value();
        let moved = moved_value(&params, 0, &first("eq_hc")).unwrap();
        assert!((moved - set).abs() > 0.05, "{set} was moved to {moved}");
        assert_eq!(moved_value(&params, 0, &first("dr_dr")), None);
    }

    /// A knob at the end of its range still follows the hand.
    #[test]
    fn a_knob_held_at_its_end_comes_back_from_where_it_was_set() {
        let params = with(&[("mc_1", 1.0), ("dr_mx", 0.9)]);
        assign(&params, "m1>dr_mx", 0.5);
        play(&params, &[0.0; 9_600]);
        assert_eq!(moved_value(&params, 0, &first("dr_mx")), Some(1.0));
        set_id(&params, "dr_mx", 0.6);
        set_id(&params, "mc_1", 0.2);
        play(&params, &[0.0; 9_600]);
        assert_near(moved_value(&params, 0, &first("dr_mx")).unwrap(), 0.7, 1e-3);
    }

    #[test]
    fn a_macro_moves_a_copy_and_leaves_the_first() {
        let params = with(&[]);
        params.set_copies(0, read_copies("c4 eq_ -\nc4_eq_on 1\n"));
        assign(&params, "m2>c4_eq_hc", -1.0);
        let input = sine(4_000.0, 0.3, 0.5);
        let open = power_db(&play(&params, &input)[12_000..]);
        set_id(&params, "mc_2", 1.0);
        let shut = power_db(&play(&params, &input)[12_000..]);
        assert!(shut < open - 40.0, "{open} dB, then {shut} dB");
        // Switches move too.
        set_id(&params, "mc_2", 0.0);
        assign(&params, "m2>c4_eq_on", -1.0);
        assign(&params, "m1>c4_eq_hc", -1.0);
        set_id(&params, "mc_1", 1.0);
        let on = power_db(&play(&params, &input)[12_000..]);
        set_id(&params, "mc_2", 1.0);
        let off = power_db(&play(&params, &input)[12_000..]);
        assert!(on < open - 40.0 && (off - open).abs() < 0.1, "{on} dB on, {off} dB off");
    }

    #[test]
    fn a_switch_does_not_flutter_around_the_middle() {
        let params = with(&[]);
        assign(&params, "m1>eq_on", 1.0);
        let mut chain = Chain::new(RATE);
        params.attach(chain.publisher(RATE));
        for (position, on) in
            [(0.45, 0.0), (0.55, 1.0), (0.45, 1.0), (0.55, 1.0), (0.35, 0.0), (0.45, 0.0)]
        {
            set_id(&params, "mc_1", position);
            chain.process(&params.settings(120.0), &mut [0.0; 9_600], &mut [0.0; 9_600], None);
            assert_eq!(moved_value(&params, 0, &first("eq_on")), Some(on), "at {position}");
        }
    }

    /// The sources see the same blocks however the host cuts up the sound.
    #[test]
    fn the_hosts_buffers_make_no_difference() {
        let params = with(&[("eq_on", 1.0), ("eq_hc", 1_000.0), ("la_rt", 7.0), ("dr_on", 1.0)]);
        for id in ["lfo1>eq_hc", "env>dr_dr", "note>dr_tn", "pitch>dr_md"] {
            assign(&params, id, 0.4);
        }
        let input = plucks(0.5, 1.0);
        let whole = play_with(&params, &input, input.len());
        assert!(whole == play_with(&params, &input, 32));
        assert!(whole == play_with(&params, &input, 480));
    }

    /// Following a knob exactly, down to the last bit, is what makes the second set of knobs a
    /// drop-in for the first.
    #[test]
    fn an_amount_of_zero_changes_nothing() {
        let input = plucks(0.5, 0.5);
        for stage in Stage::ALL {
            let params = with(&[]);
            let ids: Vec<_> =
                params.layers[0].effect(stage).param_map().into_iter().map(|knob| knob.0).collect();
            for (index, id) in ids.iter().enumerate() {
                let map = params.param_map();
                let (_, param, _) = map.iter().find(|(known, ..)| known == id).unwrap();
                let position = 0.31 + 0.037 * index as f32;
                let value = if id.ends_with("_on") { 1.0 } else { position };
                // SAFETY: as in `set`.
                unsafe { param._internal_set_normalized_value(value) };
            }
            let still = play(&params, &input);
            for id in &ids {
                assign(&params, &format!("lfo1>{id}"), 0.0);
            }
            assert!(still == play(&params, &input), "{stage:?}");
        }
    }

    #[test]
    fn assignments_are_saved_and_older_projects_have_none() {
        let params = with(&[]);
        params.set_copies(0, read_copies("c0 dr_ -\nc7 dr_ -\n"));
        assign(&params, "lfo2>c7_dr_dr", -0.25);
        assign(&params, "m8>rv_mx", 0.1);
        params.assign(2, Assignment::new(Source::Pitch, first("eq_md"), 3.0));
        let saved = params.serialize_fields();
        let other = with(&[]);
        assign(&other, "env>dr_dr", 1.0);
        other.deserialize_fields(&saved);
        for layer in 0..3 {
            assert_eq!(params.assignments(layer), other.assignments(layer));
        }
        assert_eq!(other.assignments(2)[0].amount, 1.0, "as far as a knob goes");
        assert_eq!(other.copies(0)[1].number(), 7);
        other.deserialize_fields(&BTreeMap::new());
        assert!((0..3).all(|layer| other.assignments(layer).is_empty()));

        let text =
            "env>dr_dr 0.5\nzz>dr_dr 1\nenv>dr_tn NaN\nnonsense\nenv>zz_zz 1\nenv>c9_dr_dr 1\n";
        let read = read_assignments(text);
        assert_eq!(read.len(), 3, "{read:?}");
        // Knobs that aren't there don't matter.
        let input = plucks(0.5, 0.3);
        let params = with(&[("dr_on", 1.0)]);
        let still = play(&params, &input);
        params.set_chain(0, Vec::new(), read[1..].to_vec());
        assert!(still == play(&params, &input));
    }

    #[test]
    fn a_copy_keeps_its_number_wherever_it_goes() {
        let params = with(&[]);
        let new = |stage| CopyParams::new(Arc::new(EffectParams::new(stage)), None);
        params.set_copies(0, vec![new(Stage::Drive), new(Stage::Eq), new(Stage::Drive)]);
        let numbers = || -> Vec<u32> { params.copies(0).iter().map(CopyParams::number).collect() };
        assert_eq!(numbers(), [0, 1, 2]);
        assign(&params, "env>c2_dr_dr", 0.5);

        let mut copies = params.copies(0);
        let last = copies.pop().unwrap();
        copies.remove(0);
        params.set_copies(0, copies);
        assert_eq!(numbers(), [1]);
        let mut copies = params.copies(0);
        copies.insert(0, new(Stage::Drive));
        params.set_copies(0, copies);
        assert_eq!(numbers(), [3, 1], "not the number of the one that is gone");
        let mut copies = params.copies(0);
        copies.insert(0, last.clone());
        params.set_copies(0, copies);
        assert_eq!(numbers(), [2, 3, 1], "brought back");
        let mut copies = params.copies(0);
        // Duplicating one by what it saves.
        copies.insert(0, read_copies("c2 dr_ -\n").remove(0));
        params.set_copies(0, copies);
        assert_eq!(numbers(), [4, 2, 3, 1]);
        assert!(Arc::ptr_eq(&params.copies(0)[1].knobs, &last.knobs));
    }

    /// Settings taken once per block would be heard as a buzz at the rate of the blocks, 1,500 Hz.
    /// That lies beside each multiple of it, as far away as the note, clear of its harmonics.
    #[test]
    fn fast_modulation_makes_no_steps() {
        let input = sine(110.0, 0.3, 0.6);
        for stage in Stage::ALL {
            let switch = format!("{}on", stage_prefix(stage));
            let map = with(&[]).layers[0].effect(stage).param_map();
            for (id, ..) in map {
                let params = with(&[(&switch, 1.0), ("la_rt", 10.0)]);
                assign(&params, &format!("lfo1>{id}"), 0.3);
                let buzz = |buffer: usize| {
                    let output = play_with(&params, &input, buffer);
                    let output = &output[9_600..];
                    let mut power = 0.0;
                    let near = |hz: f32| (-2..=2).map(move |side| hz + 10.0 * side as f32);
                    for hz in near(1_390.0).chain(near(1_610.0)) {
                        let (mut re, mut im) = (0.0, 0.0);
                        for (i, x) in output.iter().enumerate() {
                            let window = 0.5 - 0.5 * (TAU * i as f32 / output.len() as f32).cos();
                            let (sin, cos) = (TAU * (hz * i as f32 / RATE).fract()).sin_cos();
                            re += window * cos * x;
                            im += window * sin * x;
                        }
                        power += 8.0 * (re * re + im * im) / (output.len() as f32).powi(2);
                    }
                    10.0 * (power + 1e-20).log10() - power_db(output)
                };
                // Some effects make sound there by themselves, however finely they are moved.
                let level = buzz(512);
                assert!(level < -70.0 || level < buzz(4) + 6.0, "{id}: {level} dB");
            }
        }
    }
}
