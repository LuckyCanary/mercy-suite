use nice_plug::prelude::*;

use crate::dsp::chain::Settings;
use crate::dsp::{
    ChorusSettings, CompressorSettings, DelaySettings, EqSettings, FilterSettings, LimiterSettings,
    MAX_DELAY_SECONDS, ReverbSettings, SaturationSettings,
};

/// The ids are stored in projects and presets: changing one loses that setting for existing users.
#[derive(Params)]
pub struct EightfoldParams {
    #[id = "bypass"]
    pub bypass: BoolParam,
    #[nested(group = "Filter")]
    pub filter: FilterParams,
    #[nested(group = "EQ")]
    pub eq: EqParams,
    #[nested(group = "Compressor")]
    pub compressor: CompressorParams,
    #[nested(group = "Saturation")]
    pub saturation: SaturationParams,
    #[nested(group = "Chorus")]
    pub chorus: ChorusParams,
    #[nested(group = "Delay")]
    pub delay: DelayParams,
    #[nested(group = "Reverb")]
    pub reverb: ReverbParams,
    #[nested(group = "Limiter")]
    pub limiter: LimiterParams,
}

#[derive(Params)]
pub struct FilterParams {
    #[id = "fl_on"]
    pub on: BoolParam,
    #[id = "fl_lc"]
    pub low_cut: FloatParam,
    #[id = "fl_hc"]
    pub high_cut: FloatParam,
    #[id = "fl_rs"]
    pub resonance: FloatParam,
}

#[derive(Params)]
pub struct EqParams {
    #[id = "eq_on"]
    pub on: BoolParam,
    #[id = "eq_lo"]
    pub low: FloatParam,
    #[id = "eq_md"]
    pub mid: FloatParam,
    #[id = "eq_mf"]
    pub mid_frequency: FloatParam,
    #[id = "eq_hi"]
    pub high: FloatParam,
}

#[derive(Params)]
pub struct CompressorParams {
    #[id = "cp_on"]
    pub on: BoolParam,
    #[id = "cp_th"]
    pub threshold: FloatParam,
    #[id = "cp_ra"]
    pub ratio: FloatParam,
    #[id = "cp_at"]
    pub attack: FloatParam,
    #[id = "cp_re"]
    pub release: FloatParam,
    #[id = "cp_mk"]
    pub makeup: FloatParam,
}

#[derive(Params)]
pub struct SaturationParams {
    #[id = "st_on"]
    pub on: BoolParam,
    #[id = "st_dr"]
    pub drive: FloatParam,
    #[id = "st_tn"]
    pub tone: FloatParam,
    #[id = "st_mx"]
    pub mix: FloatParam,
}

#[derive(Params)]
pub struct ChorusParams {
    #[id = "ch_on"]
    pub on: BoolParam,
    #[id = "ch_rt"]
    pub rate: FloatParam,
    #[id = "ch_dp"]
    pub depth: FloatParam,
    #[id = "ch_mx"]
    pub mix: FloatParam,
}

#[derive(Params)]
pub struct DelayParams {
    #[id = "dl_on"]
    pub on: BoolParam,
    #[id = "dl_sy"]
    pub sync: BoolParam,
    #[id = "dl_dv"]
    pub division: EnumParam<Division>,
    #[id = "dl_ms"]
    pub time: FloatParam,
    #[id = "dl_fb"]
    pub feedback: FloatParam,
    #[id = "dl_tn"]
    pub tone: FloatParam,
    #[id = "dl_pp"]
    pub ping_pong: BoolParam,
    #[id = "dl_mx"]
    pub mix: FloatParam,
}

#[derive(Params)]
pub struct ReverbParams {
    #[id = "rv_on"]
    pub on: BoolParam,
    #[id = "rv_pd"]
    pub pre_delay: FloatParam,
    #[id = "rv_sz"]
    pub size: FloatParam,
    #[id = "rv_dc"]
    pub decay: FloatParam,
    #[id = "rv_dm"]
    pub damping: FloatParam,
    #[id = "rv_mx"]
    pub mix: FloatParam,
}

#[derive(Params)]
pub struct LimiterParams {
    #[id = "lm_on"]
    pub on: BoolParam,
    #[id = "lm_gn"]
    pub gain: FloatParam,
    #[id = "lm_cl"]
    pub ceiling: FloatParam,
    #[id = "lm_re"]
    pub release: FloatParam,
}

/// Synced delay times, shortest first. T is a triplet, D is dotted.
#[derive(Enum, Clone, Copy, PartialEq)]
pub enum Division {
    #[id = "32"]
    #[name = "1/32"]
    ThirtySecond,
    #[id = "16t"]
    #[name = "1/16 T"]
    SixteenthTriplet,
    #[id = "16"]
    #[name = "1/16"]
    Sixteenth,
    #[id = "8t"]
    #[name = "1/8 T"]
    EighthTriplet,
    #[id = "16d"]
    #[name = "1/16 D"]
    SixteenthDotted,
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
    #[id = "2t"]
    #[name = "1/2 T"]
    HalfTriplet,
    #[id = "4d"]
    #[name = "1/4 D"]
    QuarterDotted,
    #[id = "2"]
    #[name = "1/2"]
    Half,
    #[id = "1"]
    #[name = "1/1"]
    Whole,
}

impl Division {
    fn beats(self) -> f32 {
        match self {
            Self::ThirtySecond => 0.125,
            Self::SixteenthTriplet => 1.0 / 6.0,
            Self::Sixteenth => 0.25,
            Self::EighthTriplet => 1.0 / 3.0,
            Self::SixteenthDotted => 0.375,
            Self::Eighth => 0.5,
            Self::QuarterTriplet => 2.0 / 3.0,
            Self::EighthDotted => 0.75,
            Self::Quarter => 1.0,
            Self::HalfTriplet => 4.0 / 3.0,
            Self::QuarterDotted => 1.5,
            Self::Half => 2.0,
            Self::Whole => 4.0,
        }
    }

    /// Slow tempos can ask for more than the delay holds. Halving keeps the echo on the beat.
    pub fn seconds(self, tempo: f32) -> f32 {
        let mut seconds = self.beats() * 60.0 / tempo;
        while seconds > MAX_DELAY_SECONDS {
            seconds /= 2.0;
        }
        seconds
    }
}

impl EightfoldParams {
    pub fn settings(&self, tempo: f32) -> Settings {
        let Self { filter, eq, compressor, saturation, chorus, delay, reverb, limiter, .. } = self;
        Settings {
            bypass: self.bypass.value(),
            filter: (
                filter.on.value(),
                FilterSettings {
                    low_cut: filter.low_cut.value(),
                    high_cut: filter.high_cut.value(),
                    resonance: filter.resonance.value(),
                },
            ),
            eq: (
                eq.on.value(),
                EqSettings {
                    low_db: eq.low.value(),
                    mid_db: eq.mid.value(),
                    mid_hz: eq.mid_frequency.value(),
                    high_db: eq.high.value(),
                },
            ),
            compressor: (
                compressor.on.value(),
                CompressorSettings {
                    threshold_db: compressor.threshold.value(),
                    ratio: compressor.ratio.value(),
                    attack_ms: compressor.attack.value(),
                    release_ms: compressor.release.value(),
                    makeup_db: compressor.makeup.value(),
                },
            ),
            saturation: (
                saturation.on.value(),
                SaturationSettings {
                    drive_db: saturation.drive.value(),
                    tone_hz: saturation.tone.value(),
                    mix: saturation.mix.value(),
                },
            ),
            chorus: (
                chorus.on.value(),
                ChorusSettings {
                    rate_hz: chorus.rate.value(),
                    depth: chorus.depth.value(),
                    mix: chorus.mix.value(),
                },
            ),
            delay: (
                delay.on.value(),
                DelaySettings {
                    seconds: if delay.sync.value() {
                        delay.division.value().seconds(tempo)
                    } else {
                        delay.time.value() / 1000.0
                    },
                    feedback: delay.feedback.value(),
                    tone_hz: delay.tone.value(),
                    mix: delay.mix.value(),
                    ping_pong: delay.ping_pong.value(),
                },
            ),
            reverb: (
                reverb.on.value(),
                ReverbSettings {
                    pre_delay_seconds: reverb.pre_delay.value() / 1000.0,
                    size: reverb.size.value(),
                    decay_seconds: reverb.decay.value(),
                    damping: reverb.damping.value(),
                    mix: reverb.mix.value(),
                },
            ),
            limiter: (
                limiter.on.value(),
                LimiterSettings {
                    gain_db: limiter.gain.value(),
                    ceiling_db: limiter.ceiling.value(),
                    release_ms: limiter.release.value(),
                },
            ),
        }
    }
}

impl Default for EightfoldParams {
    fn default() -> Self {
        Self {
            bypass: BoolParam::new("Bypass", false).make_bypass(),
            filter: FilterParams {
                on: switch("Filter", false),
                low_cut: hertz("Filter Low Cut", 20.0, 20.0, 2_000.0),
                high_cut: hertz("Filter High Cut", 20_000.0, 200.0, 20_000.0),
                resonance: FloatParam::new("Filter Resonance", 0.707, skewed(0.5, 8.0, 0.5))
                    .with_value_to_string(formatters::v2s_f32_rounded(2)),
            },
            eq: EqParams {
                on: switch("EQ", false),
                low: decibels("EQ Low", 0.0, -15.0, 15.0),
                mid: decibels("EQ Mid", 0.0, -15.0, 15.0),
                mid_frequency: hertz("EQ Mid Freq", 1_000.0, 200.0, 8_000.0),
                high: decibels("EQ High", 0.0, -15.0, 15.0),
            },
            compressor: CompressorParams {
                on: switch("Compressor", false),
                threshold: decibels("Compressor Threshold", -18.0, -60.0, 0.0),
                ratio: FloatParam::new("Compressor Ratio", 3.0, skewed(1.0, 20.0, 0.4))
                    .with_value_to_string(formatters::v2s_compression_ratio(1))
                    .with_string_to_value(formatters::s2v_compression_ratio()),
                attack: milliseconds("Compressor Attack", 10.0, 0.5, 100.0),
                release: milliseconds("Compressor Release", 120.0, 20.0, 1_000.0),
                makeup: decibels("Compressor Makeup", 0.0, 0.0, 24.0),
            },
            saturation: SaturationParams {
                on: switch("Saturation", false),
                drive: decibels("Saturation Drive", 9.0, 0.0, 36.0),
                tone: hertz("Saturation Tone", 20_000.0, 1_000.0, 20_000.0),
                mix: percent("Saturation Mix", 1.0),
            },
            chorus: ChorusParams {
                on: switch("Chorus", false),
                rate: FloatParam::new("Chorus Rate", 0.6, skewed(0.05, 5.0, 0.4))
                    .with_unit(" Hz")
                    .with_value_to_string(formatters::v2s_f32_rounded(2)),
                depth: percent("Chorus Depth", 0.5),
                mix: percent("Chorus Mix", 0.5),
            },
            delay: DelayParams {
                on: switch("Delay", true),
                sync: BoolParam::new("Delay Sync", true),
                division: EnumParam::new("Delay Division", Division::Quarter),
                time: milliseconds("Delay Time", 350.0, 1.0, 2_000.0),
                feedback: percent_up_to("Delay Feedback", 0.35, 0.95),
                tone: hertz("Delay Tone", 6_000.0, 500.0, 20_000.0),
                ping_pong: BoolParam::new("Delay Ping-pong", false),
                mix: percent("Delay Mix", 0.2),
            },
            reverb: ReverbParams {
                on: switch("Reverb", true),
                pre_delay: FloatParam::new("Reverb Pre-delay", 15.0, skewed(0.0, 200.0, 0.5))
                    .with_unit(" ms")
                    .with_value_to_string(formatters::v2s_f32_rounded(0)),
                size: percent("Reverb Size", 0.5),
                decay: FloatParam::new("Reverb Decay", 1.8, skewed(0.2, 20.0, 0.35))
                    .with_unit(" s")
                    .with_value_to_string(formatters::v2s_f32_rounded(1)),
                damping: percent("Reverb Damping", 0.4),
                mix: percent("Reverb Mix", 0.25),
            },
            limiter: LimiterParams {
                on: switch("Limiter", false),
                gain: decibels("Limiter Gain", 0.0, 0.0, 24.0),
                ceiling: decibels("Limiter Ceiling", -0.3, -12.0, 0.0),
                release: milliseconds("Limiter Release", 100.0, 10.0, 1_000.0),
            },
        }
    }
}

fn switch(effect: &str, on: bool) -> BoolParam {
    BoolParam::new(format!("{effect} On"), on)
}

fn skewed(min: f32, max: f32, factor: f32) -> FloatRange {
    FloatRange::Skewed { min, max, factor }
}

/// Puts the geometric middle at the centre of the knob, which is where an even sweep needs it.
fn logarithmic(min: f32, max: f32) -> FloatRange {
    let middle = ((min * max).sqrt() - min) / (max - min);
    skewed(min, max, 0.5f32.ln() / middle.ln())
}

fn hertz(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, logarithmic(min, max))
        .with_value_to_string(formatters::v2s_f32_hz_then_khz(0))
        .with_string_to_value(formatters::s2v_f32_hz_then_khz())
}

fn milliseconds(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, logarithmic(min, max))
        .with_unit(" ms")
        .with_value_to_string(formatters::v2s_f32_rounded(if min < 1.0 { 1 } else { 0 }))
}

fn decibels(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min, max })
        .with_unit(" dB")
        .with_value_to_string(formatters::v2s_f32_rounded(1))
}

fn percent(name: &str, default: f32) -> FloatParam {
    percent_up_to(name, default, 1.0)
}

fn percent_up_to(name: &str, default: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max })
        .with_unit("%")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}
