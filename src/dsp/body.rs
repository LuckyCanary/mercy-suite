use super::svf::{BUTTERWORTH_Q, Coefficients, Svf};
use super::{db_to_gain, flush};

const MODES: usize = 16;

/// What a synthesized tone resonates in.
#[derive(Clone, Copy, PartialEq)]
pub enum BodyKind {
    /// The bare oscillator.
    None,
    Violin,
}

struct Voicing {
    low_cut_hz: f32,
    top_hz: f32,
    /// How much of the tone is heard beside the resonances.
    direct: f32,
    /// The frequency, how long it rings as a Q, and the level of each resonance.
    modes: [[f32; 3]; MODES],
    /// Makes a saw about as loud as without a body.
    trim_db: f32,
}

/// The air in the body, three of the whole box, the many small parts of the plates, then the
/// bridge, which lifts what is around 2 to 3 kHz. They stay where they are whatever the note, so
/// each note has a colour of its own and vibrato makes the harmonics shimmer.
const VIOLIN: [[f32; 3]; MODES] = [
    [275.0, 14.0, 1.0],
    [405.0, 22.0, -0.5],
    [458.0, 24.0, 1.1],
    [542.0, 24.0, -1.1],
    [705.0, 24.0, 0.6],
    [860.0, 26.0, -0.7],
    [1_040.0, 26.0, 0.6],
    [1_270.0, 26.0, -0.45],
    [1_530.0, 24.0, 0.5],
    [1_840.0, 22.0, -0.7],
    [2_180.0, 18.0, 0.9],
    [2_520.0, 16.0, -1.1],
    [2_930.0, 14.0, 1.0],
    [3_450.0, 14.0, -0.7],
    [4_150.0, 12.0, 0.45],
    [5_200.0, 10.0, -0.3],
];

impl BodyKind {
    fn voicing(self) -> Option<Voicing> {
        match self {
            Self::None => None,
            Self::Violin => Some(Voicing {
                low_cut_hz: 190.0,
                top_hz: 6_500.0,
                direct: 0.22,
                modes: VIOLIN,
                trim_db: 8.0,
            }),
        }
    }
}

/// The fixed resonances of an instrument, tuned by hand rather than measured.
pub struct Body {
    sample_rate: f32,
    kind: BodyKind,
    direct: f32,
    levels: [f32; MODES],
    modes: [Coefficients; MODES],
    cuts: [Coefficients; 2],
    mode_filters: [Svf; MODES],
    cut_filters: [Svf; 2],
}

impl Body {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            kind: BodyKind::None,
            direct: 1.0,
            levels: [0.0; MODES],
            modes: Default::default(),
            cuts: Default::default(),
            mode_filters: Default::default(),
            cut_filters: Default::default(),
        }
    }

    pub fn kind(&self) -> BodyKind {
        self.kind
    }

    /// Changes at once, which clicks unless it is silent.
    pub fn take(&mut self, kind: BodyKind) {
        self.kind = kind;
        self.reset();
        let Some(voicing) = kind.voicing() else { return };
        let trim = db_to_gain(voicing.trim_db);
        self.direct = trim * voicing.direct;
        self.levels = voicing.modes.map(|[.., level]| trim * level);
        self.modes =
            voicing.modes.map(|[hz, q, _]| Coefficients::band_pass(self.sample_rate, hz, q));
        self.cuts = [
            Coefficients::high_pass(self.sample_rate, voicing.low_cut_hz, BUTTERWORTH_Q),
            Coefficients::low_pass(self.sample_rate, voicing.top_hz, BUTTERWORTH_Q),
        ];
    }

    pub fn process(&mut self, tone: f32) -> f32 {
        if self.kind == BodyKind::None {
            return tone;
        }
        let resonances = self.modes.iter().zip(&mut self.mode_filters).zip(self.levels);
        let sound = resonances.fold(self.direct * tone, |sum, ((c, filter), level)| {
            sum + level * filter.process(c, tone)
        });
        let cuts = self.cuts.iter().zip(&mut self.cut_filters);
        flush(cuts.fold(sound, |sound, (c, filter)| filter.process(c, sound)))
    }

    pub fn reset(&mut self) {
        self.mode_filters = Default::default();
        self.cut_filters = Default::default();
    }
}
