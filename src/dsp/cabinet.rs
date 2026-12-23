use super::slot::Effect;
use super::smooth::Smooth;
use super::svf::{Coefficients, Svf};
use super::{Frame, lerp};

#[derive(Clone, Copy, PartialEq)]
pub enum CabinetKind {
    /// One 12" speaker in an open back: loose lows, bright.
    Combo,
    /// Four 12" speakers in a closed box: a firm bass thump and a biting upper mid.
    British,
    /// Two 12" speakers, scooped in the mids and clear on top.
    American,
    /// Eight 10" speakers for bass: deep, with little above 4 kHz.
    Bass,
}

#[derive(Clone)]
pub struct CabinetSettings {
    pub kind: CabinetKind,
    /// The upper mids where pick attack lives, in dB either way.
    pub presence_db: f32,
    pub mix: f32,
}

/// How a cabinet shapes the sound, as filters: the speaker's resonance where the lows give out,
/// a dip in the low mids, the peaks of the cone, and the steep fall above the speaker's range,
/// which takes away the fizz of drive played straight into an interface.
struct Voicing {
    low_hz: f32,
    /// How much the resonance stands out where the lows give out.
    low_q: f32,
    dip_hz: f32,
    dip_db: f32,
    peak_hz: f32,
    peak_db: f32,
    top_hz: f32,
}

impl CabinetKind {
    fn voicing(self) -> Voicing {
        match self {
            Self::Combo => Voicing {
                low_hz: 90.0,
                low_q: 1.2,
                dip_hz: 500.0,
                dip_db: -2.0,
                peak_hz: 2_500.0,
                peak_db: 3.0,
                top_hz: 5_500.0,
            },
            Self::British => Voicing {
                low_hz: 80.0,
                low_q: 1.6,
                dip_hz: 450.0,
                dip_db: -3.0,
                peak_hz: 3_200.0,
                peak_db: 5.0,
                top_hz: 5_000.0,
            },
            Self::American => Voicing {
                low_hz: 70.0,
                low_q: 1.0,
                dip_hz: 400.0,
                dip_db: -5.0,
                peak_hz: 2_200.0,
                peak_db: 2.0,
                top_hz: 6_500.0,
            },
            Self::Bass => Voicing {
                low_hz: 45.0,
                low_q: 1.2,
                dip_hz: 300.0,
                dip_db: -2.0,
                peak_hz: 800.0,
                peak_db: 2.0,
                top_hz: 4_000.0,
            },
        }
    }
}

/// A guitar speaker cabinet, for drive played straight into an interface.
pub struct Cabinet {
    sample_rate: f32,
    kind: Option<CabinetKind>,
    /// The presence the filters were last set for, and where it is heading.
    presence_db: f32,
    presence: Smooth,
    /// Low cut, dip, peak, presence, then two low-pass stages for 24 dB an octave.
    coefficients: [Coefficients; 6],
    filters: [[Svf; 6]; 2],
    mix: Smooth,
}

impl Cabinet {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            kind: None,
            presence_db: 0.0,
            presence: Smooth::new(sample_rate, 30.0),
            coefficients: [Coefficients::default(); 6],
            filters: Default::default(),
            mix: Smooth::new(sample_rate, 20.0),
        }
    }

    fn aim(&mut self, kind: CabinetKind, presence_db: f32) {
        let rate = self.sample_rate;
        let v = kind.voicing();
        self.coefficients = [
            Coefficients::high_pass(rate, v.low_hz, v.low_q),
            Coefficients::bell(rate, v.dip_hz, 0.8, v.dip_db),
            Coefficients::bell(rate, v.peak_hz, 1.2, v.peak_db),
            Coefficients::bell(rate, 4_000.0, 0.7, presence_db),
            Coefficients::low_pass(rate, v.top_hz, 0.54),
            Coefficients::low_pass(rate, v.top_hz, 1.31),
        ];
        self.kind = Some(kind);
        self.presence_db = presence_db;
    }
}

impl Effect for Cabinet {
    type Settings = CabinetSettings;

    fn process(&mut self, settings: &CabinetSettings, frames: &mut [Frame]) {
        self.presence.set(settings.presence_db);
        let presence = self.presence.advance(frames.len());
        // A different cabinet is a different box: it changes at once, as switching one would.
        if self.kind != Some(settings.kind) || (presence - self.presence_db).abs() > 0.05 {
            self.aim(settings.kind, presence);
        }
        self.mix.set(settings.mix);
        for frame in frames {
            let mix = self.mix.next();
            for (sample, filters) in frame.iter_mut().zip(&mut self.filters) {
                let shaped = filters
                    .iter_mut()
                    .zip(&self.coefficients)
                    .fold(*sample, |sound, (filter, c)| filter.process(c, sound));
                *sample = lerp(*sample, shaped, mix);
            }
        }
    }

    fn reset(&mut self) {
        self.filters = Default::default();
        self.mix.reset();
        self.presence.reset();
        self.kind = None;
    }
}
