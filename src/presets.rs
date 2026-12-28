use crate::dsp::Stage;

/// Groups of presets by what they are for, each its own list in the menu.
#[derive(Clone, Copy, PartialEq)]
pub enum Bank {
    Clean,
    Crunch,
    HighGain,
    Leads,
    Ambient,
    Acoustic,
    Bass,
    Voice,
}

impl Bank {
    pub const ALL: [Bank; 8] = [
        Bank::Clean,
        Bank::Crunch,
        Bank::HighGain,
        Bank::Leads,
        Bank::Ambient,
        Bank::Acoustic,
        Bank::Bass,
        Bank::Voice,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Bank::Clean => "Clean",
            Bank::Crunch => "Crunch",
            Bank::HighGain => "High Gain",
            Bank::Leads => "Leads",
            Bank::Ambient => "Ambient and Cinematic",
            Bank::Acoustic => "Acoustic",
            Bank::Bass => "Bass",
            Bank::Voice => "Voice",
        }
    }
}

/// Settings that differ from the defaults, by the parameter ids of the first layer, in the units of the knob
/// (percentages from 0 to 1, switches 0 or 1). `("env>dr_dr", 0.5)` lets the envelope raise the drive
/// by up to half its range: see [`Assignment::read`](crate::modulation::Assignment::read).
pub type Values = &'static [(&'static str, f32)];

pub struct Preset {
    pub name: &'static str,
    /// What it is for, in one line.
    pub about: &'static str,
    pub bank: Bank,
    pub values: Values,
}

pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Default",
        about: "A quarter-note echo and a little room.",
        bank: Bank::Clean,
        values: &[],
    },
    Preset {
        name: "American Clean",
        about: "Clear and full, for chords and picking.",
        bank: Bank::Clean,
        values: &[
            ("ly_lv", -0.5),
            ("am_on", 1.0),
            ("am_ty", 0.0),
            ("am_lv", 3.0),
            ("am_gn", 16.0),
            ("am_tr", 2.0),
            ("am_pr", 4.0),
            ("am_bs", -4.0),
            ("am_md", 2.0),
            ("cb_on", 1.0),
            ("cb_ty", 2.0),
            ("cb_mt", 2.0),
            ("cb_hc", 9_000.0),
            ("dl_on", 0.0),
            ("rv_sz", 0.4),
            ("rv_dc", 1.8),
            ("rv_mx", 0.2),
        ],
    },
    Preset {
        name: "Glass Clean",
        about: "Open and sparkling, for chords and picking.",
        bank: Bank::Clean,
        values: &[
            ("ly_lv", 3.5),
            ("am_on", 1.0),
            ("am_ty", 4.0),
            ("am_gn", 8.0),
            ("am_bs", 1.0),
            ("am_md", -3.0),
            ("am_tr", 2.0),
            ("am_ms", 6.0),
            ("cb_on", 1.0),
            ("cb_ty", 2.0),
            ("cb_mt", 2.0),
            ("cb_hc", 8_000.0),
            ("dl_on", 0.0),
            ("rv_ty", 1.0),
            ("rv_sz", 0.45),
            ("rv_dc", 1.8),
            ("rv_mx", 0.18),
        ],
    },
    Preset {
        name: "Jazz Clean",
        about: "Dark and round, for chords and soft leads.",
        bank: Bank::Clean,
        values: &[
            ("ly_lv", 5.5),
            ("cp_on", 1.0),
            ("cp_th", -22.0),
            ("cp_ra", 2.5),
            ("cp_mk", 1.0),
            ("cp_at", 10.0),
            ("am_on", 1.0),
            ("am_ty", 0.0),
            ("am_gn", 6.0),
            ("am_bs", 2.0),
            ("am_md", 1.0),
            ("am_tr", -6.0),
            ("am_ms", 6.0),
            ("cb_on", 1.0),
            ("cb_ty", 0.0),
            ("cb_hc", 4_500.0),
            ("dl_on", 0.0),
            ("rv_ty", 0.0),
            ("rv_sz", 0.3),
            ("rv_dc", 1.0),
            ("rv_mx", 0.12),
        ],
    },
    Preset {
        name: "Funk Clean",
        about: "Thin and snappy, for muted rhythm.",
        bank: Bank::Clean,
        values: &[
            ("ly_lv", 6.5),
            ("cp_on", 1.0),
            ("cp_th", -28.0),
            ("cp_ra", 4.0),
            ("cp_mk", 5.0),
            ("cp_at", 3.0),
            ("am_on", 1.0),
            ("am_ty", 0.0),
            ("am_gn", 6.0),
            ("am_bs", -5.0),
            ("am_md", -1.0),
            ("am_tr", 4.0),
            ("am_ms", 6.0),
            ("cb_on", 1.0),
            ("cb_ty", 2.0),
            ("dl_on", 0.0),
            ("rv_ty", 0.0),
            ("rv_sz", 0.3),
            ("rv_dc", 1.0),
            ("rv_mx", 0.07),
        ],
    },
    Preset {
        name: "Chorus Clean",
        about: "Shiny and wide, for arpeggios.",
        bank: Bank::Clean,
        values: &[
            ("ly_lv", 10.0),
            ("cp_on", 1.0),
            ("cp_th", -28.0),
            ("cp_ra", 4.0),
            ("cp_mk", 4.0),
            ("cp_at", 5.0),
            ("am_on", 1.0),
            ("am_ty", 0.0),
            ("am_gn", 12.0),
            ("am_bs", -6.0),
            ("am_md", 1.0),
            ("am_tr", 4.0),
            ("am_pr", 1.0),
            ("am_ms", 6.0),
            ("cb_on", 1.0),
            ("cb_ty", 2.0),
            ("cb_mt", 2.0),
            ("cb_hc", 7_500.0),
            ("ch_on", 1.0),
            ("ch_rt", 0.5),
            ("ch_dp", 0.5),
            ("ch_mx", 0.45),
            ("dl_sy", 0.0),
            ("dl_ms", 90.0),
            ("dl_fb", 0.0),
            ("dl_mx", 0.15),
            ("rv_ty", 1.0),
            ("rv_sz", 0.5),
            ("rv_dc", 1.8),
            ("rv_mx", 0.2),
        ],
    },
    Preset {
        name: "Wide Arpeggios",
        about: "Bright and even, with soft echoes at the sides.",
        bank: Bank::Clean,
        values: &[
            ("ly_lv", 8.0),
            ("cp_on", 1.0),
            ("cp_th", -26.0),
            ("cp_ra", 3.0),
            ("cp_mk", 3.0),
            ("cp_at", 8.0),
            ("am_on", 1.0),
            ("am_ty", 4.0),
            ("am_gn", 8.0),
            ("am_md", -2.0),
            ("am_tr", 1.0),
            ("am_ms", 6.0),
            ("cb_on", 1.0),
            ("cb_ty", 2.0),
            ("cb_mt", 2.0),
            ("cb_hc", 9_000.0),
            ("ch_on", 1.0),
            ("ch_rt", 0.4),
            ("ch_dp", 0.35),
            ("ch_mx", 0.35),
            ("dl_sy", 0.0),
            ("dl_ms", 380.0),
            ("dl_fb", 0.25),
            ("dl_pp", 1.0),
            ("dl_mx", 0.14),
            ("rv_ty", 1.0),
            ("rv_sz", 0.6),
            ("rv_dc", 2.6),
            ("rv_mx", 0.24),
        ],
    },
    Preset {
        name: "Edge of Breakup",
        about: "Clean when played softly, dirty when dug into.",
        bank: Bank::Crunch,
        values: &[
            ("ly_lv", 4.0),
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
        name: "Blues Crunch",
        about: "Warm grit with a spring reverb.",
        bank: Bank::Crunch,
        values: &[
            ("ly_lv", -1.5),
            ("am_on", 1.0),
            ("am_ty", 1.0),
            ("am_gn", 13.0),
            ("am_md", 2.0),
            ("am_ms", 10.0),
            ("cb_on", 1.0),
            ("cb_ty", 0.0),
            ("dl_on", 0.0),
            ("rv_ty", 2.0),
            ("rv_sz", 0.3),
            ("rv_dc", 1.0),
            ("rv_mx", 0.14),
        ],
    },
    Preset {
        name: "Classic Rock",
        about: "A cranked British amp, for riffs and chords.",
        bank: Bank::Crunch,
        values: &[
            ("ly_lv", 8.0),
            ("gt_on", 1.0),
            ("gt_th", -55.0),
            ("gt_cl", 6.0),
            ("am_on", 1.0),
            ("am_ty", 1.0),
            ("am_lv", -11.0),
            ("am_gn", 26.0),
            ("am_ms", 14.0),
            ("am_md", 4.0),
            ("am_bs", -6.0),
            ("am_pr", 0.0),
            ("cb_on", 1.0),
            ("cb_ty", 1.0),
            ("cb_mt", 2.0),
            ("cb_hc", 6_000.0),
            ("dl_on", 0.0),
            ("rv_sz", 0.25),
            ("rv_dc", 0.8),
            ("rv_mx", 0.1),
        ],
    },
    Preset {
        name: "Dig In",
        about: "Harder picking brings more drive.",
        bank: Bank::Crunch,
        values: &[
            ("dr_on", 1.0),
            ("dr_dr", 3.0),
            ("dr_tn", 3_000.0),
            ("dr_qb", 10.0),
            ("ev_sn", 0.6),
            ("ev_re", 250.0),
            ("env>dr_dr", 0.6),
            ("env>dr_tn", 0.2),
            ("dl_on", 0.0),
            ("rv_mx", 0.15),
        ],
    },
    Preset {
        name: "Modern Metal",
        about: "Tight and gated, for low tunings and palm mutes.",
        bank: Bank::HighGain,
        values: &[
            ("ly_lv", -3.5),
            ("gt_on", 1.0),
            ("gt_th", -44.0),
            ("gt_cl", 6.0),
            ("dr_on", 1.0),
            ("dr_ty", 3.0),
            ("dr_dr", 3.0),
            ("dr_tn", 5_500.0),
            ("dr_lv", 7.0),
            ("am_on", 1.0),
            ("am_ty", 2.0),
            ("am_gn", 24.0),
            ("am_bs", -1.0),
            ("am_md", 2.0),
            ("am_tr", 2.0),
            ("am_ms", 6.0),
            ("cb_on", 1.0),
            ("cb_ty", 1.0),
            ("am_lc", 0.8),
            ("am_sg", 0.4),
            ("cb_lc", 85.0),
            ("dl_on", 0.0),
            ("rv_ty", 0.0),
            ("rv_sz", 0.3),
            ("rv_dc", 1.0),
            ("rv_mx", 0.03),
        ],
    },
    Preset {
        name: "Low-Tuned Riffs",
        about: "Tight and dry, for low tunings and fast palm mutes.",
        bank: Bank::HighGain,
        values: &[
            ("ly_lv", -6.5),
            ("gt_on", 1.0),
            ("gt_th", -48.0),
            ("gt_ky", 1.0),
            ("am_on", 1.0),
            ("am_ty", 5.0),
            ("am_gn", 20.0),
            ("am_ms", 6.0),
            ("cb_on", 1.0),
            ("cb_ty", 1.0),
            ("cb_mc", 0.35),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        name: "Cinematic Wall",
        about: "Wide and huge, for slow heavy chords under a score.",
        bank: Bank::HighGain,
        values: &[
            ("ly_lv", -5.0),
            ("gt_on", 1.0),
            ("gt_th", -46.0),
            ("gt_cl", 6.0),
            ("dr_on", 1.0),
            ("dr_ty", 3.0),
            ("dr_dr", 3.0),
            ("dr_tn", 5_500.0),
            ("dr_lv", 6.0),
            ("am_on", 1.0),
            ("am_ty", 5.0),
            ("am_gn", 18.0),
            ("am_bs", 1.0),
            ("am_ms", 6.0),
            ("cb_on", 1.0),
            ("cb_ty", 1.0),
            ("cb_lc", 75.0),
            ("wd_on", 1.0),
            ("wd_ty", 1.0),
            ("wd_wd", 1.6),
            ("wd_tm", 18.0),
            ("dl_on", 0.0),
            ("rv_ty", 3.0),
            ("rv_pd", 30.0),
            ("rv_sz", 0.7),
            ("rv_dc", 2.8),
            ("rv_lc", 250.0),
            ("rv_dk", 0.5),
            ("rv_mx", 0.18),
        ],
    },
    Preset {
        name: "Doom Fuzz",
        about: "Slow, low and heavy.",
        bank: Bank::HighGain,
        values: &[
            ("ly_lv", -2.5),
            ("dr_on", 1.0),
            ("dr_ty", 5.0),
            ("dr_dr", 26.0),
            ("dr_tn", 2_200.0),
            ("am_on", 1.0),
            ("am_ty", 3.0),
            ("am_gn", 18.0),
            ("am_bs", 3.0),
            ("am_md", 2.0),
            ("am_ms", 12.0),
            ("cb_on", 1.0),
            ("cb_ty", 1.0),
            ("dl_on", 0.0),
            ("rv_ty", 0.0),
            ("rv_sz", 0.6),
            ("rv_dc", 2.2),
            ("rv_mx", 0.15),
        ],
    },
    Preset {
        name: "Singing Lead",
        about: "Smooth mids that hold every note.",
        bank: Bank::Leads,
        values: &[
            ("ly_lv", -2.5),
            ("cp_on", 1.0),
            ("cp_th", -26.0),
            ("cp_ra", 3.0),
            ("cp_mk", 2.0),
            ("cp_at", 10.0),
            ("am_on", 1.0),
            ("am_ty", 1.0),
            ("am_gn", 31.0),
            ("am_md", 7.0),
            ("am_tr", -3.0),
            ("am_ms", 8.0),
            ("am_bs", -5.0),
            ("am_pr", 1.0),
            ("cb_on", 1.0),
            ("cb_ty", 0.0),
            ("cb_mc", 0.4),
            ("dl_on", 0.0),
            ("rv_ty", 1.0),
            ("rv_sz", 0.5),
            ("rv_dc", 1.8),
            ("rv_mx", 0.18),
        ],
    },
    Preset {
        name: "Soaring Lead",
        about: "Smooth fuzz with a long echo.",
        bank: Bank::Leads,
        values: &[
            ("ly_lv", -4.0),
            ("cp_on", 1.0),
            ("cp_th", -22.0),
            ("cp_ra", 2.5),
            ("cp_mk", 1.0),
            ("cp_at", 10.0),
            ("dr_on", 1.0),
            ("dr_ty", 5.0),
            ("dr_dr", 20.0),
            ("dr_tn", 8_000.0),
            ("dr_md", 9.0),
            ("am_on", 1.0),
            ("am_ty", 0.0),
            ("am_gn", 12.0),
            ("am_md", 7.0),
            ("am_ms", 6.0),
            ("am_bs", -9.0),
            ("am_pr", 4.0),
            ("cb_on", 1.0),
            ("cb_ty", 1.0),
            ("cb_mt", 2.0),
            ("dl_sy", 0.0),
            ("dl_ms", 440.0),
            ("dl_fb", 0.35),
            ("dl_mx", 0.28),
            ("rv_ty", 1.0),
            ("rv_sz", 0.6),
            ("rv_dc", 2.4),
            ("rv_mx", 0.2),
        ],
    },
    Preset {
        name: "Octave Fuzz",
        about: "Fuzz with an octave below.",
        bank: Bank::Leads,
        values: &[
            ("ly_lv", -3.0),
            ("ps_pl", 4.0),
            ("ps_on", 1.0),
            ("ps_ty", 2.0),
            ("ps_o1", 0.7),
            ("ps_dr", 0.8),
            ("ps_tn", 1_200.0),
            ("dr_on", 1.0),
            ("dr_ty", 5.0),
            ("dr_dr", 26.0),
            ("dr_tn", 4_500.0),
            ("dr_md", 4.0),
            ("am_on", 1.0),
            ("am_ty", 1.0),
            ("am_gn", 12.0),
            ("am_ms", 6.0),
            ("cb_on", 1.0),
            ("cb_ty", 0.0),
            ("dl_on", 0.0),
            ("rv_ty", 2.0),
            ("rv_sz", 0.3),
            ("rv_dc", 1.0),
            ("rv_mx", 0.08),
        ],
    },
    Preset {
        name: "Harmony Guitars",
        about: "A lead with two players in thirds and fifths beside you. Set Key and Scale.",
        bank: Bank::Leads,
        values: &[
            ("ly_lv", -6.2),
            ("am_on", 1.0),
            ("am_ty", 1.0),
            ("am_gn", 26.0),
            ("am_ms", 8.0),
            ("cb_on", 1.0),
            ("cb_ty", 1.0),
            ("ps_on", 1.0),
            ("ps_st", 4.0),
            ("ps_s2", 7.0),
            ("ps_l2", 0.9),
            ("ps_sc", 1.0),
            ("ps_p1", -0.8),
            ("ps_p2", 0.8),
            ("ps_ls", 0.35),
            ("ps_mx", 0.45),
            ("dl_mx", 0.15),
            ("rv_mx", 0.2),
        ],
    },
    Preset {
        name: "Cinematic Swells",
        about: "Notes and chords fade in like strings, into a dark hall.",
        bank: Bank::Ambient,
        values: &[
            ("ly_lv", 8.0),
            ("cp_on", 1.0),
            ("cp_th", -28.0),
            ("cp_ra", 3.0),
            ("cp_mk", 4.0),
            ("sw_on", 1.0),
            ("sw_at", 450.0),
            ("ch_on", 1.0),
            ("ch_ty", 2.0),
            ("ch_rt", 0.2),
            ("ch_dp", 0.5),
            ("ch_mx", 0.35),
            ("dl_dv", 8.0),
            ("dl_fb", 0.5),
            ("dl_tn", 3_000.0),
            ("dl_mx", 0.3),
            ("rv_ty", 3.0),
            ("rv_pd", 30.0),
            ("rv_sz", 0.95),
            ("rv_dc", 7.0),
            ("rv_dm", 0.5),
            ("rv_lc", 150.0),
            ("rv_mx", 0.45),
        ],
    },
    Preset {
        name: "Dotted Echoes",
        about: "Rhythmic echoes that fill in between the notes.",
        bank: Bank::Ambient,
        values: &[
            ("ly_lv", 6.0),
            ("cp_on", 1.0),
            ("cp_th", -22.0),
            ("cp_ra", 2.5),
            ("cp_mk", 2.0),
            ("cp_at", 10.0),
            ("am_on", 1.0),
            ("am_ty", 0.0),
            ("am_gn", 17.0),
            ("am_bs", -4.0),
            ("am_tr", 3.0),
            ("am_ms", 6.0),
            ("am_pr", 3.0),
            ("cb_on", 1.0),
            ("cb_ty", 2.0),
            ("cb_mt", 2.0),
            ("cb_hc", 9_000.0),
            ("dl_dv", 7.0),
            ("dl_fb", 0.4),
            ("dl_mx", 0.42),
            ("dl_md", 0.15),
            ("dl_tn", 7_000.0),
            ("rv_ty", 1.0),
            ("rv_sz", 0.5),
            ("rv_dc", 2.0),
            ("rv_mx", 0.2),
        ],
    },
    Preset {
        name: "Clear Echoes",
        about: "Dotted echoes from side to side in a hall.",
        bank: Bank::Ambient,
        values: &[
            ("ly_lv", 6.5),
            ("cp_on", 1.0),
            ("cp_th", -22.0),
            ("cp_ra", 2.5),
            ("cp_mk", 2.0),
            ("cp_at", 10.0),
            ("am_on", 1.0),
            ("am_ty", 4.0),
            ("am_gn", 8.0),
            ("am_md", -2.0),
            ("am_tr", 1.0),
            ("am_ms", 6.0),
            ("cb_on", 1.0),
            ("cb_ty", 2.0),
            ("cb_mt", 2.0),
            ("cb_hc", 9_000.0),
            ("dl_dv", 7.0),
            ("dl_fb", 0.42),
            ("dl_md", 0.1),
            ("dl_pp", 1.0),
            ("dl_mx", 0.4),
            ("rv_ty", 3.0),
            ("rv_sz", 0.7),
            ("rv_dc", 3.5),
            ("rv_dm", 0.5),
            ("rv_mx", 0.25),
        ],
    },
    Preset {
        name: "Shimmer Hall",
        about: "A huge hall that rises an octave as it fades.",
        bank: Bank::Ambient,
        values: &[
            ("ly_lv", 1.0),
            ("dl_fb", 0.4),
            ("dl_mx", 0.2),
            ("rv_pd", 40.0),
            ("rv_sz", 0.9),
            ("rv_dc", 6.0),
            ("rv_dm", 0.8),
            ("rv_sh", 0.8),
            ("rv_mx", 0.4),
            ("rv_hc", 4_000.0),
        ],
    },
    Preset {
        name: "Warm Shimmer",
        about: "A soft octave that rises behind a clean amp.",
        bank: Bank::Ambient,
        values: &[
            ("ly_lv", 7.0),
            ("cp_on", 1.0),
            ("cp_th", -24.0),
            ("cp_ra", 2.5),
            ("cp_mk", 2.0),
            ("cp_at", 10.0),
            ("am_on", 1.0),
            ("am_ty", 4.0),
            ("am_gn", 8.0),
            ("am_md", -2.0),
            ("am_ms", 6.0),
            ("cb_on", 1.0),
            ("cb_ty", 2.0),
            ("cb_mt", 2.0),
            ("cb_hc", 8_000.0),
            ("dl_dv", 7.0),
            ("dl_fb", 0.35),
            ("dl_mx", 0.2),
            ("rv_pd", 30.0),
            ("rv_sz", 0.9),
            ("rv_dc", 6.0),
            ("rv_dm", 0.9),
            ("rv_hc", 5_000.0),
            ("rv_sh", 0.5),
            ("rv_mx", 0.4),
        ],
    },
    Preset {
        name: "Ambient Wash",
        about: "Everything melts into echo and reverb.",
        bank: Bank::Ambient,
        values: &[
            ("ly_lv", 3.0),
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
        name: "Slow Clouds",
        about: "Chords without a pick, drifting into a huge hall.",
        bank: Bank::Ambient,
        values: &[
            ("ly_lv", 11.0),
            ("sw_on", 1.0),
            ("sw_at", 350.0),
            ("am_on", 1.0),
            ("am_ty", 4.0),
            ("am_gn", 8.0),
            ("am_md", -2.0),
            ("am_ms", 6.0),
            ("cb_on", 1.0),
            ("cb_ty", 2.0),
            ("cb_mt", 2.0),
            ("cb_hc", 7_000.0),
            ("ch_on", 1.0),
            ("ch_rt", 0.25),
            ("ch_dp", 0.5),
            ("ch_mx", 0.35),
            ("dl_pp", 1.0),
            ("dl_fb", 0.5),
            ("dl_tn", 4_000.0),
            ("dl_mx", 0.3),
            ("rv_ty", 3.0),
            ("rv_pd", 20.0),
            ("rv_sz", 1.0),
            ("rv_dc", 8.0),
            ("rv_dm", 0.7),
            ("rv_hc", 6_000.0),
            ("rv_sh", 0.3),
            ("rv_mx", 0.5),
        ],
    },
    Preset {
        name: "Shoegaze",
        about: "Fuzz inside a cloud of reverb.",
        bank: Bank::Ambient,
        values: &[
            ("ly_lv", -1.0),
            ("dr_on", 1.0),
            ("dr_ty", 5.0),
            ("dr_dr", 24.0),
            ("dr_tn", 3_500.0),
            ("am_on", 1.0),
            ("am_ty", 0.0),
            ("am_gn", 10.0),
            ("am_ms", 6.0),
            ("cb_on", 1.0),
            ("cb_ty", 0.0),
            ("ch_on", 1.0),
            ("ch_rt", 0.4),
            ("ch_dp", 0.7),
            ("ch_mx", 0.5),
            ("dl_dv", 5.0),
            ("dl_fb", 0.5),
            ("dl_mx", 0.3),
            ("dl_md", 0.5),
            ("rv_ty", 3.0),
            ("rv_sz", 0.85),
            ("rv_dc", 6.0),
            ("rv_mx", 0.5),
            ("rv_md", 0.5),
        ],
    },
    Preset {
        name: "Freeze Pad",
        about: "Switch on Freeze to hold a chord and play over it.",
        bank: Bank::Ambient,
        values: &[
            ("ly_lv", 0.5),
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
        name: "Organ",
        about: "Chords too, through a rotating speaker.",
        bank: Bank::Ambient,
        values: &[
            ("ly_lv", 3.5),
            ("eq_on", 1.0),
            ("eq_lc", 50.0),
            ("eq_hc", 6_000.0),
            ("cp_on", 1.0),
            ("cp_th", -36.0),
            ("cp_ra", 10.0),
            ("cp_at", 2.0),
            ("cp_re", 400.0),
            ("cp_mk", 16.0),
            ("dr_on", 1.0),
            ("dr_ty", 8.0),
            ("dr_dr", 8.0),
            ("dr_tn", 12_000.0),
            ("dr_lv", 1.5),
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
            ("ch_ty", 7.0),
            ("ch_fs", 1.0),
            ("ch_dp", 0.8),
            ("ch_mx", 1.0),
            ("dl_on", 0.0),
            ("rv_sz", 0.4),
            ("rv_dc", 1.4),
            ("rv_mx", 0.18),
        ],
    },
    Preset {
        name: "Steel-String",
        about: "Bright and full, for strumming and picking.",
        bank: Bank::Acoustic,
        values: &[
            ("ly_lv", 1.2),
            ("ac_on", 1.0),
            ("ac_ty", 0.0),
            ("ac_tn", 2.0),
            ("ac_pl", 3.0),
            ("cp_on", 1.0),
            ("cp_th", -24.0),
            ("cp_ra", 1.6),
            ("cp_at", 15.0),
            ("cp_mk", 1.5),
            ("dl_on", 0.0),
            ("rv_pd", 5.0),
            ("rv_sz", 0.3),
            ("rv_dc", 1.0),
            ("rv_mx", 0.12),
        ],
    },
    Preset {
        name: "Nylon-String",
        about: "Round and warm, for fingerpicking.",
        bank: Bank::Acoustic,
        values: &[
            ("ly_lv", 1.6),
            ("ac_on", 1.0),
            ("ac_ty", 2.0),
            ("ac_pl", 3.0),
            ("cp_on", 1.0),
            ("cp_th", -24.0),
            ("cp_ra", 1.6),
            ("cp_at", 15.0),
            ("cp_mk", 1.5),
            ("dl_on", 0.0),
            ("rv_pd", 5.0),
            ("rv_sz", 0.3),
            ("rv_dc", 1.0),
            ("rv_mx", 0.12),
        ],
    },
    Preset {
        name: "Ambient Acoustic",
        about: "A nylon guitar in a wide, slow space.",
        bank: Bank::Acoustic,
        values: &[
            ("ly_lv", 3.0),
            ("ac_on", 1.0),
            ("ac_ty", 2.0),
            ("ac_pl", 2.0),
            ("cp_on", 1.0),
            ("cp_th", -24.0),
            ("cp_ra", 2.0),
            ("cp_at", 15.0),
            ("cp_mk", 2.0),
            ("dl_dv", 7.0),
            ("dl_fb", 0.35),
            ("dl_tn", 3_500.0),
            ("dl_mx", 0.18),
            ("rv_ty", 3.0),
            ("rv_pd", 30.0),
            ("rv_sz", 0.85),
            ("rv_dc", 4.5),
            ("rv_lc", 150.0),
            ("rv_mx", 0.32),
        ],
    },
    Preset {
        name: "Guitar to Bass",
        about: "Makes a guitar a bass. Single notes.",
        bank: Bank::Bass,
        values: &[
            ("ly_lv", 4.5),
            ("eq_on", 1.0),
            ("eq_hc", 2_500.0),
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
        name: "Bass Amp",
        about: "For a real bass.",
        bank: Bank::Bass,
        values: &[
            ("ly_lv", 6.0),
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
        name: "Clean Bass",
        about: "For a real bass. Even and deep, without an amp.",
        bank: Bank::Bass,
        values: &[
            ("ly_lv", 2.0),
            ("eq_on", 1.0),
            ("eq_lc", 35.0),
            ("eq_lo", 2.0),
            ("eq_lf", 90.0),
            ("eq_md", -2.5),
            ("eq_mf", 400.0),
            ("cp_on", 1.0),
            ("cp_th", -24.0),
            ("cp_ra", 4.0),
            ("cp_at", 20.0),
            ("cp_re", 150.0),
            ("cp_mk", 5.0),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        name: "Driven Bass",
        about: "For a real bass. Grit on top, the lows stay firm.",
        bank: Bank::Bass,
        values: &[
            ("ly_lv", 6.0),
            ("cp_on", 1.0),
            ("cp_th", -24.0),
            ("cp_ra", 4.0),
            ("cp_at", 15.0),
            ("cp_mk", 4.0),
            ("dr_on", 1.0),
            ("dr_ty", 1.0),
            ("dr_dr", 20.0),
            ("dr_lc", 2.0),
            ("dr_mx", 0.5),
            ("am_on", 1.0),
            ("am_ty", 3.0),
            ("am_lv", -4.0),
            ("am_gn", 14.0),
            ("am_ms", 8.0),
            ("cb_on", 1.0),
            ("cb_ty", 3.0),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        name: "Vocal Polish",
        about: "Clears, evens out and adds a little space.",
        bank: Bank::Voice,
        values: &[
            ("eq_on", 1.0),
            ("eq_lc", 90.0),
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
        name: "Spoken Voice",
        about: "For talking in videos. Clear, even and dry.",
        bank: Bank::Voice,
        values: &[
            ("gt_on", 1.0),
            ("gt_th", -55.0),
            ("gt_ra", 3.0),
            ("gt_rg", 12.0),
            ("gt_re", 250.0),
            ("eq_on", 1.0),
            ("eq_lc", 90.0),
            ("eq_md", -2.5),
            ("eq_mf", 300.0),
            ("eq_hi", 2.0),
            ("cp_on", 1.0),
            ("cp_th", -26.0),
            ("cp_ra", 4.0),
            ("cp_at", 5.0),
            ("cp_re", 120.0),
            ("cp_mk", 8.0),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        name: "Doubled Voice",
        about: "Three takes in one, for choruses.",
        bank: Bank::Voice,
        values: &[
            ("eq_on", 1.0),
            ("eq_lc", 100.0),
            ("eq_md", -1.5),
            ("eq_mf", 400.0),
            ("eq_hi", 2.5),
            ("cp_on", 1.0),
            ("cp_th", -24.0),
            ("cp_ra", 4.0),
            ("cp_at", 5.0),
            ("cp_re", 100.0),
            ("cp_mk", 5.0),
            ("wd_on", 1.0),
            ("wd_ty", 1.0),
            ("wd_wd", 1.5),
            ("wd_tm", 22.0),
            ("dl_mx", 0.1),
            ("dl_fb", 0.2),
            ("dl_tn", 3_500.0),
            ("rv_ty", 1.0),
            ("rv_pd", 25.0),
            ("rv_dc", 1.6),
            ("rv_mx", 0.18),
        ],
    },
    Preset {
        name: "Robot Voice",
        about: "Snaps to the nearest note.",
        bank: Bank::Voice,
        values: &[
            ("at_on", 1.0),
            ("at_sp", 0.0),
            ("at_pl", 0.0),
            ("cp_on", 1.0),
            ("cp_th", -22.0),
            ("cp_mk", 4.0),
            ("dl_mx", 0.1),
            ("rv_mx", 0.14),
        ],
    },
];

/// What each effect's own menu offers: the uses people look for by name, each under its heading.
pub const EFFECT_PRESETS: &[(Stage, &str, &str, Values)] = &[
    (
        Stage::Gate,
        "",
        "Noise Cleanup",
        &[("gt_th", -60.0), ("gt_ra", 3.0), ("gt_rg", 15.0), ("gt_re", 250.0)],
    ),
    (
        Stage::Gate,
        "",
        "Tight Metal",
        &[("gt_th", -42.0), ("gt_ra", 20.0), ("gt_rg", 60.0), ("gt_at", 0.5), ("gt_re", 40.0)],
    ),
    (
        Stage::Gate,
        "",
        "Behind an Amp",
        &[("gt_ky", 1.0), ("gt_th", -48.0), ("gt_cl", 8.0), ("gt_ra", 20.0), ("gt_rg", 60.0)],
    ),
    (
        Stage::Gate,
        "",
        "Soft and Natural",
        &[("gt_th", -58.0), ("gt_ra", 2.0), ("gt_rg", 10.0), ("gt_re", 400.0)],
    ),
    (
        Stage::Gate,
        "",
        "Staccato",
        &[("gt_th", -30.0), ("gt_ra", 20.0), ("gt_rg", 70.0), ("gt_at", 0.5), ("gt_re", 25.0)],
    ),
    (Stage::Eq, "Clean up", "Remove Rumble", &[("eq_lc", 80.0)]),
    (Stage::Eq, "Clean up", "Less Mud", &[("eq_md", -5.0), ("eq_mf", 350.0)]),
    (Stage::Eq, "Clean up", "Remove Fizz", &[("eq_hc", 7_500.0)]),
    (
        Stage::Eq,
        "Clean up",
        "Fit the Mix",
        &[
            ("eq_lc", 90.0),
            ("eq_ls", 1.0),
            ("eq_md", -2.5),
            ("eq_mf", 350.0),
            ("eq_m2", 2.5),
            ("eq_hc", 10_000.0),
        ],
    ),
    (Stage::Eq, "Tone", "Warmer", &[("eq_lo", 3.0), ("eq_hi", -3.0)]),
    (Stage::Eq, "Tone", "More Bite", &[("eq_md", 5.0), ("eq_mf", 3_000.0)]),
    (Stage::Eq, "Tone", "Lead Lift", &[("eq_md", 4.0), ("eq_mf", 1_500.0)]),
    (Stage::Eq, "Tone", "Smile", &[("eq_lo", 5.0), ("eq_md", -4.0), ("eq_hi", 5.0)]),
    (Stage::Eq, "Tone", "Mid Boost", &[("eq_md", 7.5)]),
    (Stage::Eq, "Tone", "Mid Scoop", &[("eq_md", -7.5)]),
    (
        Stage::Eq,
        "Tone",
        "Acoustic Sparkle",
        &[("eq_lc", 80.0), ("eq_md", -3.0), ("eq_mf", 300.0), ("eq_hi", 4.0)],
    ),
    (
        Stage::Eq,
        "Tone",
        "Bass Guitar",
        &[("eq_lo", 3.0), ("eq_lf", 90.0), ("eq_md", -3.0), ("eq_mf", 400.0)],
    ),
    (Stage::Eq, "Effect", "Telephone", &[("eq_lc", 500.0), ("eq_hc", 2_500.0), ("eq_rs", 1.5)]),
    (Stage::Eq, "Effect", "Underwater", &[("eq_hc", 400.0), ("eq_rs", 2.0)]),
    (Stage::Compressor, "Guitar", "Light Touch", &[("cp_th", -15.0), ("cp_mk", 2.0)]),
    (
        Stage::Compressor,
        "Guitar",
        "Funk Squash",
        &[("cp_th", -28.0), ("cp_ra", 6.0), ("cp_at", 3.0), ("cp_re", 80.0), ("cp_mk", 8.0)],
    ),
    (
        Stage::Compressor,
        "Guitar",
        "Country Squash",
        &[
            ("cp_ty", 2.0),
            ("cp_th", -32.0),
            ("cp_ra", 8.0),
            ("cp_at", 4.0),
            ("cp_re", 90.0),
            ("cp_am", 1.0),
        ],
    ),
    (
        Stage::Compressor,
        "Guitar",
        "Long Sustain",
        &[("cp_th", -36.0), ("cp_ra", 8.0), ("cp_re", 400.0), ("cp_mk", 14.0)],
    ),
    (
        Stage::Compressor,
        "Guitar",
        "Smooth Optical",
        &[("cp_ty", 1.0), ("cp_th", -30.0), ("cp_ra", 4.0), ("cp_at", 20.0), ("cp_am", 1.0)],
    ),
    (
        Stage::Compressor,
        "Bass, voice and mix",
        "Bass Leveler",
        &[("cp_th", -24.0), ("cp_ra", 4.0), ("cp_at", 20.0), ("cp_re", 150.0), ("cp_mk", 5.0)],
    ),
    (
        Stage::Compressor,
        "Bass, voice and mix",
        "Voice Leveler",
        &[("cp_th", -26.0), ("cp_ra", 3.0), ("cp_at", 8.0), ("cp_re", 120.0), ("cp_am", 1.0)],
    ),
    (
        Stage::Compressor,
        "Bass, voice and mix",
        "Parallel",
        &[("cp_th", -36.0), ("cp_ra", 10.0), ("cp_mk", 12.0), ("cp_mx", 0.5)],
    ),
    (
        Stage::Compressor,
        "Bass, voice and mix",
        "Duck Under Drums",
        &[("cp_ky", 1.0), ("cp_th", -35.0), ("cp_ra", 6.0), ("cp_at", 2.0), ("cp_re", 150.0)],
    ),
    (Stage::Sustainer, "", "Gentle", &[("su_su", 0.25)]),
    (Stage::Sustainer, "", "Long", &[("su_su", 0.5)]),
    (Stage::Sustainer, "", "Singing Harmonics", &[("su_su", 0.7), ("su_bl", 0.5), ("su_hm", 1.0)]),
    (
        Stage::Sustainer,
        "",
        "Feedback",
        &[("su_su", 0.9), ("su_bl", 0.8), ("su_hm", 1.0), ("su_bt", 1.5)],
    ),
    (Stage::Sustainer, "", "Freeze Only", &[("su_su", 0.0), ("su_fl", 0.7)]),
    (Stage::Swell, "", "Soft Pick", &[("sw_at", 60.0)]),
    (Stage::Swell, "", "Violin", &[("sw_at", 250.0)]),
    (Stage::Swell, "", "Volume Knob", &[("sw_at", 450.0)]),
    (Stage::Swell, "", "Slow Pad", &[("sw_at", 1_200.0)]),
    (Stage::Vocoder, "", "Clear Words", &[("vc_cl", 0.7), ("vc_fb", 1.0), ("vc_rs", 7.0)]),
    (Stage::Vocoder, "", "More Consonants", &[("vc_rs", 5.0), ("vc_hs", 0.6)]),
    (Stage::Vocoder, "", "Smooth Robot", &[("vc_rs", 43.0)]),
    (Stage::Vocoder, "", "Giant", &[("vc_cl", 0.5), ("vc_fm", -5.0)]),
    (Stage::Vocoder, "", "Small and Bright", &[("vc_fm", 5.0)]),
    (Stage::Vocoder, "", "Voice and Guitar", &[("vc_mx", 0.5)]),
    (
        Stage::Delay,
        "Short",
        "Slapback",
        &[("dl_sy", 0.0), ("dl_ms", 110.0), ("dl_fb", 0.08), ("dl_tn", 4_500.0), ("dl_mx", 0.3)],
    ),
    (
        Stage::Delay,
        "Short",
        "Thicken",
        &[("dl_sy", 0.0), ("dl_ms", 45.0), ("dl_fb", 0.0), ("dl_mx", 0.4)],
    ),
    (Stage::Delay, "With the song", "Quarter Notes", &[("dl_dv", 8.0), ("dl_mx", 0.3)]),
    (
        Stage::Delay,
        "With the song",
        "Dotted Eighths",
        &[("dl_dv", 7.0), ("dl_fb", 0.4), ("dl_mx", 0.4)],
    ),
    (Stage::Delay, "With the song", "Eighth Notes", &[("dl_dv", 5.0), ("dl_mx", 0.3)]),
    (
        Stage::Delay,
        "With the song",
        "Ping-Pong",
        &[("dl_pp", 1.0), ("dl_fb", 0.45), ("dl_mx", 0.35)],
    ),
    (
        Stage::Delay,
        "With the song",
        "Two Heads",
        &[("dl_ty", 1.0), ("dl_dv", 8.0), ("dl_h2", 0.8), ("dl_fb", 0.4), ("dl_mx", 0.35)],
    ),
    (
        Stage::Delay,
        "Vintage",
        "Dark Tape",
        &[
            ("dl_ty", 1.0),
            ("dl_sy", 0.0),
            ("dl_ms", 380.0),
            ("dl_fb", 0.5),
            ("dl_tn", 2_200.0),
            ("dl_md", 0.5),
            ("dl_mx", 0.3),
        ],
    ),
    (
        Stage::Delay,
        "Vintage",
        "Analog Pedal",
        &[("dl_ty", 2.0), ("dl_sy", 0.0), ("dl_ms", 330.0), ("dl_fb", 0.45), ("dl_mx", 0.35)],
    ),
    (
        Stage::Delay,
        "Leads and ambient",
        "Solo",
        &[("dl_sy", 0.0), ("dl_ms", 440.0), ("dl_fb", 0.35), ("dl_mx", 0.25)],
    ),
    (
        Stage::Delay,
        "Leads and ambient",
        "Ducked",
        &[("dl_dv", 8.0), ("dl_dk", 0.6), ("dl_lc", 200.0), ("dl_fb", 0.45), ("dl_mx", 0.45)],
    ),
    (
        Stage::Delay,
        "Leads and ambient",
        "Long Trails",
        &[
            ("dl_dv", 8.0),
            ("dl_fb", 0.65),
            ("dl_md", 0.3),
            ("dl_tn", 3_500.0),
            ("dl_lc", 200.0),
            ("dl_mx", 0.4),
        ],
    ),
    (
        Stage::Reverb,
        "Rooms",
        "Tight Ambience",
        &[("rv_pd", 0.0), ("rv_sz", 0.15), ("rv_dc", 0.4), ("rv_mx", 0.25)],
    ),
    (Stage::Reverb, "Rooms", "Small Room", &[("rv_pd", 5.0), ("rv_sz", 0.25), ("rv_dc", 0.6)]),
    (Stage::Reverb, "Rooms", "Medium Room", &[("rv_sz", 0.5), ("rv_dc", 1.8)]),
    (
        Stage::Reverb,
        "Rooms",
        "Large Hall",
        &[("rv_ty", 3.0), ("rv_pd", 35.0), ("rv_sz", 0.75), ("rv_dc", 3.8), ("rv_mx", 0.32)],
    ),
    (Stage::Reverb, "Vintage", "Plate", &[("rv_ty", 1.0), ("rv_dc", 2.0), ("rv_dm", 0.25)]),
    (
        Stage::Reverb,
        "Vintage",
        "Spring",
        &[("rv_ty", 2.0), ("rv_pd", 0.0), ("rv_sz", 0.35), ("rv_dc", 1.6)],
    ),
    (
        Stage::Reverb,
        "Ambient",
        "Shimmer",
        &[("rv_pd", 40.0), ("rv_sz", 0.9), ("rv_dc", 6.0), ("rv_sh", 0.8), ("rv_mx", 0.4)],
    ),
    (
        Stage::Reverb,
        "Ambient",
        "Dark Cathedral",
        &[
            ("rv_ty", 3.0),
            ("rv_sz", 1.0),
            ("rv_dc", 8.0),
            ("rv_dm", 0.7),
            ("rv_lc", 150.0),
            ("rv_mx", 0.4),
        ],
    ),
    (
        Stage::Reverb,
        "Ambient",
        "Endless",
        &[
            ("rv_ty", 3.0),
            ("rv_sz", 1.0),
            ("rv_dc", 16.0),
            ("rv_lc", 200.0),
            ("rv_md", 0.7),
            ("rv_mx", 0.5),
        ],
    ),
    (
        Stage::Reverb,
        "Ambient",
        "Behind the Playing",
        &[("rv_ty", 3.0), ("rv_dc", 4.0), ("rv_lc", 250.0), ("rv_dk", 0.8), ("rv_mx", 0.45)],
    ),
    (Stage::Autotune, "", "Natural", &[("at_sp", 195.0), ("at_am", 0.8)]),
    (Stage::Autotune, "", "Tight Pop", &[("at_sp", 25.0)]),
    (Stage::Autotune, "", "Keep Vibrato", &[("at_sp", 25.0), ("at_vb", 1.0)]),
    (Stage::Autotune, "", "Robot", &[("at_sp", 0.0)]),
    (Stage::Autotune, "", "Doubled", &[("at_sp", 40.0), ("at_mx", 0.5)]),
    (Stage::Acoustic, "Steel", "Steel-String", &[("ac_ty", 0.0)]),
    (Stage::Acoustic, "Steel", "12-String", &[("ac_ty", 1.0)]),
    (Stage::Acoustic, "Steel", "Small Body", &[("ac_bd", 0.25)]),
    (Stage::Acoustic, "Steel", "Large Body", &[("ac_bd", 0.75)]),
    (Stage::Acoustic, "Steel", "Bright", &[("ac_tn", 5.0), ("ac_at", 0.7)]),
    (Stage::Acoustic, "Steel", "Warm", &[("ac_tn", -5.0), ("ac_at", 0.3)]),
    (Stage::Acoustic, "Nylon", "Nylon-String", &[("ac_ty", 2.0)]),
    (Stage::Acoustic, "Nylon", "Soft Nylon", &[("ac_ty", 2.0), ("ac_tn", -5.0), ("ac_at", 0.2)]),
    (Stage::Split, "", "Half and Half", &[("sp_mx", 0.5)]),
    (Stage::Split, "", "Mostly Dry", &[("sp_mx", 0.25)]),
    (Stage::Split, "", "Left and Right", &[("sp_sp", 1.0)]),
    (Stage::Return, "", "Quieter", &[("rt_lv", -3.0)]),
    (Stage::Return, "", "Even", &[("rt_lv", 0.0)]),
    (Stage::Return, "", "Last Path Only", &[("rt_la", 1.0)]),
    (Stage::Width, "Doubling", "Double Track", &[("wd_ty", 1.0), ("wd_wd", 1.5), ("wd_tm", 18.0)]),
    (Stage::Width, "Doubling", "Tight Double", &[("wd_ty", 1.0), ("wd_wd", 1.0), ("wd_tm", 9.0)]),
    (Stage::Width, "Doubling", "Big Doubles", &[("wd_ty", 1.0), ("wd_wd", 2.0), ("wd_tm", 28.0)]),
    (Stage::Width, "Stereo", "Wide", &[("wd_wd", 1.5)]),
    (Stage::Width, "Stereo", "Very Wide", &[("wd_wd", 2.0), ("wd_mn", 200.0)]),
    (Stage::Width, "Stereo", "Mono to Stereo", &[("wd_ty", 2.0), ("wd_wd", 1.0)]),
    (Stage::Width, "Stereo", "Mono", &[("wd_wd", 0.0)]),
    (
        Stage::Wah,
        "Follows your picking",
        "Auto-Wah",
        &[("wh_ev", 1.0), ("wh_sn", 0.6), ("wh_rs", 5.0)],
    ),
    (
        Stage::Wah,
        "Follows your picking",
        "Pedal Auto-Wah",
        &[
            ("wh_ty", 1.0),
            ("wh_ev", 1.0),
            ("wh_sn", 0.6),
            ("wh_hi", 2_000.0),
            ("wh_at", 15.0),
            ("wh_re", 200.0),
        ],
    ),
    (
        Stage::Wah,
        "Follows your picking",
        "Reverse Auto-Wah",
        &[("wh_ev", 1.0), ("wh_dn", 1.0), ("wh_sn", 0.6), ("wh_rs", 4.0), ("wh_re", 250.0)],
    ),
    (
        Stage::Wah,
        "Follows your picking",
        "Bass Auto-Wah",
        &[("wh_ev", 1.0), ("wh_lo", 150.0), ("wh_hi", 1_200.0), ("wh_rs", 2.5), ("wh_mx", 0.7)],
    ),
    (
        Stage::Wah,
        "Follows your picking",
        "Squelch",
        &[
            ("wh_ty", 4.0),
            ("wh_ev", 1.0),
            ("wh_sn", 0.6),
            ("wh_lo", 180.0),
            ("wh_hi", 3_200.0),
            ("wh_rs", 7.0),
            ("wh_dr", 9.0),
            ("wh_re", 180.0),
        ],
    ),
    (
        Stage::Wah,
        "Follows your picking",
        "Acid",
        &[
            ("wh_ty", 2.0),
            ("wh_st", 1.0),
            ("wh_ev", 1.0),
            ("wh_at", 2.0),
            ("wh_re", 150.0),
            ("wh_lo", 250.0),
            ("wh_hi", 3_000.0),
            ("wh_rs", 8.0),
            ("wh_dr", 12.0),
        ],
    ),
    (Stage::Wah, "Sweeps", "Slow Sweep", &[("wh_rt", 0.4)]),
    (
        Stage::Wah,
        "Sweeps",
        "Analog Sweep",
        &[("wh_ty", 4.0), ("wh_rt", 0.15), ("wh_lo", 250.0), ("wh_hi", 4_000.0), ("wh_rs", 4.0)],
    ),
    (
        Stage::Wah,
        "Sweeps",
        "Slow in Time",
        &[
            ("wh_ty", 2.0),
            ("wh_st", 1.0),
            ("wh_sy", 1.0),
            ("wh_lo", 260.0),
            ("wh_hi", 2_400.0),
            ("wh_rs", 3.0),
            ("wh_dv", 12.0),
        ],
    ),
    (
        Stage::Wah,
        "Sweeps",
        "Fast in Time",
        &[
            ("wh_ty", 2.0),
            ("wh_st", 1.0),
            ("wh_sy", 1.0),
            ("wh_lo", 260.0),
            ("wh_hi", 2_400.0),
            ("wh_rs", 3.0),
            ("wh_dv", 5.0),
        ],
    ),
    (Stage::Wah, "By hand", "Pedal by Hand", &[("wh_ty", 1.0), ("wh_mn", 1.0), ("wh_hi", 2_000.0)]),
    (
        Stage::Wah,
        "By hand",
        "Cocked Wah",
        &[("wh_lo", 1_000.0), ("wh_hi", 1_000.0), ("wh_rs", 4.0)],
    ),
    (
        Stage::Wah,
        "By hand",
        "Low-Pass Filter",
        &[
            ("wh_ty", 2.0),
            ("wh_st", 1.0),
            ("wh_mn", 1.0),
            ("wh_lo", 200.0),
            ("wh_hi", 3_200.0),
            ("wh_rs", 2.0),
        ],
    ),
    (
        Stage::Wah,
        "By hand",
        "High-Pass Filter",
        &[
            ("wh_ty", 3.0),
            ("wh_st", 1.0),
            ("wh_mn", 1.0),
            ("wh_lo", 200.0),
            ("wh_hi", 3_200.0),
            ("wh_rs", 2.0),
        ],
    ),
    (Stage::Drive, "Overdrive", "Light Breakup", &[("dr_dr", 10.0)]),
    (Stage::Drive, "Overdrive", "Overdrive", &[("dr_dr", 20.0)]),
    (Stage::Drive, "Overdrive", "Screamer", &[("dr_ty", 3.0), ("dr_dr", 20.0)]),
    (
        Stage::Drive,
        "Overdrive",
        "Boost for Amps",
        &[("dr_ty", 3.0), ("dr_dr", 5.0), ("dr_lv", 6.0)],
    ),
    (
        Stage::Drive,
        "Overdrive",
        "Tube",
        &[("dr_ty", 10.0), ("dr_dr", 14.0), ("dr_tn", 10_000.0), ("dr_lv", 4.4)],
    ),
    (Stage::Drive, "Distortion", "Distortion", &[("dr_ty", 1.0), ("dr_dr", 20.0)]),
    (Stage::Drive, "Distortion", "Heavy Distortion", &[("dr_ty", 1.0), ("dr_dr", 30.0)]),
    (Stage::Drive, "Distortion", "Hard Clip", &[("dr_ty", 4.0), ("dr_dr", 20.0)]),
    (Stage::Drive, "Distortion", "Metal Folder", &[("dr_ty", 7.0), ("dr_dr", 30.0)]),
    (Stage::Drive, "Fuzz", "Fuzz", &[("dr_ty", 2.0), ("dr_dr", 20.0)]),
    (Stage::Drive, "Fuzz", "Big Fuzz", &[("dr_ty", 5.0), ("dr_dr", 20.0)]),
    (Stage::Drive, "Fuzz", "Octave Fuzz", &[("dr_ty", 6.0), ("dr_dr", 20.0)]),
    (
        Stage::Drive,
        "Warmth and bass",
        "Warm",
        &[("dr_ty", 8.0), ("dr_dr", 18.0), ("dr_tn", 12_000.0), ("dr_lv", 5.8)],
    ),
    (
        Stage::Drive,
        "Warmth and bass",
        "Warm Parallel",
        &[("dr_ty", 8.0), ("dr_dr", 26.0), ("dr_tn", 6_000.0), ("dr_lv", 7.3), ("dr_mx", 0.35)],
    ),
    (
        Stage::Drive,
        "Warmth and bass",
        "Tape",
        &[("dr_ty", 9.0), ("dr_dr", 15.0), ("dr_tn", 12_000.0), ("dr_lv", 4.7)],
    ),
    (
        Stage::Drive,
        "Warmth and bass",
        "Bass Drive",
        &[("dr_ty", 1.0), ("dr_dr", 20.0), ("dr_lc", 2.0), ("dr_mx", 0.5)],
    ),
    (Stage::Amp, "Clean", "Clean", &[("am_ty", 0.0), ("am_gn", 10.0)]),
    (
        Stage::Amp,
        "Clean",
        "Bright Clean",
        &[("am_ty", 0.0), ("am_gn", 10.0), ("am_tr", 5.0), ("am_bs", -2.0)],
    ),
    (
        Stage::Amp,
        "Clean",
        "Warm Clean",
        &[("am_ty", 0.0), ("am_gn", 10.0), ("am_tr", -4.0), ("am_bs", 2.0)],
    ),
    (Stage::Amp, "Clean", "Chime Clean", &[("am_ty", 4.0), ("am_gn", 8.0), ("am_br", 0.4)]),
    (Stage::Amp, "Crunch", "Edge of Breakup", &[("am_ty", 1.0), ("am_gn", 10.0)]),
    (Stage::Amp, "Crunch", "Chime Breakup", &[("am_ty", 4.0), ("am_gn", 20.0), ("am_ms", 10.0)]),
    (Stage::Amp, "Crunch", "Crunch", &[("am_ty", 1.0), ("am_gn", 20.0)]),
    (Stage::Amp, "Crunch", "Hot Crunch", &[("am_ty", 1.0), ("am_gn", 30.0)]),
    (Stage::Amp, "High gain", "High Gain", &[("am_ty", 2.0), ("am_gn", 20.0)]),
    (
        Stage::Amp,
        "High gain",
        "High Gain Scooped",
        &[("am_ty", 2.0), ("am_gn", 22.0), ("am_bs", 3.0), ("am_md", -6.0), ("am_tr", 3.0)],
    ),
    (Stage::Amp, "High gain", "Modern Rhythm", &[("am_ty", 5.0), ("am_gn", 20.0)]),
    (Stage::Amp, "High gain", "Modern Lead", &[("am_ty", 5.0), ("am_gn", 28.0), ("am_md", 5.0)]),
    (Stage::Amp, "Bass", "Bass Clean", &[("am_ty", 3.0), ("am_gn", 10.0)]),
    (Stage::Amp, "Bass", "Bass Growl", &[("am_ty", 3.0), ("am_gn", 24.0), ("am_md", 3.0)]),
    (Stage::Cabinet, "Cabinets", "1x12 Combo", &[("cb_ty", 0.0)]),
    (Stage::Cabinet, "Cabinets", "2x12 American", &[("cb_ty", 2.0)]),
    (Stage::Cabinet, "Cabinets", "4x12 British", &[("cb_ty", 1.0)]),
    (Stage::Cabinet, "Cabinets", "8x10 Bass", &[("cb_ty", 3.0)]),
    (Stage::Cabinet, "Microphones", "British Bright", &[("cb_ty", 1.0), ("cb_mc", 0.25)]),
    (Stage::Cabinet, "Microphones", "British Dark", &[("cb_ty", 1.0), ("cb_mc", 0.75)]),
    (
        Stage::Cabinet,
        "Microphones",
        "Two Microphones",
        &[("cb_ty", 1.0), ("cb_mc", 0.3), ("cb_m2", 2.0), ("cb_p2", 0.4), ("cb_bl", 0.45)],
    ),
    (
        Stage::Cabinet,
        "Microphones",
        "Soft Ribbon",
        &[("cb_ty", 1.0), ("cb_mt", 1.0), ("cb_mc", 0.3)],
    ),
    (
        Stage::Cabinet,
        "Microphones",
        "Clear Condenser",
        &[("cb_ty", 2.0), ("cb_mt", 2.0), ("cb_mc", 0.55), ("cb_di", 0.2)],
    ),
    (
        Stage::Cabinet,
        "Microphones",
        "In the Room",
        &[("cb_ty", 0.0), ("cb_mc", 0.4), ("cb_m2", 4.0), ("cb_bl", 0.4)],
    ),
    (Stage::Pitch, "Octaves", "Octave Up", &[("ps_st", 12.0), ("ps_mx", 0.4)]),
    (Stage::Pitch, "Octaves", "Octave Down", &[("ps_st", -12.0), ("ps_mx", 0.4)]),
    (Stage::Pitch, "Octaves", "Touch of Octave", &[("ps_ty", 1.0), ("ps_o1", 0.25)]),
    (Stage::Pitch, "Octaves", "Strong Octave", &[("ps_ty", 1.0), ("ps_o1", 0.75)]),
    (
        Stage::Pitch,
        "Octaves",
        "Two Octaves",
        &[("ps_ty", 1.0), ("ps_o1", 0.5), ("ps_o2", 0.6), ("ps_tn", 500.0)],
    ),
    (
        Stage::Pitch,
        "Octaves",
        "Octave Below Only",
        &[("ps_ty", 1.0), ("ps_o1", 1.0), ("ps_dr", 0.0), ("ps_tn", 1_000.0)],
    ),
    (Stage::Pitch, "Octaves", "Analog Octaver", &[("ps_ty", 2.0)]),
    (
        Stage::Pitch,
        "Harmonies",
        "Harmony in Thirds",
        &[("ps_st", 4.0), ("ps_sc", 1.0), ("ps_mx", 0.45)],
    ),
    (
        Stage::Pitch,
        "Harmonies",
        "Harmony in Sixths",
        &[("ps_st", 9.0), ("ps_sc", 1.0), ("ps_mx", 0.45)],
    ),
    (
        Stage::Pitch,
        "Harmonies",
        "Power Chord",
        &[("ps_st", 7.0), ("ps_s2", 12.0), ("ps_l2", 0.6), ("ps_mx", 0.45)],
    ),
    (
        Stage::Pitch,
        "Harmonies",
        "Three Guitars",
        &[
            ("ps_st", 4.0),
            ("ps_s2", 7.0),
            ("ps_l2", 1.0),
            ("ps_sc", 1.0),
            ("ps_p1", -0.8),
            ("ps_p2", 0.8),
            ("ps_ls", 0.35),
            ("ps_mx", 0.45),
        ],
    ),
    (Stage::Pitch, "Thicker", "Detune", &[("ps_st", 0.0), ("ps_fn", 12.0), ("ps_mx", 0.5)]),
    (
        Stage::Pitch,
        "Thicker",
        "Loose Doubles",
        &[
            ("ps_st", 0.0),
            ("ps_s2", 0.0),
            ("ps_l2", 1.0),
            ("ps_p1", -1.0),
            ("ps_p2", 1.0),
            ("ps_ls", 0.6),
            ("ps_mx", 0.5),
        ],
    ),
    (
        Stage::Pitch,
        "Retune the guitar",
        "Tune Down 1",
        &[("ps_py", 1.0), ("ps_st", -1.0), ("ps_mx", 1.0)],
    ),
    (
        Stage::Pitch,
        "Retune the guitar",
        "Tune Down 2",
        &[("ps_py", 1.0), ("ps_st", -2.0), ("ps_mx", 1.0)],
    ),
    (
        Stage::Pitch,
        "Retune the guitar",
        "Tune Down 2 Live",
        &[("ps_py", 1.0), ("ps_qk", 1.0), ("ps_st", -2.0), ("ps_mx", 1.0)],
    ),
    (
        Stage::Pitch,
        "Retune the guitar",
        "Tune Down 3",
        &[("ps_py", 1.0), ("ps_st", -3.0), ("ps_mx", 1.0)],
    ),
    (
        Stage::Pitch,
        "Retune the guitar",
        "Tune Down 4",
        &[("ps_py", 1.0), ("ps_st", -4.0), ("ps_mx", 1.0)],
    ),
    (
        Stage::Pitch,
        "Retune the guitar",
        "Tune Down 5",
        &[("ps_py", 1.0), ("ps_st", -5.0), ("ps_mx", 1.0)],
    ),
    (
        Stage::Pitch,
        "Retune the guitar",
        "Tune Down 7",
        &[("ps_py", 1.0), ("ps_st", -7.0), ("ps_mx", 1.0)],
    ),
    (
        Stage::Pitch,
        "Retune the guitar",
        "Capo 2",
        &[("ps_py", 1.0), ("ps_st", 2.0), ("ps_mx", 1.0)],
    ),
    (Stage::Modulator, "Chorus", "Light Chorus", &[("ch_dp", 0.25)]),
    (Stage::Modulator, "Chorus", "Slow and Wide", &[("ch_rt", 0.2), ("ch_dp", 0.75)]),
    (Stage::Modulator, "Chorus", "Vintage Chorus", &[("ch_ty", 1.0)]),
    (Stage::Modulator, "Chorus", "String Ensemble", &[("ch_ty", 2.0), ("ch_dp", 0.6)]),
    (Stage::Modulator, "Chorus", "Firm Bass Chorus", &[("ch_dp", 0.6), ("ch_lc", 250.0)]),
    (Stage::Modulator, "Chorus", "Vibrato", &[("ch_rt", 5.0), ("ch_dp", 0.6), ("ch_mx", 1.0)]),
    (
        Stage::Modulator,
        "Flanger",
        "Flanger",
        &[("ch_ty", 3.0), ("ch_rt", 0.2), ("ch_cf", 300.0), ("ch_fb", 0.45)],
    ),
    (
        Stage::Modulator,
        "Flanger",
        "Jet",
        &[("ch_ty", 3.0), ("ch_rt", 0.1), ("ch_dp", 0.9), ("ch_cf", 300.0), ("ch_fb", 0.8)],
    ),
    (
        Stage::Modulator,
        "Flanger",
        "Hollow",
        &[("ch_ty", 3.0), ("ch_rt", 0.15), ("ch_dp", 0.7), ("ch_cf", 300.0), ("ch_fb", -0.7)],
    ),
    (
        Stage::Modulator,
        "Flanger",
        "Tape Flanger",
        &[("ch_ty", 4.0), ("ch_rt", 0.12), ("ch_dp", 1.0)],
    ),
    (
        Stage::Modulator,
        "Flanger",
        "Flanger over 4 Bars",
        &[("ch_ty", 4.0), ("ch_sy", 1.0), ("ch_dv", 10.0), ("ch_dp", 1.0)],
    ),
    (
        Stage::Modulator,
        "Phaser",
        "Classic 4-Stage",
        &[("ch_ty", 5.0), ("ch_rt", 0.5), ("ch_dp", 0.6), ("ch_st", 0.0), ("ch_fb", 0.0)],
    ),
    (
        Stage::Modulator,
        "Phaser",
        "Slow Phaser",
        &[("ch_ty", 5.0), ("ch_rt", 0.27), ("ch_dp", 0.6), ("ch_fb", 0.4)],
    ),
    (
        Stage::Modulator,
        "Phaser",
        "Fast Phaser",
        &[("ch_ty", 5.0), ("ch_rt", 3.9), ("ch_dp", 0.6), ("ch_fb", 0.4)],
    ),
    (
        Stage::Modulator,
        "Phaser",
        "Deep Phaser",
        &[("ch_ty", 5.0), ("ch_rt", 0.15), ("ch_dp", 0.9), ("ch_fb", 0.7)],
    ),
    (
        Stage::Modulator,
        "Phaser",
        "12-Stage Swirl",
        &[("ch_ty", 5.0), ("ch_rt", 0.2), ("ch_dp", 0.7), ("ch_st", 3.0), ("ch_fb", 0.5)],
    ),
    (
        Stage::Modulator,
        "Vibe and rotary",
        "Slow Vibe",
        &[("ch_ty", 6.0), ("ch_rt", 1.2), ("ch_dp", 0.6)],
    ),
    (
        Stage::Modulator,
        "Vibe and rotary",
        "Slow Rotary",
        &[("ch_ty", 7.0), ("ch_dp", 0.7), ("ch_mx", 1.0)],
    ),
    (
        Stage::Modulator,
        "Vibe and rotary",
        "Fast Rotary",
        &[("ch_ty", 7.0), ("ch_fs", 1.0), ("ch_dp", 0.7), ("ch_mx", 1.0)],
    ),
    (
        Stage::Modulator,
        "Vibe and rotary",
        "Growling Rotary",
        &[
            ("ch_ty", 7.0),
            ("ch_fs", 1.0),
            ("ch_dp", 0.8),
            ("ch_dr", 18.0),
            ("ch_ds", 0.3),
            ("ch_mx", 1.0),
        ],
    ),
    (Stage::Tremolo, "Tremolo", "Gentle", &[("tr_rt", 4.0), ("tr_dp", 0.4)]),
    (Stage::Tremolo, "Tremolo", "Deep and Slow", &[("tr_rt", 2.5), ("tr_dp", 0.75)]),
    (Stage::Tremolo, "Tremolo", "Fast", &[("tr_rt", 8.0)]),
    (Stage::Tremolo, "Tremolo", "Optical", &[("tr_ty", 2.0), ("tr_rt", 4.5), ("tr_dp", 0.7)]),
    (Stage::Tremolo, "Tremolo", "Harmonic", &[("tr_ty", 1.0), ("tr_rt", 4.0), ("tr_dp", 0.8)]),
    (Stage::Tremolo, "Tremolo", "Auto-Pan", &[("tr_rt", 0.7), ("tr_dp", 0.8), ("tr_pn", 1.0)]),
    (
        Stage::Tremolo,
        "Chopped in time",
        "Chopped Eighths",
        &[("tr_sy", 1.0), ("tr_dp", 1.0), ("tr_sh", 0.9)],
    ),
    (
        Stage::Tremolo,
        "Chopped in time",
        "Trance Gate",
        &[("tr_ty", 3.0), ("tr_sy", 1.0), ("tr_dp", 1.0), ("tr_dv", 2.0)],
    ),
    (
        Stage::Tremolo,
        "Chopped in time",
        "Gate Gallop",
        &[
            ("tr_ty", 3.0),
            ("tr_sy", 1.0),
            ("tr_dp", 1.0),
            ("tr_dv", 2.0),
            ("tr_pt", 4.0),
            ("tr_ln", 0.6),
        ],
    ),
    (
        Stage::Tremolo,
        "Chopped in time",
        "Gate Offbeats",
        &[("tr_ty", 3.0), ("tr_sy", 1.0), ("tr_dp", 1.0), ("tr_dv", 2.0), ("tr_pt", 2.0)],
    ),
    (
        Stage::Tremolo,
        "Chopped in time",
        "Gate Build-Up",
        &[("tr_ty", 3.0), ("tr_sy", 1.0), ("tr_dp", 1.0), ("tr_dv", 2.0), ("tr_pt", 7.0)],
    ),
    (
        Stage::Tremolo,
        "Pump",
        "Pump",
        &[("tr_ty", 4.0), ("tr_sy", 1.0), ("tr_sh", 0.5), ("tr_dv", 8.0), ("tr_dp", 0.75)],
    ),
    (
        Stage::Tremolo,
        "Pump",
        "Hard Sidechain",
        &[
            ("tr_ty", 4.0),
            ("tr_sy", 1.0),
            ("tr_sh", 0.5),
            ("tr_dv", 8.0),
            ("tr_dp", 1.0),
            ("tr_re", 0.5),
        ],
    ),
    (
        Stage::Tremolo,
        "Pump",
        "Kick Pump",
        &[("tr_ty", 4.0), ("tr_st", 2.0), ("tr_rt", 2.5), ("tr_dp", 0.8), ("tr_re", 0.8)],
    ),
];

/// What a built-in preset of an effect is listed under. Nothing for effects with only a few.
pub fn heading(stage: Stage, name: &str) -> &'static str {
    let mut presets = EFFECT_PRESETS.iter();
    presets
        .find(|(of, _, known, _)| *of == stage && *known == name)
        .map_or("", |(_, group, ..)| group)
}

#[cfg(test)]
mod tests {
    use nice_plug::prelude::*;

    use super::*;
    use crate::modulation::Assignment;
    use crate::params::{SuiteParams, stage_prefix};

    #[test]
    fn presets_only_use_known_settings_within_their_range() {
        let params = SuiteParams::default();
        let map = params.param_map();
        let whole = PRESETS.iter().map(|preset| (preset.name, preset.values));
        let single = EFFECT_PRESETS.iter().map(|(stage, _, name, values)| {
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
/// `MERCY_AUDIO` lists 16- or 24-bit mono or stereo WAV files, separated by `;`:
/// `MERCY_AUDIO='a.wav;b.wav' cargo test --release preset_report -- --ignored --nocapture`
#[cfg(test)]
pub(crate) mod report {
    use std::time::Instant;

    use super::*;
    use crate::dsp::chain::Chain;
    use crate::library::Sound;
    use crate::params::{SuiteParams, stage_name, stage_prefix};
    use crate::wav::tests as wav;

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

    /// A setting of a single effect, with nothing else on.
    fn alone((stage, _, name, values): &(Stage, &str, &str, Values)) -> Sound {
        let mut lines = vec![(format!("{}on", stage_prefix(*stage)), 1.0)];
        for other in [Stage::Delay, Stage::Reverb].into_iter().filter(|other| other != stage) {
            lines.push((format!("{}on", stage_prefix(other)), 0.0));
        }
        lines.extend(values.iter().map(|(id, value)| ((*id).to_owned(), *value)));
        let text: String = lines.iter().map(|(id, value)| format!("{id} {value}\n")).collect();
        Sound::parse(format!("{} {name}", stage_name(*stage)), &text)
    }

    /// The sounds whose names have one of the `;`-separated parts, all of them for none, and those in
    /// files that end in `.txt`, written like saved sounds.
    fn wanted_sounds(wanted: &str) -> Vec<Sound> {
        let (files, names): (Vec<&str>, Vec<&str>) =
            wanted.split(';').partition(|part| part.ends_with(".txt"));
        // Every setting of every effect would take far longer than the whole sounds.
        let single = EFFECT_PRESETS.iter().filter(|_| !wanted.is_empty()).map(alone);
        let own = PRESETS.iter().map(Sound::from).chain(single);
        let own = own.filter(|sound| names.iter().any(|part| sound.name.contains(part)));
        let read = |path: &&str| {
            let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
            let name = std::path::Path::new(path).file_stem().unwrap().to_str().unwrap();
            Sound::parse(name.to_owned(), &text)
        };
        own.chain(files.iter().map(read)).collect()
    }

    fn set(params: &SuiteParams, sound: &Sound) {
        for (param, target) in sound.targets(params, 0).knobs {
            // SAFETY: `params` is alive and nothing else uses it.
            unsafe {
                param._internal_set_normalized_value(target);
            }
        }
        params.set_chain(0, sound.copies(), sound.assignments());
    }

    /// One chain through a whole evening: from sound to sound without a pause, in buffers of any
    /// size, with the looper at work, and quiet again in the end.
    fn play_session(seed: u32, rate: f32, changes: usize) {
        use crate::dsp::looper::Command;
        let mut state = seed;
        let mut random = |below: usize| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as usize % below
        };
        let sounds: Vec<Sound> =
            PRESETS.iter().map(Sound::from).chain(EFFECT_PRESETS.iter().map(alone)).collect();
        let params = SuiteParams::default();
        let mut chain = Chain::new(rate);
        params.attach(chain.publisher(rate));
        let control = params.looper.control.clone();
        chain.attach_looper(control.clone());

        let mut time = 0usize;
        // A pluck every third of a second, up and down two octaves.
        let mut pluck = move || {
            let every = (rate / 3.0) as usize;
            let (index, at) = (time / every, (time % every) as f32 / rate);
            time += 1;
            let hz = 82.4 * ((index * 7 % 25) as f32 / 12.0).exp2();
            0.4 * (at / 0.002).min(1.0)
                * (-5.0 * at).exp()
                * (1..=5)
                    .map(|h| {
                        (std::f32::consts::TAU * (hz * at * h as f32).fract()).sin() / h as f32
                    })
                    .sum::<f32>()
        };
        let mut play = |chain: &mut Chain, samples: usize, loud: bool, size: usize, on: bool| {
            let mut left: Vec<f32> =
                (0..samples).map(|_| if loud { pluck() } else { 0.0 }).collect();
            let mut right = left.clone();
            for (left, right) in left.chunks_mut(size).zip(right.chunks_mut(size)) {
                let mut settings = params.settings(120.0);
                settings.layers[0].on = on;
                chain.process(&settings, left, right, None);
            }
            left.extend(right);
            left
        };
        let mut name = String::new();
        for change in 0..changes {
            let before = std::mem::replace(&mut name, sounds[random(sounds.len())].name.clone());
            let sound = sounds.iter().find(|sound| sound.name == name).unwrap();
            chain.change_sound(0);
            set(&params, sound);
            if random(3) == 0 {
                let commands = [Command::Record, Command::Record, Command::Stop, Command::Undo];
                control.send(commands[random(4)]);
            }
            let samples = (rate * [0.005, 0.03, 0.2, 0.7][random(4)]) as usize;
            let size = [1, 17, 64, 480, 2_048][random(5)];
            // Off now and then, for its echoes to ring out alone.
            let on = random(4) > 0;
            let output = play(&mut chain, samples, true, size, on);
            let peak = output.iter().fold(0.0f32, |most, x| most.max(x.abs()));
            assert!(
                output.iter().all(|x| x.is_finite()) && peak < 16.0,
                "{peak} at change {change} of seed {seed}, from {before} to {name}"
            );
        }
        control.send(Command::Clear);
        chain.change_sound(0);
        let quiet = Sound::parse("Quiet".to_owned(), "dl_on 0\nrv_on 0\n");
        set(&params, &quiet);
        play(&mut chain, (26.0 * rate) as usize, false, 512, true);
        let left = play(&mut chain, 4_800, false, 512, true);
        let peak = left.iter().fold(0.0f32, |most, x| most.max(x.abs()));
        assert!(peak < 1e-4, "{peak} is left after seed {seed}, last {name}");
    }

    /// A held chord over two seconds of each of two sounds.
    fn change_over_a_chord(before: &Sound, after: &Sound) -> Vec<f32> {
        let chord = |i: usize| {
            [110.0f32, 164.8, 220.0, 277.2]
                .map(|hz| 0.1 * (std::f32::consts::TAU * (hz * i as f32 / RATE).fract()).sin())
                .iter()
                .sum::<f32>()
        };
        let params = SuiteParams::default();
        let mut chain = Chain::new(RATE);
        params.attach(chain.publisher(RATE));
        let mut output = Vec::new();
        for sound in [before, after] {
            chain.change_sound(0);
            set(&params, sound);
            let start = output.len();
            let mut left: Vec<f32> = (start..start + 2 * RATE as usize).map(chord).collect();
            let mut right = left.clone();
            for (left, right) in left.chunks_mut(256).zip(right.chunks_mut(256)) {
                chain.process(&params.settings(120.0), left, right, None);
            }
            output.extend(left);
        }
        output
    }

    /// The most the sound bends from one sample to the next, which a click does far more.
    fn roughest(sound: &[f32]) -> f32 {
        let bends = sound.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs());
        bends.fold(1e-4, f32::max)
    }

    #[test]
    fn effects_leave_with_a_sound_without_a_click() {
        // From a rotary speaker, a pitch, a cabinet and a delay to sounds that set them differently.
        for (before, after) in [
            ("Soaring Lead", "Robot Voice"),
            ("Organ", "Freeze Pad"),
            ("Funk Clean", "Shimmer Hall"),
            ("Octave Fuzz", "American Clean"),
            ("Dotted Echoes", "Freeze Pad"),
        ] {
            let find = |name: &str| {
                Sound::from(PRESETS.iter().find(|preset| preset.name == name).unwrap())
            };
            let output = change_over_a_chord(&find(before), &find(after));
            let second = RATE as usize;
            let usual = roughest(&output[second..2 * second]);
            let change = roughest(&output[2 * second - 64..2 * second + second / 10]);
            assert!(
                change < 1.5 * usual + 0.004,
                "{change} from {before} to {after}, {usual} before"
            );
        }
    }

    /// How far a change of sound stands out: its loudest moment against those of the sound before
    /// and after, and its roughest, over a held chord. The worst changes first.
    #[test]
    #[ignore = "prints numbers"]
    fn change_report() {
        let sounds: Vec<Sound> = PRESETS.iter().map(Sound::from).collect();
        let half = RATE as usize;
        let mut found = Vec::new();
        for step in [1, 7, 23] {
            for from in 0..sounds.len() {
                let (before, after) = (&sounds[from], &sounds[(from + step) % sounds.len()]);
                let output = change_over_a_chord(before, after);
                let peak = |range: std::ops::Range<usize>| {
                    output[range].iter().fold(1e-3f32, |most, x| most.max(x.abs()))
                };
                let rough = |range: std::ops::Range<usize>| roughest(&output[range]);
                let (old, change, new) =
                    (half..2 * half, 2 * half - 64..2 * half + half / 4, 3 * half..4 * half);
                let louder = peak(change.clone()) / peak(old.clone()).max(peak(new.clone()));
                let rougher = rough(change) / rough(old).max(rough(new));
                found.push((db(louder * louder), db(rougher * rougher), &before.name, &after.name));
            }
        }
        for (what, by) in [("louder", 0), ("rougher", 1)] {
            found.sort_by(|a, b| [b.0, b.1][by].total_cmp(&[a.0, a.1][by]));
            println!("{what}:");
            for (louder, rougher, before, after) in &found[..14] {
                println!(
                    "  {louder:>5.1} dB louder {rougher:>5.1} dB rougher: {before} -> {after}"
                );
            }
            let over = found.iter().filter(|x| [x.0, x.1][by] > 6.0).count();
            println!("  {over} of {} by more than 6 dB", found.len());
        }
    }

    #[test]
    fn a_long_session_never_breaks() {
        std::thread::scope(|threads| {
            for (seed, rate) in [(1, 48_000.0), (2, 44_100.0), (3, 96_000.0)] {
                threads.spawn(move || play_session(seed, rate, 60));
            }
        });
    }

    #[test]
    #[ignore = "takes minutes"]
    fn many_long_sessions_never_break() {
        std::thread::scope(|threads| {
            for thread in 0..6u32 {
                threads.spawn(move || {
                    for seed in 0..10 {
                        let rate = [48_000.0, 44_100.0, 96_000.0][seed as usize % 3];
                        play_session(100 * thread + seed + 10, rate, 200);
                    }
                });
            }
        });
    }

    #[test]
    fn sounds_tell_how_late_they_play() {
        let latency = |sound: Option<&Sound>| {
            let params = SuiteParams::default();
            if let Some(sound) = sound {
                set(&params, sound);
            }
            let mut chain = Chain::new(RATE);
            let silence = &mut [0.0; 64];
            chain.process(&params.settings(120.0), silence, &mut [0.0; 64], None);
            chain.latency() as f32 / RATE * 1_000.0
        };
        let least = latency(None);
        let mut late = 0;
        for sound in PRESETS.iter().map(Sound::from).chain(EFFECT_PRESETS.iter().map(alone)) {
            let told = sound.late_ms();
            let real = latency(Some(&sound)) - least;
            // The tape flanger's millisecond isn't worth telling.
            assert!((told as f32 - real).abs() < 1.5, "{}: {told} for {real}", sound.name);
            late += usize::from(told > 0);
        }
        assert!(late > 8, "only {late} play late");
    }

    /// Writes what a project would hold for each built-in sound to the folder `MERCY_SOUNDS`, for
    /// `reaper/make_sounds.py`.
    #[test]
    #[ignore]
    fn export_sounds() {
        use nice_plug::params::Params;
        use nice_plug::params::internals::ParamPtr;

        let folder = std::env::var("MERCY_SOUNDS").expect("MERCY_SOUNDS is a folder");
        for (index, preset) in PRESETS.iter().enumerate() {
            let params = SuiteParams::default();
            set(&params, &Sound::from(preset));
            params.set_sound_name(0, preset.name.to_owned());
            // SAFETY: `params` outlives the pointers.
            let value = |param| unsafe {
                match param {
                    ParamPtr::FloatParam(p) => format!("{{\"f32\":{:?}}}", (*p).value()),
                    ParamPtr::IntParam(p) => format!("{{\"i32\":{}}}", (*p).value()),
                    ParamPtr::BoolParam(p) => format!("{{\"bool\":{}}}", (*p).value()),
                    ParamPtr::EnumParam(p) => match (*p).unmodulated_plain_id() {
                        Some(id) => format!("{{\"string\":{id:?}}}"),
                        None => format!("{{\"i32\":{}}}", param.unmodulated_plain_value() as i32),
                    },
                }
            };
            let mut knobs: Vec<_> = params
                .param_map()
                .into_iter()
                .map(|(id, param, _)| format!("{id:?}:{}", value(param)))
                .collect();
            knobs.sort();
            let fields: Vec<_> = params
                .serialize_fields()
                .into_iter()
                .map(|(key, text)| format!("{key:?}:{text:?}"))
                .collect();
            let state = format!(
                "{{\"version\":\"{}\",\"params\":{{{}}},\"fields\":{{{}}}}}",
                env!("CARGO_PKG_VERSION"),
                knobs.join(","),
                fields.join(",")
            );
            let about =
                format!("{}\n{}\n{}\n{state}", preset.bank.name(), preset.name, preset.about);
            std::fs::write(format!("{folder}/{index:03}.txt"), about).unwrap();
        }
    }

    /// Compares sounds with `MERCY_REFERENCE`, a recording of the first take in `MERCY_AUDIO` through
    /// something else. `MERCY_PRESETS` names the sounds, and `MERCY_RENDER` a folder for a page each
    /// to listen to both.
    #[test]
    #[ignore = "prints numbers"]
    fn reference_report() {
        use crate::reference::{BANDS, Look, compare, delay_between, loudness, page, scale};

        let get = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is missing"));
        let load = |path: &str| {
            let bytes = std::fs::read(path).unwrap_or_else(|error| panic!("{path}: {error}"));
            let audio = crate::wav::read(&bytes).unwrap();
            let (from, to) = (f64::from(audio.sample_rate), f64::from(RATE));
            let mut frames = audio.frames;
            // A second more, to find it when it comes later.
            frames.truncate(((LONGEST + 1.0) * audio.sample_rate) as usize);
            if from == to { frames } else { crate::dsp::resample::resample_loop(&frames, from, to) }
        };
        let take = get("MERCY_AUDIO");
        let mut dry = load(take.split(';').next().unwrap());
        dry.truncate((LONGEST * RATE) as usize);
        let reference = load(&get("MERCY_REFERENCE"));
        let late = delay_between(&dry, &reference, RATE);
        println!("the reference is {:.1} ms late", late as f32 / RATE * 1_000.0);
        // What is missing at either end is missing in all of them.
        let start = 0.max(-late) as usize;
        let end = dry.len().min((reference.len() as isize - late) as usize);
        let reference =
            &reference[(start as isize + late) as usize..(end as isize + late) as usize];
        let renders = std::env::var_os("MERCY_RENDER").map(std::path::PathBuf::from);
        let (target, other) = (loudness(reference, RATE), Look::new(reference, RATE));
        for preset in wanted_sounds(&get("MERCY_PRESETS")) {
            let params = SuiteParams::default();
            set(&params, &preset);
            let settings = params.settings(120.0);
            let mut chain = Chain::new(RATE);
            params.attach(chain.publisher(RATE));
            // Its delay is played out at the end.
            let padded = dry.iter().copied().chain(std::iter::repeat_n([0.0; 2], RATE as usize));
            let (mut left, mut right): (Vec<f32>, Vec<f32>) = padded.map(|[l, r]| (l, r)).unzip();
            for (left, right) in left.chunks_mut(512).zip(right.chunks_mut(512)) {
                chain.process(&settings, left, right, None);
            }
            let sound = left.into_iter().zip(right).map(|(l, r)| [l, r]);
            let mut sound: Vec<_> = sound.skip(chain.latency() + start).take(end - start).collect();
            let louder = loudness(&sound, RATE) - target;
            scale(&mut sound, -louder);
            let look = Look::new(&sound, RATE);
            let found = compare([&look, &other], &dry[start..end], RATE);
            println!("\n{}, against the reference, moved by {:.1} dB:", preset.name, -louder);
            println!("  {:>6} {:>6} {:>6}", "Hz", "tone", "moves");
            for (index, hz) in BANDS.iter().enumerate() {
                println!("  {hz:>6} {:>6.1} {:>6.1}", found.tone[index], found.movement[index]);
            }
            for (what, [own, its]) in [
                ("loud to soft", found.ranges),
                ("peaks over average", [look.crest, other.crest]),
                ("noise in pauses", found.noise),
                ("sides against middle", [look.width, other.width]),
            ] {
                println!("  {what}: {own:.1} dB, reference {its:.1} dB");
            }
            if let Some(folder) = &renders {
                let page = page([&preset.name, "Reference"], [&sound, reference], RATE);
                std::fs::write(folder.join(format!("{}.html", preset.name)), page).unwrap();
            }
        }
    }

    #[test]
    #[ignore]
    fn preset_report() {
        let paths = std::env::var("MERCY_AUDIO").expect("MERCY_AUDIO lists WAV files");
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
        let renders = std::env::var_os("MERCY_RENDER").map(std::path::PathBuf::from);
        for preset in wanted_sounds(&std::env::var("MERCY_PRESETS").unwrap_or_default()) {
            let params = SuiteParams::default();
            set(&params, &preset);
            let settings = params.settings(120.0);
            let (mut loud, mut quiet, mut peak, mut overs, mut extra, mut seconds, mut busy) =
                (0.0, 0.0, 0.0f32, 0, 0isize, 0.0, 0.0);
            for (take, input) in &takes {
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
                if let Some(folder) = &renders {
                    let path = folder.join(format!("{} - {take}", preset.name));
                    let sides = [&left[latency..], &right[latency..]];
                    std::fs::write(path, wav::stereo(RATE as u32, sides)).unwrap();
                }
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
