use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;

use crate::params::EightfoldParams;

/// Settings that differ from the defaults, by parameter id, in the units of the knob
/// (percentages from 0 to 1, switches 0 or 1).
pub struct Preset {
    pub name: &'static str,
    values: &'static [(&'static str, f32)],
}

pub const PRESETS: &[Preset] = &[
    Preset { name: "Default", values: &[] },
    Preset {
        name: "Small Room",
        values: &[
            ("dl_on", 0.0),
            ("rv_pd", 5.0),
            ("rv_sz", 0.2),
            ("rv_dc", 0.6),
            ("rv_dm", 0.5),
            ("rv_mx", 0.22),
        ],
    },
    Preset {
        name: "Large Hall",
        values: &[
            ("dl_on", 0.0),
            ("rv_pd", 35.0),
            ("rv_sz", 0.8),
            ("rv_dc", 3.8),
            ("rv_dm", 0.45),
            ("rv_mx", 0.32),
        ],
    },
    Preset {
        name: "Ambient Wash",
        values: &[
            ("ch_on", 1.0),
            ("ch_rt", 0.25),
            ("ch_dp", 0.6),
            ("ch_mx", 0.4),
            ("dl_pp", 1.0),
            ("dl_fb", 0.55),
            ("dl_tn", 3500.0),
            ("dl_mx", 0.35),
            ("rv_pd", 25.0),
            ("rv_sz", 1.0),
            ("rv_dc", 9.0),
            ("rv_dm", 0.35),
            ("rv_mx", 0.5),
        ],
    },
    Preset {
        name: "Wide Ping-Pong",
        values: &[("dl_pp", 1.0), ("dl_fb", 0.45), ("dl_mx", 0.35), ("rv_on", 0.0)],
    },
    Preset {
        name: "Slapback",
        values: &[
            ("dl_sy", 0.0),
            ("dl_ms", 110.0),
            ("dl_fb", 0.08),
            ("dl_tn", 4500.0),
            ("dl_mx", 0.3),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        name: "Vocal Polish",
        values: &[
            ("fl_on", 1.0),
            ("fl_lc", 90.0),
            ("eq_on", 1.0),
            ("eq_md", -1.5),
            ("eq_mf", 400.0),
            ("eq_hi", 2.5),
            ("cp_on", 1.0),
            ("cp_th", -22.0),
            ("cp_ra", 3.0),
            ("cp_at", 8.0),
            ("cp_re", 100.0),
            ("cp_mk", 4.0),
            ("dl_mx", 0.1),
            ("dl_fb", 0.2),
            ("dl_tn", 3500.0),
            ("rv_pd", 30.0),
            ("rv_dc", 1.4),
            ("rv_mx", 0.14),
        ],
    },
    Preset {
        name: "Drum Glue",
        values: &[
            ("cp_on", 1.0),
            ("cp_th", -16.0),
            ("cp_ra", 4.0),
            ("cp_at", 25.0),
            ("cp_re", 90.0),
            ("cp_mk", 3.0),
            ("st_on", 1.0),
            ("st_dr", 9.0),
            ("st_mx", 0.35),
            ("dl_on", 0.0),
            ("rv_pd", 0.0),
            ("rv_sz", 0.15),
            ("rv_dc", 0.4),
            ("rv_mx", 0.1),
        ],
    },
    Preset {
        name: "Loud Master",
        values: &[
            ("cp_on", 1.0),
            ("cp_th", -14.0),
            ("cp_ra", 1.8),
            ("cp_at", 30.0),
            ("cp_re", 150.0),
            ("cp_mk", 1.5),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
            ("lm_on", 1.0),
            ("lm_gn", 4.0),
            ("lm_cl", -1.0),
        ],
    },
    Preset {
        name: "Funky Wah",
        values: &[
            ("gt_on", 1.0),
            ("gt_th", -55.0),
            ("wh_on", 1.0),
            ("wh_ev", 1.0),
            ("wh_sn", 0.6),
            ("wh_lo", 350.0),
            ("wh_hi", 2_200.0),
            ("wh_rs", 4.0),
            ("cp_on", 1.0),
            ("cp_th", -24.0),
            ("cp_ra", 4.0),
            ("cp_mk", 4.0),
            ("dl_on", 0.0),
            ("rv_mx", 0.12),
        ],
    },
    Preset {
        name: "Fuzz Lead",
        values: &[
            ("gt_on", 1.0),
            ("gt_th", -50.0),
            ("dr_on", 1.0),
            ("dr_ty", 2.0),
            ("dr_dr", 28.0),
            ("dr_tn", 3_000.0),
            ("dl_fb", 0.3),
            ("dl_md", 0.3),
            ("dl_mx", 0.22),
            ("rv_mx", 0.2),
        ],
    },
    Preset {
        name: "Crunch Rhythm",
        values: &[
            ("gt_on", 1.0),
            ("gt_th", -55.0),
            ("dr_on", 1.0),
            ("dr_ty", 0.0),
            ("dr_dr", 22.0),
            ("dr_tn", 3_500.0),
            ("eq_on", 1.0),
            ("eq_md", 2.5),
            ("eq_mf", 900.0),
            ("dl_on", 0.0),
            ("rv_sz", 0.25),
            ("rv_dc", 0.8),
            ("rv_mx", 0.12),
        ],
    },
    Preset {
        name: "Octave Up",
        values: &[("ps_on", 1.0), ("ps_st", 12.0), ("ps_mx", 0.4), ("dl_on", 0.0), ("rv_mx", 0.2)],
    },
    Preset {
        name: "Lo-Fi Tape",
        values: &[
            ("fl_on", 1.0),
            ("fl_lc", 120.0),
            ("fl_hc", 5_000.0),
            ("st_on", 1.0),
            ("st_dr", 12.0),
            ("cr_on", 1.0),
            ("cr_bt", 10.0),
            ("cr_ds", 2.0),
            ("cr_mx", 0.6),
            ("dl_sy", 0.0),
            ("dl_ms", 180.0),
            ("dl_fb", 0.3),
            ("dl_tn", 3_000.0),
            ("dl_md", 0.6),
            ("dl_mx", 0.25),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        name: "Jet Flanger",
        values: &[
            ("fg_on", 1.0),
            ("fg_rt", 0.12),
            ("fg_dp", 0.9),
            ("fg_fb", 0.75),
            ("dl_on", 0.0),
            ("rv_mx", 0.15),
        ],
    },
    Preset {
        name: "Swirl",
        values: &[
            ("ph_on", 1.0),
            ("ph_rt", 0.3),
            ("ph_dp", 0.8),
            ("ph_fb", 0.6),
            ("tr_on", 1.0),
            ("tr_pn", 1.0),
            ("tr_sy", 1.0),
            ("tr_dv", 8.0),
            ("tr_dp", 0.5),
            ("wd_on", 1.0),
            ("dl_mx", 0.15),
        ],
    },
    // Guitar as other instruments.
    Preset {
        name: "Synth Swell",
        values: &[
            ("fl_on", 1.0),
            ("fl_lc", 80.0),
            ("fl_hc", 5_000.0),
            ("cp_on", 1.0),
            ("cp_th", -32.0),
            ("cp_ra", 6.0),
            ("cp_at", 5.0),
            ("cp_re", 250.0),
            ("cp_mk", 12.0),
            ("dr_on", 1.0),
            ("dr_ty", 0.0),
            ("dr_dr", 16.0),
            ("dr_tn", 2_500.0),
            ("sw_on", 1.0),
            ("sw_at", 350.0),
            ("ch_on", 1.0),
            ("ch_rt", 0.35),
            ("ch_dp", 0.6),
            ("ch_mx", 0.45),
            ("dl_pp", 1.0),
            ("dl_fb", 0.4),
            ("dl_tn", 3_500.0),
            ("dl_mx", 0.25),
            ("rv_pd", 30.0),
            ("rv_sz", 0.85),
            ("rv_dc", 4.5),
            ("rv_mx", 0.35),
        ],
    },
    Preset {
        // Drawbars an octave down, an octave up and a twelfth up beside the played note, held
        // level like an organ's, through a spinning speaker.
        name: "Organ",
        values: &[
            ("fl_on", 1.0),
            ("fl_lc", 50.0),
            ("fl_hc", 6_000.0),
            ("cp_on", 1.0),
            ("cp_th", -36.0),
            ("cp_ra", 10.0),
            ("cp_at", 2.0),
            ("cp_re", 400.0),
            ("cp_mk", 16.0),
            ("st_on", 1.0),
            ("st_dr", 8.0),
            ("ps_on", 1.0),
            ("ps_py", 1.0),
            ("ps_st", -12.0),
            ("ps_s2", 12.0),
            ("ps_l2", 0.7),
            ("ps_s3", 19.0),
            ("ps_l3", 0.45),
            ("ps_mx", 0.6),
            ("sw_on", 1.0),
            ("sw_at", 12.0),
            ("ch_on", 1.0),
            ("ch_rt", 5.0),
            ("ch_dp", 0.3),
            ("ch_mx", 0.3),
            ("tr_on", 1.0),
            ("tr_pn", 1.0),
            ("tr_rt", 6.5),
            ("tr_dp", 0.35),
            ("dl_on", 0.0),
            ("rv_sz", 0.4),
            ("rv_dc", 1.4),
            ("rv_mx", 0.18),
        ],
    },
    Preset {
        // Bowed: no pluck, a nasal body resonance, rosin grit and vibrato.
        name: "Violin",
        values: &[
            ("fl_on", 1.0),
            ("fl_lc", 190.0),
            ("fl_hc", 7_500.0),
            ("eq_on", 1.0),
            ("eq_lo", -3.0),
            ("eq_md", 4.0),
            ("eq_mf", 2_500.0),
            ("cp_on", 1.0),
            ("cp_th", -30.0),
            ("cp_ra", 4.0),
            ("cp_mk", 6.0),
            ("st_on", 1.0),
            ("st_dr", 14.0),
            ("st_tn", 7_000.0),
            ("st_mx", 0.5),
            ("sw_on", 1.0),
            ("sw_at", 180.0),
            ("ch_on", 1.0),
            ("ch_rt", 5.0),
            ("ch_dp", 0.5),
            ("ch_mx", 0.35),
            ("dl_on", 0.0),
            ("rv_pd", 25.0),
            ("rv_sz", 0.7),
            ("rv_dc", 2.5),
            ("rv_mx", 0.3),
        ],
    },
    Preset {
        // A bright pluck with the octave-up string coupled in, slightly out of tune with itself.
        name: "Harpsichord",
        values: &[
            ("fl_on", 1.0),
            ("fl_lc", 180.0),
            ("eq_on", 1.0),
            ("eq_lo", -6.0),
            ("eq_md", -3.0),
            ("eq_mf", 500.0),
            ("eq_hi", 6.0),
            ("eq_hf", 5_000.0),
            ("st_on", 1.0),
            ("st_dr", 10.0),
            ("st_mx", 0.4),
            ("ps_on", 1.0),
            ("ps_py", 1.0),
            ("ps_st", 12.0),
            ("ps_mx", 0.4),
            ("ch_on", 1.0),
            ("ch_rt", 0.8),
            ("ch_dp", 0.15),
            ("ch_mx", 0.25),
            ("dl_on", 0.0),
            ("rv_sz", 0.3),
            ("rv_dc", 1.1),
            ("rv_mx", 0.2),
        ],
    },
    Preset {
        // A Harmon-muted trumpet: thin and nasal with a buzz, the wah opening on every note as a
        // hand would over the mute, and a short swell for the tongued start.
        name: "Muted Trumpet",
        values: &[
            ("gt_on", 1.0),
            ("gt_th", -55.0),
            ("fl_on", 1.0),
            ("fl_lc", 300.0),
            ("fl_hc", 5_500.0),
            ("eq_on", 1.0),
            ("eq_lo", -8.0),
            ("eq_lf", 250.0),
            ("eq_md", 6.0),
            ("eq_mf", 1_600.0),
            ("eq_mq", 2.0),
            ("cp_on", 1.0),
            ("cp_th", -30.0),
            ("cp_ra", 5.0),
            ("cp_mk", 8.0),
            ("wh_on", 1.0),
            ("wh_ev", 1.0),
            ("wh_sn", 0.7),
            ("wh_lo", 500.0),
            ("wh_hi", 2_500.0),
            ("wh_rs", 6.0),
            ("dr_on", 1.0),
            ("dr_ty", 0.0),
            ("dr_dr", 20.0),
            ("dr_tn", 4_000.0),
            ("sw_on", 1.0),
            ("sw_at", 40.0),
            ("dl_on", 0.0),
            ("rv_sz", 0.5),
            ("rv_dc", 1.8),
            ("rv_mx", 0.22),
        ],
    },
    Preset {
        // An octave down in place of the guitar, for single-note bass lines.
        name: "Bass Guitar",
        values: &[
            ("fl_on", 1.0),
            ("fl_hc", 2_500.0),
            ("eq_on", 1.0),
            ("eq_lo", 4.0),
            ("eq_lf", 100.0),
            ("eq_md", -2.0),
            ("eq_mf", 600.0),
            ("cp_on", 1.0),
            ("cp_th", -24.0),
            ("cp_ra", 4.0),
            ("cp_re", 150.0),
            ("cp_mk", 4.0),
            ("ps_on", 1.0),
            ("ps_st", -12.0),
            ("ps_mx", 1.0),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        // Needs a voice on the sidechain. Drive gives the vocoder more harmonics to shape.
        name: "Talking Guitar",
        values: &[
            ("cp_on", 1.0),
            ("cp_th", -30.0),
            ("cp_ra", 6.0),
            ("cp_mk", 10.0),
            ("dr_on", 1.0),
            ("dr_ty", 1.0),
            ("dr_dr", 24.0),
            ("dr_tn", 6_000.0),
            ("vc_on", 1.0),
            ("vc_hs", 0.4),
            ("dl_on", 0.0),
            ("rv_sz", 0.35),
            ("rv_mx", 0.15),
        ],
    },
    Preset {
        // A held note played back as a rising and falling arpeggio, in time with the song.
        name: "Arpeggiator",
        values: &[
            ("cp_on", 1.0),
            ("cp_th", -30.0),
            ("cp_ra", 4.0),
            ("cp_mk", 8.0),
            ("dr_on", 1.0),
            ("dr_dr", 10.0),
            ("sq_on", 1.0),
            ("sq_pt", 3.0),
            ("sq_gl", 0.1),
            ("dl_fb", 0.35),
            ("dl_mx", 0.25),
            ("rv_mx", 0.2),
        ],
    },
    Preset {
        name: "Fifths & Octaves",
        values: &[
            ("ps_on", 1.0),
            ("ps_py", 1.0),
            ("ps_st", 7.0),
            ("ps_s2", 12.0),
            ("ps_l2", 0.6),
            ("ps_mx", 0.45),
            ("dl_mx", 0.15),
            ("rv_mx", 0.2),
        ],
    },
];

impl Preset {
    /// Every parameter's normalized value under this preset, except the bypass.
    fn targets(&self, params: &EightfoldParams) -> Vec<(ParamPtr, f32)> {
        params
            .param_map()
            .into_iter()
            .filter(|(id, ..)| id != "bypass")
            .map(|(id, param, _)| {
                let value = self.values.iter().find(|(name, _)| *name == id);
                // SAFETY: the pointers stay valid as long as `params`, which outlives this call.
                let target = unsafe {
                    match value {
                        Some((_, value)) => param.preview_normalized(*value),
                        None => param.default_normalized_value(),
                    }
                };
                (param, target)
            })
            .collect()
    }

    pub fn apply(&self, params: &EightfoldParams, host: &GuiContext) {
        for (param, target) in self.targets(params) {
            // SAFETY: as in `targets`, and each change is wrapped in its own begin and end.
            unsafe {
                if param.unmodulated_normalized_value() != target {
                    host.raw_begin_set_parameter(param);
                    host.raw_set_parameter_normalized(param, target);
                    host.raw_end_set_parameter(param);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_only_use_known_settings_within_their_range() {
        let params = EightfoldParams::default();
        let map = params.param_map();
        for preset in PRESETS {
            for (id, value) in preset.values {
                let (_, param, _) = map
                    .iter()
                    .find(|(known, ..)| known == id)
                    .unwrap_or_else(|| panic!("{}: no parameter {id}", preset.name));
                // SAFETY: `params` is still alive.
                let stored = unsafe { param.preview_plain(param.preview_normalized(*value)) };
                assert!(
                    (stored - value).abs() <= 1e-3 * value.abs().max(1.0),
                    "{}: {id} = {value} becomes {stored}",
                    preset.name
                );
            }
        }
    }
}
