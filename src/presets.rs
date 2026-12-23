use crate::dsp::Stage;

/// Groups of presets, each its own list in the menu.
#[derive(Clone, Copy, PartialEq)]
pub enum Bank {
    CleanSpace,
    Drive,
    Modulation,
    Rhythm,
    Pitch,
    Strings,
    Winds,
    Keys,
    Synths,
    Tunings,
    Mixing,
}

impl Bank {
    pub const ALL: [Bank; 11] = [
        Bank::CleanSpace,
        Bank::Drive,
        Bank::Modulation,
        Bank::Rhythm,
        Bank::Pitch,
        Bank::Strings,
        Bank::Winds,
        Bank::Keys,
        Bank::Synths,
        Bank::Tunings,
        Bank::Mixing,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Bank::CleanSpace => "Clean & Space",
            Bank::Drive => "Drive & Sustain",
            Bank::Modulation => "Modulation",
            Bank::Rhythm => "Rhythm & Glitch",
            Bank::Pitch => "Pitch & Harmony",
            Bank::Strings => "Strings",
            Bank::Winds => "Brass & Winds",
            Bank::Keys => "Keys",
            Bank::Synths => "Synths",
            Bank::Tunings => "Bass & Tunings",
            Bank::Mixing => "Mixing",
        }
    }
}

/// Settings that differ from the defaults, by the parameter ids of the first layer, in the units of the knob
/// (percentages from 0 to 1, switches 0 or 1). `("env>dr_dr", 0.5)` lets the envelope raise the drive
/// by up to half its range: see [`Assignment::read`](crate::modulation::Assignment::read).
pub type Values = &'static [(&'static str, f32)];

pub struct Preset {
    pub name: &'static str,
    pub bank: Bank,
    pub values: Values,
}

pub const PRESETS: &[Preset] = &[
    Preset { name: "Default", bank: Bank::CleanSpace, values: &[] },
    Preset {
        name: "Small Room",
        bank: Bank::CleanSpace,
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
        bank: Bank::CleanSpace,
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
        // A huge hall whose tail climbs an octave on every pass, like a choir above the guitar.
        name: "Shimmer Hall",
        bank: Bank::CleanSpace,
        values: &[
            ("dl_fb", 0.4),
            ("dl_mx", 0.2),
            ("rv_pd", 40.0),
            ("rv_sz", 0.9),
            ("rv_dc", 6.0),
            ("rv_dm", 0.3),
            ("rv_sh", 0.8),
            ("rv_mx", 0.4),
        ],
    },
    Preset {
        // A long hall that waits behind the playing and blooms whenever the notes stop.
        name: "Blooming Hall",
        bank: Bank::CleanSpace,
        values: &[
            ("dl_on", 0.0),
            ("rv_ty", 3.0),
            ("rv_pd", 30.0),
            ("rv_sz", 0.8),
            ("rv_dc", 7.0),
            ("rv_dm", 0.35),
            ("rv_lc", 180.0),
            ("rv_hc", 8_000.0),
            ("rv_md", 0.5),
            ("rv_dk", 0.6),
            ("rv_mx", 0.5),
        ],
    },
    Preset {
        name: "Studio Plate",
        bank: Bank::CleanSpace,
        values: &[
            ("dl_on", 0.0),
            ("rv_ty", 1.0),
            ("rv_pd", 20.0),
            ("rv_dc", 2.4),
            ("rv_dm", 0.3),
            ("rv_lc", 200.0),
            ("rv_md", 0.15),
            ("rv_mx", 0.28),
        ],
    },
    Preset {
        // The splashing tank of an old combo with its tremolo on.
        name: "Surf Spring",
        bank: Bank::CleanSpace,
        values: &[
            ("tr_on", 1.0),
            ("tr_rt", 5.5),
            ("tr_dp", 0.35),
            ("dl_on", 0.0),
            ("rv_ty", 2.0),
            ("rv_pd", 0.0),
            ("rv_dc", 2.8),
            ("rv_dm", 0.2),
            ("rv_lc", 150.0),
            ("rv_mx", 0.4),
        ],
    },
    Preset {
        name: "Ambient Wash",
        bank: Bank::CleanSpace,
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
        bank: Bank::CleanSpace,
        values: &[("dl_pp", 1.0), ("dl_fb", 0.45), ("dl_mx", 0.35), ("rv_on", 0.0)],
    },
    Preset {
        name: "Slapback",
        bank: Bank::CleanSpace,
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
        bank: Bank::Mixing,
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
        bank: Bank::Mixing,
        values: &[
            ("ly_lv", -2.5),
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
        bank: Bank::Mixing,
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
        bank: Bank::Modulation,
        values: &[
            ("ly_lv", 3.0),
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
            ("cp_mk", 9.0),
            ("dl_on", 0.0),
            ("rv_mx", 0.12),
        ],
    },
    Preset {
        name: "Fuzz Lead",
        bank: Bank::Drive,
        values: &[
            ("ly_lv", -16.0),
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
        bank: Bank::Drive,
        values: &[
            ("ly_lv", -5.0),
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
        // A square an octave under every note, into fuzz: huge single-note riffs.
        name: "Octave Fuzz",
        bank: Bank::Drive,
        values: &[
            ("oc_on", 1.0),
            ("oc_o1", 0.8),
            ("oc_dr", 0.7),
            ("oc_tn", 900.0),
            ("dr_on", 1.0),
            ("dr_ty", 2.0),
            ("dr_dr", 24.0),
            ("dr_tn", 2_500.0),
            ("dl_on", 0.0),
            ("rv_mx", 0.12),
            ("ly_lv", -17.0),
        ],
    },
    Preset {
        // Distortion through a closed-back four-by-twelve, for high-gain rhythm straight to the desk.
        name: "British Stack",
        bank: Bank::Drive,
        values: &[
            ("ly_lv", -10.0),
            ("gt_on", 1.0),
            ("gt_th", -50.0),
            ("dr_on", 1.0),
            ("dr_ty", 1.0),
            ("dr_dr", 26.0),
            ("dr_tn", 5_000.0),
            ("cb_on", 1.0),
            ("cb_pr", 2.0),
            ("dl_on", 0.0),
            ("rv_sz", 0.25),
            ("rv_dc", 0.8),
            ("rv_mx", 0.1),
        ],
    },
    Preset {
        // A lightly pushed open-back combo: a DI'd guitar that sounds like a miked amp.
        name: "Clean Combo",
        bank: Bank::CleanSpace,
        values: &[
            ("cp_on", 1.0),
            ("cp_th", -22.0),
            ("cp_ra", 3.0),
            ("cp_mk", 1.0),
            ("st_on", 1.0),
            ("st_dr", 8.0),
            ("cb_on", 1.0),
            ("cb_ty", 0.0),
            ("dl_on", 0.0),
            ("rv_sz", 0.35),
            ("rv_dc", 1.2),
            ("rv_mx", 0.18),
        ],
    },
    Preset {
        // A scooped, sparkling two-by-twelve that only breaks up when dug into.
        name: "American Clean",
        bank: Bank::CleanSpace,
        values: &[
            ("am_on", 1.0),
            ("am_ty", 0.0),
            ("am_lv", 3.0),
            ("am_gn", 16.0),
            ("am_tr", 2.0),
            ("cb_on", 1.0),
            ("cb_ty", 2.0),
            ("dl_on", 0.0),
            ("rv_sz", 0.4),
            ("rv_dc", 1.8),
            ("rv_mx", 0.2),
        ],
    },
    Preset {
        // Clean when played softly, crunchy when played hard: the picking hand is the gain knob.
        name: "Edge of Breakup",
        bank: Bank::Drive,
        values: &[
            ("am_on", 1.0),
            ("am_ty", 1.0),
            ("am_lv", -5.0),
            ("am_gn", 12.0),
            ("am_ms", 8.0),
            ("cb_on", 1.0),
            ("cb_ty", 0.0),
            ("dl_on", 0.0),
            ("rv_sz", 0.25),
            ("rv_dc", 0.8),
            ("rv_mx", 0.1),
        ],
    },
    Preset {
        // A cranked power stage does much of the work, so chords sag and bloom.
        name: "Classic Rock Amp",
        bank: Bank::Drive,
        values: &[
            ("gt_on", 1.0),
            ("gt_th", -55.0),
            ("am_on", 1.0),
            ("am_ty", 1.0),
            ("am_lv", -11.0),
            ("am_gn", 24.0),
            ("am_ms", 14.0),
            ("am_md", 2.0),
            ("cb_on", 1.0),
            ("cb_ty", 1.0),
            ("dl_on", 0.0),
            ("rv_sz", 0.25),
            ("rv_dc", 0.8),
            ("rv_mx", 0.1),
        ],
    },
    Preset {
        // An overdrive with little gain in front keeps the lows tight, as many players do.
        name: "Tight Metal",
        bank: Bank::Drive,
        values: &[
            ("gt_on", 1.0),
            ("gt_th", -50.0),
            ("dr_on", 1.0),
            ("dr_dr", 6.0),
            ("dr_tn", 6_000.0),
            ("am_on", 1.0),
            ("am_ty", 2.0),
            ("am_lv", -13.0),
            ("am_gn", 20.0),
            ("am_ms", 4.0),
            ("am_bs", 3.0),
            ("am_md", -2.0),
            ("am_tr", 2.0),
            ("cb_on", 1.0),
            ("cb_ty", 1.0),
            ("cb_pr", 2.0),
            ("dl_on", 0.0),
            ("rv_mx", 0.06),
        ],
    },
    Preset {
        // For a bass guitar: a tube head with some growl into an eight-by-ten.
        name: "Bass Amp",
        bank: Bank::Tunings,
        values: &[
            ("cp_on", 1.0),
            ("cp_th", -22.0),
            ("cp_ra", 3.0),
            ("am_on", 1.0),
            ("am_ty", 3.0),
            ("am_lv", -4.0),
            ("am_gn", 20.0),
            ("am_ms", 8.0),
            ("cb_on", 1.0),
            ("cb_ty", 3.0),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        // Few bits at a low sample rate, like an old game console.
        name: "8-Bit",
        bank: Bank::Drive,
        values: &[
            ("cr_on", 1.0),
            ("cr_bt", 5.0),
            ("cr_ds", 8.0),
            ("cr_mx", 0.7),
            ("dl_fb", 0.3),
            ("dl_mx", 0.2),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        name: "Octave Up",
        bank: Bank::Pitch,
        values: &[("ps_on", 1.0), ("ps_st", 12.0), ("ps_mx", 0.4), ("dl_on", 0.0), ("rv_mx", 0.2)],
    },
    Preset {
        // One and two octaves below under the full guitar, for riffs that shake the floor.
        name: "Deep Sub",
        bank: Bank::Pitch,
        values: &[
            ("oc_on", 1.0),
            ("oc_o1", 0.6),
            ("oc_o2", 0.4),
            ("oc_tn", 400.0),
            ("dl_on", 0.0),
            ("rv_mx", 0.1),
        ],
    },
    Preset {
        name: "Lo-Fi Tape",
        bank: Bank::Drive,
        values: &[
            ("ly_lv", -2.0),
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
        // Ring modulated half and half with the guitar: clanging, bell-like overtones.
        name: "Ring Bells",
        bank: Bank::Modulation,
        values: &[
            ("rm_on", 1.0),
            ("rm_fq", 660.0),
            ("rm_mx", 0.55),
            ("dl_fb", 0.35),
            ("dl_mx", 0.25),
            ("rv_sz", 0.7),
            ("rv_mx", 0.3),
        ],
    },
    Preset {
        // The guitar beside itself shifted up 1.5 Hz: a phaser that seems to rise forever.
        name: "Barber Pole",
        bank: Bank::Modulation,
        values: &[("rm_on", 1.0), ("rm_md", 1.0), ("rm_fq", 1.5), ("rm_mx", 0.5), ("dl_on", 0.0)],
    },
    Preset {
        name: "Jet Flanger",
        bank: Bank::Modulation,
        values: &[
            ("lm_on", 1.0),
            ("tm_ou", -3.0),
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
        bank: Bank::Modulation,
        values: &[
            ("lm_on", 1.0),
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
    Preset {
        // The wah swept back and forth on its own, a slow throb under chords.
        name: "Auto-Wah",
        bank: Bank::Modulation,
        values: &[
            ("ly_lv", 6.0),
            ("wh_on", 1.0),
            ("wh_rt", 1.2),
            ("wh_lo", 400.0),
            ("wh_hi", 2_000.0),
            ("wh_rs", 4.0),
            ("dl_on", 0.0),
            ("rv_mx", 0.12),
        ],
    },
    Preset {
        // A resonant low-pass that opens with each pick attack and closes as the note fades.
        name: "Envelope Filter",
        bank: Bank::Modulation,
        values: &[
            ("cp_on", 1.0),
            ("cp_th", -24.0),
            ("cp_ra", 4.0),
            ("cp_mk", 2.0),
            ("sf_on", 1.0),
            ("sf_st", 0.0),
            ("sf_ct", 250.0),
            ("sf_rs", 5.0),
            ("sf_ev", 0.85),
            ("dl_on", 0.0),
            ("rv_mx", 0.12),
        ],
    },
    Preset {
        // The envelope turned around: attacks start bright and sink into a dark tail.
        name: "Downward Envelope",
        bank: Bank::Modulation,
        values: &[
            ("ly_lv", -3.0),
            ("sf_on", 1.0),
            ("sf_st", 0.0),
            ("sf_ct", 3_000.0),
            ("sf_rs", 4.0),
            ("sf_ev", -0.8),
            ("dl_on", 0.0),
            ("rv_mx", 0.15),
        ],
    },
    Preset {
        name: "Surf Tremolo",
        bank: Bank::Modulation,
        values: &[
            ("ly_lv", 2.0),
            ("tr_on", 1.0),
            ("tr_rt", 6.0),
            ("tr_dp", 0.65),
            ("cb_on", 1.0),
            ("cb_ty", 0.0),
            ("dl_on", 0.0),
            ("rv_pd", 10.0),
            ("rv_sz", 0.4),
            ("rv_dc", 2.5),
            ("rv_dm", 0.2),
            ("rv_mx", 0.35),
        ],
    },
    Preset {
        // A spinning speaker on its slow speed; switch Rotary Fast to speed it up.
        name: "Rotary Speaker",
        bank: Bank::Modulation,
        values: &[
            ("st_on", 1.0),
            ("st_dr", 6.0),
            ("ro_on", 1.0),
            ("ro_dp", 0.8),
            ("dl_on", 0.0),
            ("rv_mx", 0.15),
        ],
    },
    Preset {
        name: "Vintage Phaser",
        bank: Bank::Modulation,
        values: &[
            ("ph_on", 1.0),
            ("ph_rt", 0.6),
            ("ph_dp", 0.7),
            ("ph_cf", 600.0),
            ("ph_fb", 0.3),
            ("dl_on", 0.0),
            ("rv_mx", 0.12),
        ],
    },
    Preset {
        // Chords chopped into sixteenths in the trance pattern, trailing into delay and reverb.
        name: "Trance Gate",
        bank: Bank::Rhythm,
        values: &[
            ("ly_lv", 3.0),
            ("tg_on", 1.0),
            ("tg_ln", 0.6),
            ("dl_pp", 1.0),
            ("dl_fb", 0.35),
            ("dl_mx", 0.25),
            ("rv_sz", 0.7),
            ("rv_dc", 3.0),
            ("rv_mx", 0.3),
        ],
    },
    Preset {
        name: "Gallop Chop",
        bank: Bank::Rhythm,
        values: &[
            ("tg_on", 1.0),
            ("tg_pt", 4.0),
            ("tg_dv", 5.0),
            ("tg_ln", 0.8),
            ("dl_on", 0.0),
            ("rv_mx", 0.15),
        ],
    },
    Preset {
        // Ducks on every beat and swells back, as if a kick drum were squeezing it.
        name: "Sidechain Pump",
        bank: Bank::Rhythm,
        values: &[
            ("ly_lv", 2.0),
            ("pu_on", 1.0),
            ("pu_dp", 0.8),
            ("dl_mx", 0.2),
            ("rv_sz", 0.9),
            ("rv_dc", 5.0),
            ("rv_mx", 0.4),
        ],
    },
    Preset {
        // Hold Glitch Hold (or automate it) to repeat the last sixteenth.
        name: "Stutter",
        bank: Bank::Rhythm,
        values: &[("gl_on", 1.0), ("dl_on", 0.0), ("rv_mx", 0.12)],
    },
    Preset {
        // Hold Glitch Hold to play the last eighth backwards, over and over.
        name: "Reverse Slice",
        bank: Bank::Rhythm,
        values: &[("gl_on", 1.0), ("gl_md", 1.0), ("gl_dv", 5.0), ("rv_mx", 0.2)],
    },
    Preset {
        // Hold Glitch Hold and the tape winds down; let go and it spins back up.
        name: "Tape Stop",
        bank: Bank::Rhythm,
        values: &[("gl_on", 1.0), ("gl_md", 2.0), ("gl_st", 900.0), ("dl_on", 0.0)],
    },
    Preset {
        // An octave down in place of the guitar, for single-note bass lines.
        name: "Bass Guitar",
        bank: Bank::Tunings,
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
    // Tunings: the whole guitar shifted down, chords and all. Poly mode delays the sound by
    // 85 ms, which the DAW makes up for in playback; monitoring live, the delay can be felt.
    // A single string can't be retuned on its own, so the drop tunings start from a guitar
    // already tuned to Drop D.
    Preset {
        name: "Half Step Down",
        bank: Bank::Tunings,
        values: &[
            ("ps_on", 1.0),
            ("ps_py", 1.0),
            ("ps_st", -1.0),
            ("ps_mx", 1.0),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        name: "Whole Step Down",
        bank: Bank::Tunings,
        values: &[
            ("ps_on", 1.0),
            ("ps_py", 1.0),
            ("ps_st", -2.0),
            ("ps_mx", 1.0),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        name: "C Standard",
        bank: Bank::Tunings,
        values: &[
            ("ps_on", 1.0),
            ("ps_py", 1.0),
            ("ps_st", -4.0),
            ("ps_mx", 1.0),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        name: "B Standard",
        bank: Bank::Tunings,
        values: &[
            ("ps_on", 1.0),
            ("ps_py", 1.0),
            ("ps_st", -5.0),
            ("ps_mx", 1.0),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        name: "A Standard",
        bank: Bank::Tunings,
        values: &[
            ("ps_on", 1.0),
            ("ps_py", 1.0),
            ("ps_st", -7.0),
            ("ps_mx", 1.0),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        name: "Drop C (from Drop D)",
        bank: Bank::Tunings,
        values: &[
            ("ps_on", 1.0),
            ("ps_py", 1.0),
            ("ps_st", -2.0),
            ("ps_mx", 1.0),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        name: "Drop B (from Drop D)",
        bank: Bank::Tunings,
        values: &[
            ("ps_on", 1.0),
            ("ps_py", 1.0),
            ("ps_st", -3.0),
            ("ps_mx", 1.0),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        name: "Drop A (from Drop D)",
        bank: Bank::Tunings,
        values: &[
            ("ps_on", 1.0),
            ("ps_py", 1.0),
            ("ps_st", -5.0),
            ("ps_mx", 1.0),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
        ],
    },
    // Guitar as other instruments.
    Preset {
        name: "Synth Swell",
        bank: Bank::Synths,
        values: &[
            ("ly_lv", 4.0),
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
        bank: Bank::Keys,
        values: &[
            ("ly_lv", -9.0),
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
            ("ro_on", 1.0),
            ("ro_fs", 1.0),
            ("ro_dp", 0.8),
            ("dl_on", 0.0),
            ("rv_sz", 0.4),
            ("rv_dc", 1.4),
            ("rv_mx", 0.18),
        ],
    },
    Preset {
        // The same drawbars with the rotary speaker turning slowly, for ballads.
        name: "Organ Chorale",
        bank: Bank::Keys,
        values: &[
            ("ly_lv", -9.0),
            ("fl_on", 1.0),
            ("fl_lc", 50.0),
            ("fl_hc", 6_000.0),
            ("cp_on", 1.0),
            ("cp_th", -36.0),
            ("cp_ra", 10.0),
            ("cp_at", 2.0),
            ("cp_re", 400.0),
            ("cp_mk", 16.0),
            ("ps_on", 1.0),
            ("ps_py", 1.0),
            ("ps_st", -12.0),
            ("ps_s2", 12.0),
            ("ps_l2", 0.6),
            ("ps_mx", 0.6),
            ("sw_on", 1.0),
            ("sw_at", 12.0),
            ("ro_on", 1.0),
            ("ro_dp", 0.8),
            ("dl_on", 0.0),
            ("rv_sz", 0.5),
            ("rv_dc", 1.8),
            ("rv_mx", 0.22),
        ],
    },
    Preset {
        // The guitar itself bowed: each pick swelled in, with a fast shimmer like a section.
        name: "Bowed Guitar",
        bank: Bank::Strings,
        values: &[
            ("ly_lv", 4.0),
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
    // Instruments played by the synth voice, which follows single notes. Compression in front
    // holds each note as long as a bow or a breath would.
    Preset {
        // A bowed string is close to a sawtooth. The bow bites in with a scratch and comes up to
        // speed over 60 ms, the note settles a few cents flat to sharp, and the vibrato comes
        // in after it. Playing harder brightens it, and the body adds its bridge hill at 2.5 kHz
        // and takes away the boxy low mids.
        name: "Violin",
        bank: Bank::Strings,
        values: &[
            ("ly_lv", -4.0),
            ("su_on", 1.0),
            ("su_su", 0.8),
            ("cp_on", 1.0),
            ("cp_th", -40.0),
            ("cp_ra", 8.0),
            ("cp_at", 10.0),
            ("cp_re", 300.0),
            ("cp_mk", 14.0),
            ("sv_on", 1.0),
            ("sv_at", 60.0),
            ("sv_re", 220.0),
            ("sv_gl", 35.0),
            ("sv_vb", 24.0),
            ("sv_vr", 5.8),
            ("sv_sc", 12.0),
            ("sv_br", 0.06),
            ("sv_ch", 0.3),
            ("sf_on", 1.0),
            ("sf_ct", 3_000.0),
            ("sf_rs", 0.7),
            ("sf_ev", 0.45),
            ("eq_on", 1.0),
            ("eq_lo", -5.0),
            ("eq_lf", 300.0),
            ("eq_md", 5.0),
            ("eq_mf", 2_600.0),
            ("eq_mq", 1.2),
            ("eq_hi", -4.0),
            ("eq_hf", 7_000.0),
            ("dl_on", 0.0),
            ("rv_pd", 25.0),
            ("rv_sz", 0.7),
            ("rv_dc", 2.5),
            ("rv_mx", 0.28),
        ],
    },
    Preset {
        // The violin an octave down: darker, with a heavier bow scratch and a slower, wider
        // vibrato, and the body's warmth around 250 Hz.
        name: "Cello",
        bank: Bank::Strings,
        values: &[
            ("ly_lv", -4.0),
            ("su_on", 1.0),
            ("su_su", 0.8),
            ("cp_on", 1.0),
            ("cp_th", -40.0),
            ("cp_ra", 8.0),
            ("cp_at", 10.0),
            ("cp_re", 300.0),
            ("cp_mk", 14.0),
            ("sv_on", 1.0),
            ("sv_oc", -1.0),
            ("sv_at", 90.0),
            ("sv_re", 300.0),
            ("sv_gl", 40.0),
            ("sv_vb", 20.0),
            ("sv_vr", 5.0),
            ("sv_sc", 10.0),
            ("sv_br", 0.06),
            ("sv_ch", 0.35),
            ("sf_on", 1.0),
            ("sf_ct", 2_000.0),
            ("sf_rs", 0.7),
            ("sf_ev", 0.4),
            ("eq_on", 1.0),
            ("eq_lo", 2.0),
            ("eq_lf", 250.0),
            ("eq_md", 3.0),
            ("eq_mf", 1_200.0),
            ("dl_on", 0.0),
            ("rv_pd", 25.0),
            ("rv_sz", 0.75),
            ("rv_dc", 2.8),
            ("rv_mx", 0.28),
        ],
    },
    Preset {
        // A section rather than one player: two saws apart in pitch, a slow bow, a chorus for
        // the players never quite together and a large hall.
        name: "String Section",
        bank: Bank::Strings,
        values: &[
            ("ly_lv", -2.0),
            ("su_on", 1.0),
            ("su_su", 0.9),
            ("cp_on", 1.0),
            ("cp_th", -40.0),
            ("cp_ra", 8.0),
            ("cp_at", 10.0),
            ("cp_re", 300.0),
            ("cp_mk", 14.0),
            ("sv_on", 1.0),
            ("sv_dt", 14.0),
            ("sv_at", 250.0),
            ("sv_re", 600.0),
            ("sv_gl", 40.0),
            ("sv_vb", 12.0),
            ("sv_vr", 5.2),
            ("sv_br", 0.04),
            ("sf_on", 1.0),
            ("sf_ct", 2_800.0),
            ("sf_rs", 0.6),
            ("sf_ev", 0.35),
            ("eq_on", 1.0),
            ("eq_lo", -3.0),
            ("eq_lf", 300.0),
            ("eq_md", 3.0),
            ("eq_mf", 2_500.0),
            ("ch_on", 1.0),
            ("ch_rt", 0.4),
            ("ch_dp", 0.5),
            ("ch_mx", 0.4),
            ("dl_on", 0.0),
            ("rv_pd", 30.0),
            ("rv_sz", 0.85),
            ("rv_dc", 3.5),
            ("rv_mx", 0.35),
        ],
    },
    Preset {
        // Plucked with a finger instead of bowed: a quick dark thump that dies within a second.
        name: "Pizzicato",
        bank: Bank::Strings,
        values: &[
            ("ly_lv", 0.0),
            ("cp_on", 1.0),
            ("cp_th", -36.0),
            ("cp_ra", 4.0),
            ("cp_mk", 10.0),
            ("sv_on", 1.0),
            ("sv_at", 1.0),
            ("sv_dc", 0.7),
            ("sv_re", 120.0),
            ("sv_gl", 1.0),
            ("sv_ch", 0.15),
            ("sf_on", 1.0),
            ("sf_ct", 900.0),
            ("sf_rs", 0.8),
            ("sf_ev", 0.7),
            ("eq_on", 1.0),
            ("eq_lo", -3.0),
            ("eq_lf", 200.0),
            ("eq_md", 3.0),
            ("eq_mf", 1_000.0),
            ("dl_on", 0.0),
            ("rv_pd", 20.0),
            ("rv_sz", 0.7),
            ("rv_dc", 2.2),
            ("rv_mx", 0.3),
        ],
    },
    Preset {
        // Two octaves under the violin, a slow bow and a little vibrato under the band.
        name: "Double Bass",
        bank: Bank::Strings,
        values: &[
            ("ly_lv", -2.0),
            ("su_on", 1.0),
            ("su_su", 0.8),
            ("cp_on", 1.0),
            ("cp_th", -40.0),
            ("cp_ra", 8.0),
            ("cp_at", 10.0),
            ("cp_re", 300.0),
            ("cp_mk", 14.0),
            ("sv_on", 1.0),
            ("sv_oc", -1.0),
            ("sv_at", 110.0),
            ("sv_re", 350.0),
            ("sv_gl", 40.0),
            ("sv_vb", 12.0),
            ("sv_vr", 4.8),
            ("sv_br", 0.05),
            ("sv_ch", 0.4),
            ("sf_on", 1.0),
            ("sf_ct", 900.0),
            ("sf_rs", 0.7),
            ("sf_ev", 0.4),
            ("dl_on", 0.0),
            ("rv_pd", 20.0),
            ("rv_sz", 0.7),
            ("rv_dc", 2.4),
            ("rv_mx", 0.22),
        ],
    },
    Preset {
        // Brass gets brighter the harder it is blown: a sawtooth through a low-pass that the
        // envelope opens, with the lips' buzz from driving it. Each note is tongued and lips up
        // to pitch from just under it.
        name: "Trumpet",
        bank: Bank::Winds,
        values: &[
            ("su_on", 1.0),
            ("su_su", 0.8),
            ("ly_lv", -8.0),
            ("cp_on", 1.0),
            ("cp_th", -36.0),
            ("cp_ra", 4.0),
            ("cp_mk", 10.0),
            ("sv_on", 1.0),
            ("sv_at", 30.0),
            ("sv_re", 90.0),
            ("sv_gl", 12.0),
            ("sv_vb", 10.0),
            ("sv_vr", 5.5),
            ("sv_sc", 60.0),
            ("sv_br", 0.05),
            ("sv_ch", 0.15),
            ("sf_on", 1.0),
            ("sf_ct", 650.0),
            ("sf_rs", 1.1),
            ("sf_ev", 0.85),
            ("sf_dr", 6.0),
            ("eq_on", 1.0),
            ("eq_md", 3.0),
            ("eq_mf", 1_300.0),
            ("dl_on", 0.0),
            ("rv_sz", 0.55),
            ("rv_dc", 1.8),
            ("rv_mx", 0.22),
        ],
    },
    Preset {
        // A Harmon mute leaves a thin, buzzing band near 1.5 kHz with almost nothing below
        // 600 Hz. The band-pass opens on every note like a hand moving over the mute: the
        // trumpet wah. Each note is tongued and lips up to pitch, as on the open trumpet.
        name: "Muted Trumpet",
        bank: Bank::Winds,
        values: &[
            ("su_on", 1.0),
            ("su_su", 0.8),
            ("cp_on", 1.0),
            ("cp_th", -36.0),
            ("cp_ra", 4.0),
            ("cp_mk", 20.0),
            ("sv_on", 1.0),
            ("sv_at", 25.0),
            ("sv_re", 80.0),
            ("sv_gl", 12.0),
            ("sv_vb", 8.0),
            ("sv_vr", 6.0),
            ("sv_sc", 45.0),
            ("sv_br", 0.06),
            ("sv_ch", 0.12),
            ("sf_on", 1.0),
            ("sf_ty", 1.0),
            ("sf_st", 0.0),
            ("sf_ct", 1_000.0),
            ("sf_rs", 4.0),
            ("sf_ev", 0.5),
            ("sf_dr", 8.0),
            ("fl_on", 1.0),
            ("fl_lc", 600.0),
            ("fl_hc", 6_000.0),
            ("dl_on", 0.0),
            ("rv_sz", 0.5),
            ("rv_dc", 1.6),
            ("rv_mx", 0.2),
            ("ly_lv", 4.0),
        ],
    },
    Preset {
        // Two sets of strings a few cents apart, plucked by a quill: a click, then a bright,
        // buzzy note that dies away in a few seconds whatever the guitar does, damped when it
        // stops, with the thin bass of a small soundboard.
        name: "Harpsichord",
        bank: Bank::Keys,
        values: &[
            ("ly_lv", 5.0),
            ("cp_on", 1.0),
            ("cp_th", -36.0),
            ("cp_ra", 4.0),
            ("cp_mk", 10.0),
            ("sv_on", 1.0),
            ("sv_at", 1.0),
            ("sv_dc", 3.0),
            ("sv_re", 150.0),
            ("sv_gl", 1.0),
            ("sv_dt", 4.0),
            ("sv_ch", 0.3),
            ("sv_mx", 0.8),
            ("sf_on", 1.0),
            ("sf_ty", 2.0),
            ("sf_st", 0.0),
            ("sf_ct", 250.0),
            ("sf_rs", 0.7),
            ("sf_ev", 0.0),
            ("eq_on", 1.0),
            ("eq_md", -3.0),
            ("eq_mf", 600.0),
            ("eq_hi", 5.0),
            ("eq_hf", 4_000.0),
            ("dl_on", 0.0),
            ("rv_sz", 0.3),
            ("rv_dc", 1.1),
            ("rv_mx", 0.2),
        ],
    },
    Preset {
        // A tine struck by a hammer: a bell-like bark when played hard that mellows to a pure
        // tone, fading over a few seconds, through a stereo tremolo.
        name: "Electric Piano",
        bank: Bank::Keys,
        values: &[
            ("ly_lv", -2.0),
            ("cp_on", 1.0),
            ("cp_th", -36.0),
            ("cp_ra", 4.0),
            ("cp_mk", 10.0),
            ("sv_on", 1.0),
            ("sv_wv", 4.0),
            ("sv_at", 2.0),
            ("sv_dc", 4.0),
            ("sv_re", 250.0),
            ("sv_gl", 1.0),
            ("eq_on", 1.0),
            ("eq_lo", 2.0),
            ("eq_lf", 200.0),
            ("eq_hi", -3.0),
            ("eq_hf", 6_000.0),
            ("tr_on", 1.0),
            ("tr_rt", 4.5),
            ("tr_dp", 0.35),
            ("tr_pn", 1.0),
            ("dl_on", 0.0),
            ("rv_sz", 0.45),
            ("rv_dc", 1.6),
            ("rv_mx", 0.2),
        ],
    },
    Preset {
        // Metal bars over spinning fans: a soft mallet, a long ring and the fans' pulsing.
        name: "Vibraphone",
        bank: Bank::Keys,
        values: &[
            ("ly_lv", 0.0),
            ("cp_on", 1.0),
            ("cp_th", -36.0),
            ("cp_ra", 4.0),
            ("cp_mk", 10.0),
            ("sv_on", 1.0),
            ("sv_wv", 4.0),
            ("sv_oc", 1.0),
            ("sv_at", 3.0),
            ("sv_dc", 5.0),
            ("sv_re", 600.0),
            ("sv_gl", 1.0),
            ("tr_on", 1.0),
            ("tr_rt", 5.5),
            ("tr_dp", 0.5),
            ("dl_on", 0.0),
            ("rv_sz", 0.6),
            ("rv_dc", 2.2),
            ("rv_mx", 0.28),
        ],
    },
    Preset {
        // Struck metal rings with overtones that don't fit the note, fading slowly.
        name: "Bells",
        bank: Bank::Keys,
        values: &[
            ("ly_lv", -3.0),
            ("cp_on", 1.0),
            ("cp_th", -36.0),
            ("cp_ra", 4.0),
            ("cp_mk", 10.0),
            ("sv_on", 1.0),
            ("sv_wv", 5.0),
            ("sv_oc", 1.0),
            ("sv_at", 1.0),
            ("sv_dc", 3.0),
            ("sv_re", 900.0),
            ("sv_gl", 1.0),
            ("dl_on", 0.0),
            ("rv_pd", 20.0),
            ("rv_sz", 0.75),
            ("rv_dc", 3.0),
            ("rv_mx", 0.3),
        ],
    },
    Preset {
        // Tiny steel teeth two octaves up, each note a short bright ping in a small room.
        name: "Music Box",
        bank: Bank::Keys,
        values: &[
            ("ly_lv", -1.0),
            ("cp_on", 1.0),
            ("cp_th", -36.0),
            ("cp_ra", 4.0),
            ("cp_mk", 10.0),
            ("sv_on", 1.0),
            ("sv_wv", 5.0),
            ("sv_oc", 2.0),
            ("sv_at", 1.0),
            ("sv_dc", 1.2),
            ("sv_re", 500.0),
            ("sv_gl", 1.0),
            ("fl_on", 1.0),
            ("fl_lc", 300.0),
            ("fl_hc", 12_000.0),
            ("dl_on", 0.0),
            ("rv_sz", 0.35),
            ("rv_dc", 1.2),
            ("rv_mx", 0.25),
        ],
    },
    Preset {
        // A struck string under a pickup, funky and nasal: a narrow pulse through a resonant
        // low-pass that snaps open on each pick and closes as the note fades.
        name: "Clavinet",
        bank: Bank::Keys,
        values: &[
            ("ly_lv", -2.0),
            ("cp_on", 1.0),
            ("cp_th", -36.0),
            ("cp_ra", 4.0),
            ("cp_mk", 10.0),
            ("sv_on", 1.0),
            ("sv_wv", 2.0),
            ("sv_at", 1.0),
            ("sv_dc", 1.5),
            ("sv_re", 60.0),
            ("sv_gl", 1.0),
            ("sv_ch", 0.15),
            ("sf_on", 1.0),
            ("sf_ct", 500.0),
            ("sf_rs", 3.0),
            ("sf_ev", 0.8),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        // A sine with plenty of breath, a chiff of air as each note speaks and a light vibrato.
        name: "Flute",
        bank: Bank::Winds,
        values: &[
            ("ly_lv", -4.0),
            ("su_on", 1.0),
            ("su_su", 0.8),
            ("cp_on", 1.0),
            ("cp_th", -38.0),
            ("cp_ra", 6.0),
            ("cp_mk", 12.0),
            ("sv_on", 1.0),
            ("sv_wv", 3.0),
            ("sv_oc", 1.0),
            ("sv_at", 45.0),
            ("sv_re", 120.0),
            ("sv_gl", 20.0),
            ("sv_vb", 14.0),
            ("sv_vr", 5.0),
            ("sv_br", 0.3),
            ("sv_ch", 0.5),
            ("dl_on", 0.0),
            ("rv_pd", 20.0),
            ("rv_sz", 0.6),
            ("rv_dc", 2.2),
            ("rv_mx", 0.3),
        ],
    },
    Preset {
        // A clarinet's bore leaves mostly odd harmonics, as a square wave has, softened above.
        name: "Clarinet",
        bank: Bank::Winds,
        values: &[
            ("ly_lv", -4.0),
            ("su_on", 1.0),
            ("su_su", 0.8),
            ("cp_on", 1.0),
            ("cp_th", -38.0),
            ("cp_ra", 6.0),
            ("cp_mk", 12.0),
            ("sv_on", 1.0),
            ("sv_wv", 1.0),
            ("sv_at", 35.0),
            ("sv_re", 100.0),
            ("sv_gl", 15.0),
            ("sv_vb", 4.0),
            ("sv_br", 0.12),
            ("sv_ch", 0.15),
            ("sf_on", 1.0),
            ("sf_ct", 1_800.0),
            ("sf_rs", 0.7),
            ("sf_ev", 0.3),
            ("dl_on", 0.0),
            ("rv_sz", 0.55),
            ("rv_dc", 1.8),
            ("rv_mx", 0.25),
        ],
    },
    Preset {
        // A narrow pulse through a band near 1.2 kHz: an oboe's nasal reed.
        name: "Oboe",
        bank: Bank::Winds,
        values: &[
            ("su_on", 1.0),
            ("su_su", 0.8),
            ("ly_lv", 0.0),
            ("cp_on", 1.0),
            ("cp_th", -38.0),
            ("cp_ra", 6.0),
            ("cp_mk", 22.0),
            ("sv_on", 1.0),
            ("sv_wv", 2.0),
            ("sv_at", 30.0),
            ("sv_re", 100.0),
            ("sv_gl", 15.0),
            ("sv_vb", 12.0),
            ("sv_vr", 5.8),
            ("sv_br", 0.08),
            ("sv_ch", 0.15),
            ("sf_on", 1.0),
            ("sf_ty", 1.0),
            ("sf_st", 0.0),
            ("sf_ct", 1_200.0),
            ("sf_rs", 1.5),
            ("sf_ev", 0.2),
            ("dl_on", 0.0),
            ("rv_sz", 0.55),
            ("rv_dc", 1.8),
            ("rv_mx", 0.25),
        ],
    },
    Preset {
        // A darker, rounder brass than the trumpet, slow to speak and far back in a hall.
        name: "French Horn",
        bank: Bank::Winds,
        values: &[
            ("su_on", 1.0),
            ("su_su", 0.8),
            ("ly_lv", -6.0),
            ("cp_on", 1.0),
            ("cp_th", -36.0),
            ("cp_ra", 4.0),
            ("cp_mk", 10.0),
            ("sv_on", 1.0),
            ("sv_at", 70.0),
            ("sv_re", 200.0),
            ("sv_gl", 20.0),
            ("sv_sc", 35.0),
            ("sv_br", 0.04),
            ("sv_ch", 0.08),
            ("sf_on", 1.0),
            ("sf_ct", 420.0),
            ("sf_rs", 0.9),
            ("sf_ev", 0.6),
            ("sf_dr", 3.0),
            ("dl_on", 0.0),
            ("rv_pd", 30.0),
            ("rv_sz", 0.8),
            ("rv_dc", 2.8),
            ("rv_mx", 0.32),
        ],
    },
    Preset {
        // Several horns on the one line: detuned saws, a punchy tongued start and a brassy
        // filter that flares on the louder notes.
        name: "Brass Section",
        bank: Bank::Winds,
        values: &[
            ("su_on", 1.0),
            ("su_su", 0.8),
            ("ly_lv", -7.0),
            ("cp_on", 1.0),
            ("cp_th", -36.0),
            ("cp_ra", 4.0),
            ("cp_mk", 10.0),
            ("sv_on", 1.0),
            ("sv_dt", 10.0),
            ("sv_at", 35.0),
            ("sv_re", 120.0),
            ("sv_gl", 12.0),
            ("sv_vb", 6.0),
            ("sv_sc", 50.0),
            ("sv_ch", 0.12),
            ("sf_on", 1.0),
            ("sf_ct", 800.0),
            ("sf_rs", 1.0),
            ("sf_ev", 0.85),
            ("sf_dr", 6.0),
            ("ch_on", 1.0),
            ("ch_rt", 0.5),
            ("ch_dp", 0.3),
            ("ch_mx", 0.3),
            ("dl_on", 0.0),
            ("rv_sz", 0.65),
            ("rv_dc", 2.0),
            ("rv_mx", 0.25),
        ],
    },
    Preset {
        // A reed and a conical bore: a bright saw with the growl of an overblown reed, breath,
        // a scoop into each note and a wide, late vibrato.
        name: "Saxophone",
        bank: Bank::Winds,
        values: &[
            ("su_on", 1.0),
            ("su_su", 0.8),
            ("ly_lv", -8.0),
            ("cp_on", 1.0),
            ("cp_th", -38.0),
            ("cp_ra", 6.0),
            ("cp_mk", 12.0),
            ("sv_on", 1.0),
            ("sv_at", 25.0),
            ("sv_re", 100.0),
            ("sv_gl", 25.0),
            ("sv_vb", 18.0),
            ("sv_vr", 5.2),
            ("sv_sc", 40.0),
            ("sv_br", 0.12),
            ("sv_ch", 0.1),
            ("sf_on", 1.0),
            ("sf_ct", 1_600.0),
            ("sf_rs", 1.4),
            ("sf_ev", 0.6),
            ("sf_dr", 9.0),
            ("eq_on", 1.0),
            ("eq_md", 3.0),
            ("eq_mf", 1_800.0),
            ("dl_on", 0.0),
            ("rv_sz", 0.5),
            ("rv_dc", 1.6),
            ("rv_mx", 0.22),
        ],
    },
    Preset {
        // Blowing across pipes: mostly air, a strong chiff and a quick vibrato.
        name: "Pan Flute",
        bank: Bank::Winds,
        values: &[
            ("ly_lv", -6.0),
            ("su_on", 1.0),
            ("su_su", 0.8),
            ("cp_on", 1.0),
            ("cp_th", -38.0),
            ("cp_ra", 6.0),
            ("cp_mk", 12.0),
            ("sv_on", 1.0),
            ("sv_wv", 3.0),
            ("sv_oc", 1.0),
            ("sv_at", 30.0),
            ("sv_re", 150.0),
            ("sv_gl", 10.0),
            ("sv_vb", 18.0),
            ("sv_vr", 6.5),
            ("sv_br", 0.5),
            ("sv_ch", 0.8),
            ("dl_on", 0.0),
            ("rv_pd", 20.0),
            ("rv_sz", 0.7),
            ("rv_dc", 2.6),
            ("rv_mx", 0.32),
        ],
    },
    // Synthesizers.
    Preset {
        // Two detuned saws through a resonant low-pass that opens with each pick, gliding
        // between notes.
        name: "Synth Lead",
        bank: Bank::Synths,
        values: &[
            ("ly_lv", -6.0),
            ("cp_on", 1.0),
            ("cp_th", -34.0),
            ("cp_ra", 6.0),
            ("cp_mk", 10.0),
            ("sv_on", 1.0),
            ("sv_dt", 12.0),
            ("sv_gl", 45.0),
            ("sv_vb", 6.0),
            ("sv_re", 150.0),
            ("sf_on", 1.0),
            ("sf_ct", 1_100.0),
            ("sf_rs", 3.0),
            ("sf_ev", 0.6),
            ("sf_dr", 6.0),
            ("dl_pp", 1.0),
            ("dl_fb", 0.35),
            ("dl_mx", 0.25),
            ("rv_mx", 0.2),
        ],
    },
    Preset {
        // A saw an octave down with a square under it, through a low-pass that snaps open on
        // every pick and shuts as the note fades.
        name: "Synth Bass",
        bank: Bank::Synths,
        values: &[
            ("ly_lv", -7.0),
            ("sv_on", 1.0),
            ("sv_oc", -1.0),
            ("sv_sb", 0.6),
            ("sv_at", 2.0),
            ("sv_re", 80.0),
            ("sv_gl", 8.0),
            ("sf_on", 1.0),
            ("sf_ct", 300.0),
            ("sf_rs", 2.5),
            ("sf_ev", 0.85),
            ("sf_dr", 8.0),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        // A hollow square lead with a slow filter sweep in time with the song.
        name: "Square Sweep",
        bank: Bank::Synths,
        values: &[
            ("ly_lv", -4.0),
            ("cp_on", 1.0),
            ("cp_th", -34.0),
            ("cp_ra", 6.0),
            ("cp_mk", 10.0),
            ("sv_on", 1.0),
            ("sv_wv", 1.0),
            ("sv_gl", 30.0),
            ("sv_vb", 8.0),
            ("sf_on", 1.0),
            ("sf_ct", 900.0),
            ("sf_rs", 4.0),
            ("sf_ev", 0.2),
            ("sf_ld", 0.4),
            ("sf_dv", 12.0),
            ("dl_fb", 0.4),
            ("dl_mx", 0.25),
            ("rv_mx", 0.25),
        ],
    },
    Preset {
        // A sine an octave up that slides slowly between notes and wavers: a theremin.
        name: "Theremin",
        bank: Bank::Synths,
        values: &[
            ("ly_lv", -4.0),
            ("su_on", 1.0),
            ("su_su", 0.8),
            ("cp_on", 1.0),
            ("cp_th", -40.0),
            ("cp_ra", 8.0),
            ("cp_mk", 14.0),
            ("sv_on", 1.0),
            ("sv_wv", 3.0),
            ("sv_oc", 1.0),
            ("sv_at", 80.0),
            ("sv_re", 300.0),
            ("sv_gl", 150.0),
            ("sv_vb", 30.0),
            ("dl_fb", 0.3),
            ("dl_mx", 0.2),
            ("rv_sz", 0.8),
            ("rv_dc", 3.0),
            ("rv_mx", 0.35),
        ],
    },
    Preset {
        // Detuned saws that snap open and die away in half a second, echoing side to side.
        name: "Pluck",
        bank: Bank::Synths,
        values: &[
            ("ly_lv", 0.0),
            ("cp_on", 1.0),
            ("cp_th", -34.0),
            ("cp_ra", 6.0),
            ("cp_mk", 10.0),
            ("sv_on", 1.0),
            ("sv_dt", 10.0),
            ("sv_at", 1.0),
            ("sv_dc", 0.5),
            ("sv_re", 100.0),
            ("sv_gl", 1.0),
            ("sf_on", 1.0),
            ("sf_ct", 350.0),
            ("sf_rs", 2.0),
            ("sf_ev", 0.9),
            ("dl_pp", 1.0),
            ("dl_fb", 0.4),
            ("dl_mx", 0.3),
            ("rv_mx", 0.22),
        ],
    },
    Preset {
        // A wide wall of detuned saws, chorused and in a big room: a trance lead.
        name: "Supersaw",
        bank: Bank::Synths,
        values: &[
            ("ly_lv", -3.0),
            ("cp_on", 1.0),
            ("cp_th", -34.0),
            ("cp_ra", 6.0),
            ("cp_mk", 10.0),
            ("sv_on", 1.0),
            ("sv_dt", 25.0),
            ("sv_sb", 0.3),
            ("sv_gl", 30.0),
            ("sv_re", 300.0),
            ("sf_on", 1.0),
            ("sf_ct", 4_000.0),
            ("sf_rs", 0.8),
            ("sf_ev", 0.3),
            ("ch_on", 1.0),
            ("ch_rt", 0.6),
            ("ch_dp", 0.7),
            ("ch_mx", 0.5),
            ("dl_pp", 1.0),
            ("dl_fb", 0.35),
            ("dl_mx", 0.25),
            ("rv_sz", 0.8),
            ("rv_dc", 3.0),
            ("rv_mx", 0.3),
        ],
    },
    Preset {
        // A saw an octave down through a screaming resonant low-pass and drive, its filter
        // closing as each note quickly fades.
        name: "Acid Bass",
        bank: Bank::Synths,
        values: &[
            ("ly_lv", -6.0),
            ("sv_on", 1.0),
            ("sv_oc", -1.0),
            ("sv_at", 1.0),
            ("sv_dc", 0.6),
            ("sv_re", 80.0),
            ("sv_gl", 60.0),
            ("sf_on", 1.0),
            ("sf_ct", 250.0),
            ("sf_rs", 8.0),
            ("sf_ev", 0.9),
            ("sf_dr", 12.0),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        // Detuned saws that swell in slowly and linger, softened and spread wide.
        name: "Warm Pad",
        bank: Bank::Synths,
        values: &[
            ("ly_lv", -2.0),
            ("su_on", 1.0),
            ("su_su", 0.9),
            ("cp_on", 1.0),
            ("cp_th", -40.0),
            ("cp_ra", 8.0),
            ("cp_mk", 14.0),
            ("sv_on", 1.0),
            ("sv_dt", 12.0),
            ("sv_sb", 0.3),
            ("sv_at", 600.0),
            ("sv_re", 1_500.0),
            ("sv_gl", 60.0),
            ("sv_vb", 5.0),
            ("sf_on", 1.0),
            ("sf_ct", 1_200.0),
            ("sf_rs", 0.8),
            ("sf_ev", 0.2),
            ("ch_on", 1.0),
            ("ch_rt", 0.3),
            ("ch_dp", 0.6),
            ("ch_mx", 0.45),
            ("dl_pp", 1.0),
            ("dl_fb", 0.4),
            ("dl_mx", 0.25),
            ("rv_pd", 30.0),
            ("rv_sz", 0.9),
            ("rv_dc", 4.5),
            ("rv_mx", 0.4),
        ],
    },
    // Sustain.
    Preset {
        // Every note held at the level it was picked until the string is muted, like an EBow.
        name: "Endless Lead",
        bank: Bank::Drive,
        values: &[
            ("ly_lv", -3.0),
            ("su_on", 1.0),
            ("su_su", 1.0),
            ("dr_on", 1.0),
            ("dr_dr", 14.0),
            ("dr_tn", 4_000.0),
            ("dl_fb", 0.35),
            ("dl_mx", 0.22),
            ("rv_sz", 0.6),
            ("rv_mx", 0.25),
        ],
    },
    Preset {
        // A held note rings, then blooms into the octave and a fifth like an amp on the edge of
        // feedback.
        name: "Feedback Lead",
        bank: Bank::Drive,
        values: &[
            ("su_on", 1.0),
            ("su_su", 0.9),
            ("su_bl", 0.8),
            ("su_hm", 1.0),
            ("su_bt", 1.5),
            ("dr_on", 1.0),
            ("dr_ty", 1.0),
            ("dr_dr", 22.0),
            ("dr_tn", 3_500.0),
            ("dl_fb", 0.3),
            ("dl_mx", 0.2),
            ("rv_mx", 0.2),
            ("ly_lv", -16.0),
        ],
    },
    Preset {
        // Switch Freeze on over a chord and it hangs there as a pad, softened by a large hall,
        // while you play over it.
        name: "Freeze Pad",
        bank: Bank::CleanSpace,
        values: &[
            ("su_on", 1.0),
            ("su_su", 0.0),
            ("su_fl", 0.7),
            ("ch_on", 1.0),
            ("ch_rt", 0.3),
            ("ch_dp", 0.4),
            ("ch_mx", 0.3),
            ("dl_on", 0.0),
            ("rv_pd", 30.0),
            ("rv_sz", 0.9),
            ("rv_dc", 5.0),
            ("rv_mx", 0.35),
        ],
    },
    Preset {
        // Needs a voice on the sidechain. Drive gives the vocoder more harmonics to shape.
        name: "Talking Guitar",
        bank: Bank::Synths,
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
        bank: Bank::Pitch,
        values: &[
            ("ly_lv", -3.0),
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
        // Thirds and fifths above every note that stay in the key (C major: change Key and
        // Scale to suit the song), like a twin-guitar harmony.
        name: "Harmony in Key",
        bank: Bank::Pitch,
        values: &[
            ("ps_on", 1.0),
            ("ps_st", 4.0),
            ("ps_s2", 7.0),
            ("ps_l2", 0.6),
            ("ps_sc", 1.0),
            ("ps_mx", 0.45),
            ("dl_mx", 0.15),
            ("rv_mx", 0.2),
        ],
    },
    Preset {
        name: "Fifths & Octaves",
        bank: Bank::Pitch,
        values: &[
            ("lm_on", 1.0),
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
    Preset {
        // Clean when played softly, and breaks up the harder it is dug into.
        name: "Dig In",
        bank: Bank::Drive,
        values: &[
            ("dr_on", 1.0),
            ("dr_dr", 3.0),
            ("dr_tn", 3_000.0),
            ("ev_sn", 0.6),
            ("ev_re", 250.0),
            ("env>dr_dr", 0.6),
            ("env>dr_tn", 0.2),
            ("dl_on", 0.0),
            ("rv_mx", 0.15),
        ],
    },
    Preset {
        // Echoes and reverb step back while playing and fill the pauses.
        name: "Ducking Echoes",
        bank: Bank::CleanSpace,
        values: &[
            ("dl_dv", 7.0),
            ("dl_pp", 1.0),
            ("dl_fb", 0.55),
            ("dl_mx", 0.5),
            ("rv_sz", 0.8),
            ("rv_dc", 4.0),
            ("rv_mx", 0.4),
            ("ev_sn", 0.7),
            ("ev_at", 5.0),
            ("ev_re", 400.0),
            ("env>dl_mx", -0.45),
            ("env>rv_mx", -0.3),
        ],
    },
    Preset {
        // The filter opens and closes once every four bars, in time with the song.
        name: "Slow Tide",
        bank: Bank::Modulation,
        values: &[
            ("fl_on", 1.0),
            ("fl_hc", 1_500.0),
            ("fl_rs", 2.0),
            ("la_sy", 1.0),
            ("la_ln", 10.0),
            ("lfo1>fl_hc", 0.35),
            ("rv_sz", 0.7),
            ("rv_mx", 0.3),
        ],
    },
    Preset {
        // Each pick sets the phaser spinning, and it slows down as the note rings.
        name: "Pick Swirl",
        bank: Bank::Modulation,
        values: &[
            ("ph_on", 1.0),
            ("ph_rt", 0.3),
            ("ph_dp", 0.7),
            ("nt_dc", 1_500.0),
            ("note>ph_rt", 0.6),
            ("note>ph_fb", 0.3),
            ("dl_mx", 0.12),
        ],
    },
    Preset {
        // A filter that jumps somewhere else every eighth note.
        name: "Random Steps",
        bank: Bank::Rhythm,
        values: &[
            ("sf_on", 1.0),
            ("sf_ct", 900.0),
            ("sf_rs", 4.0),
            ("sf_ev", 0.0),
            ("la_sh", 5.0),
            ("la_sy", 1.0),
            ("la_ln", 2.0),
            ("lfo1>sf_ct", 0.3),
            ("dl_mx", 0.25),
        ],
    },
    Preset {
        // The higher the note, the further away it floats.
        name: "Lead in the Clouds",
        bank: Bank::CleanSpace,
        values: &[
            ("dl_mx", 0.05),
            ("dl_fb", 0.45),
            ("rv_sz", 0.9),
            ("rv_dc", 5.0),
            ("rv_mx", 0.05),
            ("pitch>dl_mx", 0.4),
            ("pitch>rv_mx", 0.5),
        ],
    },
    Preset {
        // Raise Macro 1, by hand or in the host's automation, to leave the ground.
        name: "Macro 1 Lift-off",
        bank: Bank::CleanSpace,
        values: &[
            ("fl_on", 1.0),
            ("dl_mx", 0.1),
            ("dl_fb", 0.3),
            ("rv_sz", 0.9),
            ("rv_dc", 6.0),
            ("rv_mx", 0.12),
            ("m1>fl_lc", 0.6),
            ("m1>dl_mx", 0.35),
            ("m1>dl_fb", 0.4),
            ("m1>rv_mx", 0.5),
            ("m1>rv_sh", 0.5),
        ],
    },
    Preset {
        // A clean chorus that gives way to a drive for each note picked harder than the others.
        name: "Accent Drive",
        bank: Bank::Drive,
        values: &[
            ("ch_on", 1.0),
            ("dr_dr", 18.0),
            ("dl_on", 0.0),
            ("rv_mx", 0.15),
            ("ta_wh", 2.0),
            ("ta_hd", 4.0),
            ("t1>dr_on", 1.0),
            ("t1>ch_on", -1.0),
        ],
    },
    Preset {
        // Dry while playing. The last note of a phrase, once held, is thrown into the echoes.
        name: "Last Note Throw",
        bank: Bank::CleanSpace,
        values: &[
            ("dl_mx", 0.0),
            ("dl_fb", 0.6),
            ("rv_mx", 0.12),
            ("ta_wh", 8.0),
            ("ta_sc", 0.5),
            ("ta_fd", 1_500.0),
            ("t1>dl_mx", 0.5),
        ],
    },
    Preset {
        // An octave below joins in on the two lowest strings only.
        name: "Low String Octave",
        bank: Bank::Pitch,
        values: &[
            ("dl_on", 0.0),
            ("rv_mx", 0.12),
            ("ta_wh", 4.0),
            ("ta_nh", 49.0),
            ("t1>oc_on", 1.0),
        ],
    },
];

/// Settings for a single effect that no whole sound shows off. The menu on its card lists them
/// before what the whole sounds do with it.
pub const EFFECT_PRESETS: &[(Stage, &str, Values)] = &[
    (
        Stage::Gate,
        "Light Cleanup",
        &[("gt_th", -60.0), ("gt_ra", 3.0), ("gt_rg", 15.0), ("gt_re", 250.0)],
    ),
    (
        Stage::Gate,
        "Tight Metal",
        &[("gt_th", -42.0), ("gt_ra", 20.0), ("gt_rg", 60.0), ("gt_at", 0.5), ("gt_re", 40.0)],
    ),
    (
        Stage::Gate,
        "Slow Fade",
        &[("gt_th", -55.0), ("gt_ra", 4.0), ("gt_rg", 30.0), ("gt_at", 5.0), ("gt_re", 600.0)],
    ),
    (Stage::Sustainer, "Gentle Hold", &[("su_su", 0.4)]),
    (Stage::Sustainer, "Blooming Octave", &[("su_su", 0.8), ("su_bl", 0.5), ("su_bt", 3.0)]),
    (
        Stage::Sustainer,
        "Quick Twelfth",
        &[("su_su", 0.8), ("su_bl", 0.6), ("su_hm", 1.0), ("su_bt", 1.0)],
    ),
    (Stage::Octaver, "Bass Double", &[("oc_o1", 0.8), ("oc_tn", 400.0)]),
    (Stage::Octaver, "Two Down", &[("oc_o1", 0.5), ("oc_o2", 0.6), ("oc_tn", 500.0)]),
    (Stage::Octaver, "Octave Only", &[("oc_o1", 1.0), ("oc_dr", 0.0), ("oc_tn", 1_000.0)]),
    (Stage::Wah, "Slow Sweep", &[("wh_rt", 0.4)]),
    (Stage::Wah, "Auto-Wah Funk", &[("wh_ev", 1.0), ("wh_sn", 0.6), ("wh_rs", 5.0)]),
    (
        Stage::Wah,
        "Bass Envelope",
        &[("wh_ev", 1.0), ("wh_lo", 150.0), ("wh_hi", 1_200.0), ("wh_rs", 2.5), ("wh_mx", 0.7)],
    ),
    (Stage::Drive, "Amp Pusher", &[("dr_ty", 3.0), ("dr_dr", 8.0), ("dr_lv", 6.0)]),
    (Stage::Drive, "Screaming Lead", &[("dr_ty", 3.0), ("dr_dr", 32.0), ("dr_md", 3.0)]),
    (
        Stage::Drive,
        "Tight Buzz",
        &[("dr_ty", 4.0), ("dr_dr", 24.0), ("dr_lc", 1.0), ("dr_tn", 5_000.0)],
    ),
    (Stage::Drive, "Wall of Fuzz", &[("dr_ty", 5.0), ("dr_dr", 26.0), ("dr_tn", 3_000.0)]),
    (Stage::Drive, "Octave Lead", &[("dr_ty", 6.0), ("dr_dr", 22.0), ("dr_tn", 5_000.0)]),
    (Stage::Drive, "Folded Metal", &[("dr_ty", 7.0), ("dr_dr", 34.0), ("dr_mx", 0.8)]),
    (
        Stage::Drive,
        "Clean Lows Bass",
        &[("dr_ty", 1.0), ("dr_dr", 20.0), ("dr_lc", 2.0), ("dr_mx", 0.5)],
    ),
    (Stage::Saturation, "Warm Touch", &[("st_dr", 5.0), ("st_tn", 12_000.0)]),
    (Stage::Saturation, "Thick Tape", &[("st_dr", 15.0), ("st_tn", 7_000.0)]),
    (Stage::Saturation, "Parallel Grit", &[("st_dr", 26.0), ("st_tn", 6_000.0), ("st_mx", 0.35)]),
    (Stage::Saturation, "Tube Glow", &[("st_dr", 14.0), ("st_ev", 0.6), ("st_tn", 10_000.0)]),
    (Stage::Saturation, "Bright Edge", &[("st_dr", 20.0), ("st_lo", -12.0)]),
    (Stage::Crusher, "Old Sampler", &[("cr_bt", 12.0), ("cr_ds", 2.0)]),
    (Stage::Crusher, "Game Console", &[("cr_bt", 4.0), ("cr_ds", 6.0)]),
    (Stage::Crusher, "Dust", &[("cr_bt", 6.0), ("cr_ds", 3.0), ("cr_mx", 0.3)]),
    (
        Stage::Crusher,
        "Broken Speaker",
        &[("cr_bt", 2.0), ("cr_ds", 2.0), ("cr_fo", 1.0), ("cr_tn", 4_000.0)],
    ),
    (Stage::Amp, "Glassy Clean", &[("am_ty", 0.0), ("am_gn", 12.0), ("am_tr", 3.0)]),
    (Stage::Amp, "Edge of Breakup", &[("am_ty", 1.0), ("am_gn", 9.0)]),
    (
        Stage::Amp,
        "Tight Rhythm",
        &[("am_ty", 2.0), ("am_gn", 14.0), ("am_bs", -2.0), ("am_md", 2.0)],
    ),
    (Stage::Amp, "Bass Growl", &[("am_ty", 3.0), ("am_gn", 24.0), ("am_md", 3.0)]),
    (
        Stage::Amp,
        "Tired Tubes",
        &[("am_ty", 1.0), ("am_gn", 24.0), ("am_ms", 14.0), ("am_bi", 0.5), ("am_sg", 2.0)],
    ),
    (Stage::Amp, "Dirt Under Clean", &[("am_ty", 2.0), ("am_gn", 18.0), ("am_mx", 0.4)]),
    (Stage::Cabinet, "Small Combo", &[("cb_ty", 0.0)]),
    (Stage::Cabinet, "Dark British", &[("cb_ty", 1.0), ("cb_pr", -4.0)]),
    (Stage::Cabinet, "Bright American", &[("cb_ty", 2.0), ("cb_pr", 3.0)]),
    (Stage::Cabinet, "Bass Cabinet", &[("cb_ty", 3.0)]),
    (Stage::Sequencer, "Slow Eighths", &[("sq_dv", 5.0)]),
    (Stage::Sequencer, "Gliding Triplets", &[("sq_dv", 3.0), ("sq_gl", 0.5)]),
    (Stage::Sequencer, "Shadow Steps", &[("sq_mx", 0.4)]),
    (Stage::Swell, "Quick Violin", &[("sw_at", 120.0)]),
    (Stage::Swell, "Slow Pad", &[("sw_at", 1_200.0)]),
    (Stage::Vocoder, "Clear Words", &[("vc_rs", 5.0), ("vc_hs", 0.5)]),
    (Stage::Vocoder, "Smooth Robot", &[("vc_rs", 40.0), ("vc_hs", 0.15)]),
    (Stage::Vocoder, "Voice and Guitar", &[("vc_mx", 0.5)]),
    (Stage::RingMod, "Metal Bell", &[("rm_fq", 640.0), ("rm_mx", 0.5)]),
    (Stage::RingMod, "Slow Barber Pole", &[("rm_md", 1.0), ("rm_fq", 2.0), ("rm_mx", 0.5)]),
    (Stage::RingMod, "Sinking Shift", &[("rm_md", 2.0), ("rm_fq", 30.0)]),
    (Stage::Flanger, "Slow Jet", &[("fg_rt", 0.08), ("fg_dp", 0.9), ("fg_fb", 0.75)]),
    (Stage::Flanger, "Hollow", &[("fg_rt", 0.15), ("fg_fb", -0.7)]),
    (Stage::Flanger, "Fast Shimmer", &[("fg_rt", 1.5), ("fg_dp", 0.25), ("fg_fb", 0.2)]),
    (Stage::Flanger, "Subtle Motion", &[("fg_dp", 0.4), ("fg_fb", 0.1), ("fg_mx", 0.3)]),
    (Stage::Phaser, "Slow Swirl", &[("ph_rt", 0.12), ("ph_dp", 0.8)]),
    (Stage::Phaser, "Vintage Chew", &[("ph_rt", 0.8), ("ph_dp", 0.7), ("ph_fb", 0.65)]),
    (Stage::Phaser, "Fast Wobble", &[("ph_rt", 4.0), ("ph_dp", 0.4), ("ph_fb", 0.2)]),
    (Stage::Tremolo, "Gentle Pulse", &[("tr_rt", 3.5), ("tr_dp", 0.35)]),
    (Stage::Tremolo, "Choppy Eighths", &[("tr_sy", 1.0), ("tr_dp", 1.0), ("tr_sh", 0.9)]),
    (Stage::Tremolo, "Slow Pan", &[("tr_rt", 0.5), ("tr_dp", 0.8), ("tr_pn", 1.0)]),
    (Stage::Rotary, "Fast Horn", &[("ro_fs", 1.0)]),
    (Stage::Rotary, "Slow Drift", &[("ro_dp", 0.5), ("ro_mx", 0.7)]),
    (Stage::Rotary, "Full Spin", &[("ro_fs", 1.0), ("ro_dp", 1.0)]),
    (Stage::TranceGate, "Offbeats", &[("tg_pt", 2.0)]),
    (Stage::TranceGate, "Gallop", &[("tg_pt", 4.0), ("tg_ln", 0.6)]),
    (Stage::TranceGate, "Three Three Two", &[("tg_pt", 5.0), ("tg_ln", 0.9)]),
    (Stage::TranceGate, "Soft Pulse", &[("tg_pt", 1.0), ("tg_dp", 0.6), ("tg_sm", 20.0)]),
    (Stage::Glitch, "Fast Stutter", &[("gl_dv", 0.0)]),
    (Stage::Glitch, "Reverse Eighths", &[("gl_md", 1.0), ("gl_dv", 5.0)]),
    (Stage::Glitch, "Long Tape Stop", &[("gl_md", 2.0), ("gl_st", 1_500.0)]),
    (
        Stage::Reverb,
        "Short Bright Plate",
        &[("rv_ty", 1.0), ("rv_pd", 0.0), ("rv_sz", 0.3), ("rv_dc", 0.9), ("rv_dm", 0.1)],
    ),
    (
        Stage::Reverb,
        "Dark Plate",
        &[("rv_ty", 1.0), ("rv_dc", 3.0), ("rv_dm", 0.6), ("rv_hc", 5_000.0), ("rv_mx", 0.3)],
    ),
    (
        Stage::Reverb,
        "Amp Spring",
        &[("rv_ty", 2.0), ("rv_pd", 0.0), ("rv_sz", 0.35), ("rv_dc", 1.6), ("rv_mx", 0.2)],
    ),
    (
        Stage::Reverb,
        "Endless Hall",
        &[
            ("rv_ty", 3.0),
            ("rv_sz", 1.0),
            ("rv_dc", 16.0),
            ("rv_dm", 0.3),
            ("rv_lc", 200.0),
            ("rv_md", 0.7),
            ("rv_mx", 0.5),
        ],
    ),
    (
        Stage::Reverb,
        "Out of the Way",
        &[("rv_ty", 3.0), ("rv_dc", 4.0), ("rv_lc", 250.0), ("rv_dk", 0.8), ("rv_mx", 0.45)],
    ),
    (Stage::Pump, "Gentle Breath", &[("pu_dp", 0.35), ("pu_re", 0.8)]),
    (Stage::Pump, "Hard Sidechain", &[("pu_dp", 1.0), ("pu_re", 0.5)]),
    (Stage::Pump, "Half-Note Heave", &[("pu_dv", 11.0), ("pu_dp", 0.7), ("pu_re", 0.8)]),
    (Stage::Pump, "Eighth Chop", &[("pu_dv", 5.0), ("pu_dp", 0.9), ("pu_re", 0.4)]),
    (Stage::Width, "Mono", &[("wd_wd", 0.0)]),
    (Stage::Width, "Slightly Wider", &[("wd_wd", 1.15), ("wd_mn", 100.0)]),
    (Stage::Width, "Very Wide", &[("wd_wd", 1.8), ("wd_mn", 200.0)]),
];

#[cfg(test)]
mod tests {
    use nice_plug::prelude::*;

    use super::*;
    use crate::modulation::Assignment;
    use crate::params::{EightfoldParams, stage_prefix};

    #[test]
    fn presets_only_use_known_settings_within_their_range() {
        let params = EightfoldParams::default();
        let map = params.param_map();
        let whole = PRESETS.iter().map(|preset| (preset.name, preset.values));
        let single = EFFECT_PRESETS.iter().map(|(stage, name, values)| {
            let prefix = stage_prefix(*stage);
            assert!(values.iter().all(|(id, _)| id.starts_with(prefix)), "{name}: other effects");
            (*name, *values)
        });
        for (name, values) in whole.chain(single) {
            for (id, value) in values {
                // How far a source moves a knob.
                if let Some(assignment) = Assignment::read(id, *value) {
                    assert!(map.iter().any(|(known, ..)| *known == assignment.target.id), "{id}");
                    assert_eq!(assignment.amount, *value, "{name}: {id}");
                    continue;
                }
                let (_, param, _) = map
                    .iter()
                    .find(|(known, ..)| known == id)
                    .unwrap_or_else(|| panic!("{}: no parameter {id}", name));
                // SAFETY: `params` is still alive.
                let stored = unsafe { param.preview_plain(param.preview_normalized(*value)) };
                assert!(
                    (stored - value).abs() <= 1e-3 * value.abs().max(1.0),
                    "{}: {id} = {value} becomes {stored}",
                    name
                );
            }
        }
    }
}

/// Runs every preset over real recordings and prints what each does to them: how much louder,
/// how close to clipping, how loud between phrases (noise the effects raise), how many clicks
/// the input didn't have, and the CPU it takes. For tuning presets offline.
///
/// `EIGHTFOLD_AUDIO` lists 16- or 24-bit mono or stereo WAV files, separated by `;`:
/// `EIGHTFOLD_AUDIO='a.wav;b.wav' cargo test --release preset_report -- --ignored --nocapture`
#[cfg(test)]
pub(crate) mod report {
    use std::time::Instant;

    use super::*;
    use crate::dsp::chain::Chain;
    use crate::library::Sound;
    use crate::params::EightfoldParams;

    const RATE: f32 = 48_000.0;
    /// Seconds of each recording used.
    const LONGEST: f32 = 40.0;
    /// Windows this long measure loudness and quiet stretches.
    const WINDOW: usize = 2_400;

    /// The first channel of a PCM WAV file, as samples from -1 to 1.
    pub(crate) fn read_wav(path: &str) -> Vec<f32> {
        let bytes = std::fs::read(path).unwrap_or_else(|error| panic!("{path}: {error}"));
        let word = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize;
        let long = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        let (mut channels, mut bits, mut at) = (1, 16, 12);
        while at + 8 <= bytes.len() {
            let size = long(at + 4);
            match &bytes[at..at + 4] {
                b"fmt " => {
                    channels = word(at + 10);
                    bits = word(at + 22);
                }
                b"data" => {
                    let width = bits / 8;
                    let data = &bytes[at + 8..(at + 8 + size).min(bytes.len())];
                    let most = (LONGEST * RATE) as usize;
                    return data
                        .chunks_exact(width * channels)
                        .take(most)
                        .map(|frame| match width {
                            2 => i16::from_le_bytes([frame[0], frame[1]]) as f32 / 32_768.0,
                            3 => {
                                let value = i32::from_le_bytes([0, frame[0], frame[1], frame[2]]);
                                value as f32 / 2_147_483_648.0
                            }
                            _ => panic!("{path}: {bits}-bit samples"),
                        })
                        .collect();
                }
                _ => {}
            }
            at += 8 + size + (size & 1);
        }
        panic!("{path}: no data");
    }

    fn db(power: f32) -> f32 {
        10.0 * power.max(1e-20).log10()
    }

    fn window_powers(samples: &[f32]) -> Vec<f32> {
        samples
            .as_chunks::<WINDOW>()
            .0
            .iter()
            .map(|w| w.iter().map(|x| x * x).sum::<f32>() / WINDOW as f32)
            .collect()
    }

    /// Samples whose jump from the last is far beyond the sound's usual jumps nearby.
    fn clicks(samples: &[f32]) -> usize {
        let steps: Vec<f32> =
            samples.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).collect();
        steps
            .chunks(WINDOW)
            .map(|chunk| {
                let usual = (chunk.iter().map(|x| x * x).sum::<f32>() / chunk.len() as f32).sqrt();
                chunk.iter().filter(|x| **x > 12.0 * usual && **x > 0.01).count()
            })
            .sum()
    }

    fn set(params: &EightfoldParams, preset: &Preset) {
        let sound = Sound::from(preset);
        for (param, target) in sound.targets(params, 0).knobs {
            // SAFETY: `params` is alive and nothing else uses it.
            unsafe {
                param._internal_set_normalized_value(target);
            }
        }
        params.set_chain(0, sound.copies(), sound.assignments());
    }

    #[test]
    #[ignore]
    fn preset_report() {
        let paths = std::env::var("EIGHTFOLD_AUDIO").expect("EIGHTFOLD_AUDIO lists WAV files");
        let takes: Vec<(String, Vec<f32>)> = paths
            .split(';')
            .map(|path| {
                (path.rsplit(std::path::is_separator).next().unwrap().to_owned(), read_wav(path))
            })
            .collect();
        for (name, input) in &takes {
            let powers = window_powers(input);
            let mut sorted = powers.clone();
            sorted.sort_by(f32::total_cmp);
            let peak = input.iter().fold(0.0f32, |most, x| most.max(x.abs()));
            println!(
                "{name}: {:.0} s, loud {:.1} dB, quiet {:.1} dB, peak {:.1} dB, clicks {}",
                input.len() as f32 / RATE,
                db(sorted[sorted.len() * 9 / 10]),
                db(sorted[sorted.len() / 10]),
                db(peak * peak),
                clicks(input)
            );
        }
        // Each take's quietest second, played four times over: only its noise, with no tails
        // of notes, so the effects' hiss can be heard on its own.
        let hiss_inputs: Vec<Vec<f32>> = takes
            .iter()
            .map(|(_, input)| {
                let powers = window_powers(input);
                let span = RATE as usize / WINDOW;
                let quietest = (0..powers.len() - span)
                    .min_by(|a, b| {
                        let sum = |at: usize| powers[at..at + span].iter().sum::<f32>();
                        sum(*a).total_cmp(&sum(*b))
                    })
                    .unwrap();
                input[quietest * WINDOW..(quietest + span) * WINDOW].repeat(4)
            })
            .collect();
        println!(
            "{:<18} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>5}",
            "preset", "loud", "quiet", "hiss", "peak", "over", "clicks", "cpu"
        );
        let wanted = std::env::var("EIGHTFOLD_PRESETS").unwrap_or_default();
        let listed = |preset: &&Preset| wanted.split(';').any(|part| preset.name.contains(part));
        for preset in PRESETS.iter().filter(listed) {
            let params = EightfoldParams::default();
            set(&params, preset);
            let settings = params.settings(120.0);
            let (mut loud, mut quiet, mut peak, mut overs, mut extra, mut seconds, mut busy) =
                (0.0, 0.0, 0.0f32, 0, 0isize, 0.0, 0.0);
            for (_, input) in &takes {
                let mut chain = Chain::new(RATE);
                params.attach(chain.publisher(RATE));
                let (mut left, mut right) = (input.clone(), input.clone());
                let start = Instant::now();
                for (left, right) in left.chunks_mut(512).zip(right.chunks_mut(512)) {
                    chain.process(&settings, left, right, None);
                }
                busy += start.elapsed().as_secs_f32();
                seconds += input.len() as f32 / RATE;
                assert!(left.iter().all(|x| x.is_finite()), "{}: not finite", preset.name);
                let latency = chain.latency();
                let output = &left[latency..];
                let input = &input[..input.len() - latency];
                // Loudness where the input is loud, noise where it is quiet.
                let (ins, outs) = (window_powers(input), window_powers(output));
                let mut order: Vec<usize> = (0..ins.len()).collect();
                order.sort_by(|a, b| ins[*a].total_cmp(&ins[*b]));
                let tenth = order.len() / 10;
                let mean = |picks: &[usize], of: &[f32]| {
                    picks.iter().map(|i| of[*i]).sum::<f32>() / picks.len() as f32
                };
                loud += db(mean(&order[order.len() - tenth..], &outs))
                    - db(mean(&order[order.len() - tenth..], &ins));
                quiet += db(mean(&order[..tenth], &outs));
                peak = peak.max(output.iter().fold(0.0f32, |most, x| most.max(x.abs())));
                overs += output.iter().filter(|x| x.abs() >= 0.999).count();
                extra += clicks(output) as isize - clicks(input) as isize;
            }
            let mut hiss = 0.0;
            for input in &hiss_inputs {
                let mut chain = Chain::new(RATE);
                params.attach(chain.publisher(RATE));
                let (mut left, mut right) = (input.clone(), input.clone());
                chain.process(&settings, &mut left, &mut right, None);
                let last = &left[left.len() - RATE as usize..];
                hiss += db(last.iter().map(|x| x * x).sum::<f32>() / last.len() as f32);
            }
            let count = takes.len() as f32;
            println!(
                "{:<18} {:>6.1} {:>6.1} {:>6.1} {:>6.1} {:>6} {:>6} {:>4.1}%",
                preset.name,
                loud / count,
                quiet / count,
                hiss / count,
                db(peak * peak),
                overs,
                extra,
                100.0 * busy / seconds
            );
        }
    }
}
