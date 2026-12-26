use crate::dsp::Stage;

/// Groups of presets by what they are for, each its own list in the menu.
#[derive(Clone, Copy, PartialEq)]
pub enum Bank {
    Clean,
    Acoustic,
    Crunch,
    HighGain,
    Leads,
    Ambient,
    Instruments,
    Synths,
    Tunings,
    Rhythm,
    Touch,
    Voice,
}

impl Bank {
    pub const ALL: [Bank; 12] = [
        Bank::Clean,
        Bank::Acoustic,
        Bank::Crunch,
        Bank::HighGain,
        Bank::Leads,
        Bank::Ambient,
        Bank::Instruments,
        Bank::Synths,
        Bank::Tunings,
        Bank::Rhythm,
        Bank::Touch,
        Bank::Voice,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Bank::Clean => "Clean",
            Bank::Acoustic => "Acoustic",
            Bank::Crunch => "Crunch",
            Bank::HighGain => "High Gain",
            Bank::Leads => "Leads",
            Bank::Ambient => "Ambient",
            Bank::Instruments => "Instruments",
            Bank::Synths => "Synths",
            Bank::Tunings => "Bass & Tunings",
            Bank::Rhythm => "Rhythm",
            Bank::Touch => "Follows Your Playing",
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
            ("cb_on", 1.0),
            ("cb_ty", 2.0),
            ("dl_on", 0.0),
            ("rv_sz", 0.4),
            ("rv_dc", 1.8),
            ("rv_mx", 0.2),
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
        name: "Country Clean",
        about: "Squashed and bright, with a slap echo.",
        bank: Bank::Clean,
        values: &[
            ("ly_lv", 8.5),
            ("cp_on", 1.0),
            ("cp_th", -26.0),
            ("cp_ra", 5.0),
            ("cp_mk", 4.0),
            ("cp_at", 4.0),
            ("am_on", 1.0),
            ("am_ty", 0.0),
            ("am_gn", 10.0),
            ("am_bs", -2.0),
            ("am_tr", 4.0),
            ("am_ms", 6.0),
            ("cb_on", 1.0),
            ("cb_ty", 2.0),
            ("dl_sy", 0.0),
            ("dl_ms", 115.0),
            ("dl_fb", 0.1),
            ("dl_mx", 0.18),
            ("rv_ty", 2.0),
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
            ("ly_lv", 9.5),
            ("cp_on", 1.0),
            ("cp_th", -28.0),
            ("cp_ra", 4.0),
            ("cp_mk", 4.0),
            ("cp_at", 5.0),
            ("am_on", 1.0),
            ("am_ty", 0.0),
            ("am_gn", 12.0),
            ("am_bs", -3.0),
            ("am_tr", 4.0),
            ("am_ms", 6.0),
            ("cb_on", 1.0),
            ("cb_ty", 0.0),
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
        name: "Chiming Clean",
        about: "Bright and ringing, and rounds off when you dig in.",
        bank: Bank::Clean,
        values: &[
            ("ly_lv", 0.0),
            ("cp_on", 1.0),
            ("cp_ty", 1.0),
            ("cp_th", -30.0),
            ("cp_ra", 3.0),
            ("cp_at", 20.0),
            ("cp_am", 1.0),
            ("am_on", 1.0),
            ("am_ty", 4.0),
            ("am_gn", 13.0),
            ("am_br", 0.4),
            ("am_ms", 8.0),
            ("cb_on", 1.0),
            ("cb_ty", 0.0),
            ("dl_on", 0.0),
            ("rv_ty", 1.0),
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
        name: "12-String",
        about: "Two strings for each, wide and shimmering.",
        bank: Bank::Acoustic,
        values: &[
            ("ly_lv", 1.5),
            ("ac_on", 1.0),
            ("ac_ty", 1.0),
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
        name: "Pushed Clean",
        about: "A loud clean amp with a pedal in front.",
        bank: Bank::Crunch,
        values: &[
            ("ly_lv", 0.5),
            ("dr_on", 1.0),
            ("dr_ty", 3.0),
            ("dr_dr", 8.0),
            ("dr_tn", 4_500.0),
            ("dr_lv", 5.0),
            ("am_on", 1.0),
            ("am_ty", 0.0),
            ("am_gn", 20.0),
            ("am_bs", 1.0),
            ("am_md", 2.0),
            ("am_ms", 12.0),
            ("cb_on", 1.0),
            ("cb_ty", 2.0),
            ("dl_on", 0.0),
            ("rv_ty", 2.0),
            ("rv_sz", 0.3),
            ("rv_dc", 1.0),
            ("rv_mx", 0.16),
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
        name: "Scooped Metal",
        about: "Hollow mids and a sharp edge, for fast riffs.",
        bank: Bank::HighGain,
        values: &[
            ("ly_lv", -3.5),
            ("gt_on", 1.0),
            ("gt_th", -48.0),
            ("gt_cl", 6.0),
            ("dr_on", 1.0),
            ("dr_ty", 3.0),
            ("dr_dr", 5.0),
            ("dr_tn", 4_500.0),
            ("dr_lv", 5.0),
            ("am_on", 1.0),
            ("am_ty", 2.0),
            ("am_gn", 24.0),
            ("am_bs", 3.0),
            ("am_md", -5.0),
            ("am_tr", 4.0),
            ("am_ms", 6.0),
            ("cb_on", 1.0),
            ("cb_ty", 1.0),
            ("dl_on", 0.0),
            ("rv_ty", 0.0),
            ("rv_sz", 0.3),
            ("rv_dc", 1.0),
            ("rv_mx", 0.04),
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
        name: "Grunge Wall",
        about: "A pedal into a loud amp, thick and rough.",
        bank: Bank::HighGain,
        values: &[
            ("ly_lv", -2.5),
            ("gt_on", 1.0),
            ("gt_th", -55.0),
            ("gt_cl", 6.0),
            ("dr_on", 1.0),
            ("dr_ty", 1.0),
            ("dr_dr", 24.0),
            ("dr_tn", 3_800.0),
            ("am_on", 1.0),
            ("am_ty", 1.0),
            ("am_gn", 14.0),
            ("am_bs", 2.0),
            ("am_ms", 12.0),
            ("cb_on", 1.0),
            ("cb_ty", 1.0),
            ("dl_on", 0.0),
            ("rv_ty", 0.0),
            ("rv_sz", 0.3),
            ("rv_dc", 1.0),
            ("rv_mx", 0.08),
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
            ("cb_on", 1.0),
            ("cb_ty", 0.0),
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
            ("ly_lv", -2.0),
            ("cp_on", 1.0),
            ("cp_th", -22.0),
            ("cp_ra", 2.5),
            ("cp_mk", 1.0),
            ("cp_at", 10.0),
            ("dr_on", 1.0),
            ("dr_ty", 5.0),
            ("dr_dr", 20.0),
            ("dr_tn", 3_200.0),
            ("dr_md", 3.0),
            ("am_on", 1.0),
            ("am_ty", 0.0),
            ("am_gn", 12.0),
            ("am_md", 2.0),
            ("am_ms", 6.0),
            ("cb_on", 1.0),
            ("cb_ty", 1.0),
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
        name: "Vintage Fuzz",
        about: "Fuzz into a loud amp, with a slow swirl.",
        bank: Bank::Leads,
        values: &[
            ("ly_lv", -4.0),
            ("dr_on", 1.0),
            ("dr_ty", 2.0),
            ("dr_dr", 20.0),
            ("dr_tn", 3_500.0),
            ("am_on", 1.0),
            ("am_ty", 1.0),
            ("am_gn", 14.0),
            ("am_md", 2.0),
            ("am_ms", 12.0),
            ("cb_on", 1.0),
            ("cb_ty", 1.0),
            ("ch_on", 1.0),
            ("ch_ty", 5.0),
            ("ch_rt", 1.1),
            ("ch_mx", 0.32),
            ("ch_fb", 0.1),
            ("dl_on", 0.0),
            ("rv_ty", 0.0),
            ("rv_sz", 0.3),
            ("rv_dc", 1.0),
            ("rv_mx", 0.12),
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
        name: "Feedback Lead",
        about: "Held notes bloom into feedback.",
        bank: Bank::Leads,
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
            ("ly_lv", -4.0),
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
        name: "Dotted Echoes",
        about: "Rhythmic echoes that fill in between the notes.",
        bank: Bank::Ambient,
        values: &[
            ("ly_lv", 5.5),
            ("cp_on", 1.0),
            ("cp_th", -22.0),
            ("cp_ra", 2.5),
            ("cp_mk", 2.0),
            ("cp_at", 10.0),
            ("am_on", 1.0),
            ("am_ty", 0.0),
            ("am_gn", 17.0),
            ("am_bs", -2.0),
            ("am_tr", 3.0),
            ("am_ms", 6.0),
            ("cb_on", 1.0),
            ("cb_ty", 0.0),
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
            ("rv_dm", 0.3),
            ("rv_sh", 0.8),
            ("rv_mx", 0.4),
        ],
    },
    Preset {
        name: "Blooming Hall",
        about: "A hall that waits until you stop playing.",
        bank: Bank::Ambient,
        values: &[
            ("ly_lv", 2.5),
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
        name: "Chiming Echoes",
        about: "Ringing chords into tape echoes that step back while you play.",
        bank: Bank::Ambient,
        values: &[
            ("ly_lv", 2.8),
            ("cp_on", 1.0),
            ("cp_ty", 1.0),
            ("cp_th", -30.0),
            ("cp_ra", 3.0),
            ("cp_at", 20.0),
            ("cp_am", 1.0),
            ("am_on", 1.0),
            ("am_ty", 4.0),
            ("am_gn", 10.0),
            ("am_br", 0.5),
            ("am_ms", 6.0),
            ("cb_on", 1.0),
            ("cb_ty", 0.0),
            ("dl_ty", 1.0),
            ("dl_dv", 7.0),
            ("dl_fb", 0.45),
            ("dl_mx", 0.35),
            ("dl_md", 0.4),
            ("dl_dk", 0.4),
            ("rv_sz", 0.85),
            ("rv_dc", 5.0),
            ("rv_mx", 0.4),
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
        name: "Endless Rise",
        about: "A slow spiral that keeps climbing behind held chords.",
        bank: Bank::Ambient,
        values: &[
            ("ly_lv", 3.0),
            ("rm_on", 1.0),
            ("rm_md", 1.0),
            ("rm_fq", 1.0),
            ("rm_fb", 0.75),
            ("rm_mx", 0.5),
            ("dl_fb", 0.45),
            ("dl_mx", 0.25),
            ("rv_sz", 0.9),
            ("rv_dc", 6.0),
            ("rv_mx", 0.4),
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
        name: "Bowed Guitar",
        about: "The pick disappears and notes swell in.",
        bank: Bank::Instruments,
        values: &[
            ("ly_lv", 12.0),
            ("eq_on", 1.0),
            ("eq_lc", 190.0),
            ("eq_hc", 7_500.0),
            ("eq_lo", -3.0),
            ("eq_md", 4.0),
            ("eq_mf", 2_500.0),
            ("cp_on", 1.0),
            ("cp_th", -30.0),
            ("cp_ra", 4.0),
            ("cp_mk", 6.0),
            ("dr_on", 1.0),
            ("dr_ty", 8.0),
            ("dr_dr", 14.0),
            ("dr_tn", 7_000.0),
            ("dr_lv", 4.0),
            ("dr_mx", 0.5),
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
        name: "Violin",
        about: "Single notes. Brighter when played harder.",
        bank: Bank::Instruments,
        values: &[
            ("ly_lv", -0.4),
            ("su_on", 1.0),
            ("su_su", 0.8),
            ("cp_on", 1.0),
            ("cp_th", -40.0),
            ("cp_ra", 5.0),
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
            ("sv_bd", 1.0),
            ("sv_dy", 0.6),
            ("dl_on", 0.0),
            ("rv_pd", 25.0),
            ("rv_sz", 0.7),
            ("rv_dc", 2.5),
            ("rv_mx", 0.28),
        ],
    },
    Preset {
        name: "Cello",
        about: "Single notes, an octave down.",
        bank: Bank::Instruments,
        values: &[
            ("ly_lv", 3.5),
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
            ("wh_on", 1.0),
            ("wh_ty", 2.0),
            ("wh_st", 1.0),
            ("wh_ev", 1.0),
            ("wh_at", 2.0),
            ("wh_re", 150.0),
            ("wh_lo", 2_000.0),
            ("wh_hi", 6_060.0),
            ("wh_rs", 0.7),
            // Behind the synth voice.
            ("wh_pl", 13.0),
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
        name: "String Section",
        about: "Single notes, slow to start.",
        bank: Bank::Instruments,
        values: &[
            ("ly_lv", 4.0),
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
            ("wh_on", 1.0),
            ("wh_ty", 2.0),
            ("wh_st", 1.0),
            ("wh_ev", 1.0),
            ("wh_at", 2.0),
            ("wh_re", 150.0),
            ("wh_lo", 2_800.0),
            ("wh_hi", 7_390.0),
            ("wh_rs", 0.6),
            // Behind the synth voice.
            ("wh_pl", 13.0),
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
        name: "Organ",
        about: "Chords too, through a rotating speaker.",
        bank: Bank::Instruments,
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
        name: "Flute",
        about: "Single notes, an octave up.",
        bank: Bank::Instruments,
        values: &[
            ("ly_lv", 0.5),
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
        name: "Brass Section",
        about: "Single notes. Brighter when played harder.",
        bank: Bank::Instruments,
        values: &[
            ("su_on", 1.0),
            ("su_su", 0.8),
            ("ly_lv", -1.0),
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
            ("wh_on", 1.0),
            ("wh_ty", 2.0),
            ("wh_st", 1.0),
            ("wh_ev", 1.0),
            ("wh_at", 2.0),
            ("wh_re", 150.0),
            ("wh_lo", 800.0),
            ("wh_hi", 8_440.0),
            ("wh_rs", 1.0),
            ("wh_dr", 6.0),
            // Behind the synth voice.
            ("wh_pl", 13.0),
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
        name: "Synth Lead",
        about: "Single notes, with echo.",
        bank: Bank::Synths,
        values: &[
            ("ly_lv", -1.0),
            ("cp_on", 1.0),
            ("cp_th", -34.0),
            ("cp_ra", 6.0),
            ("cp_mk", 10.0),
            ("sv_on", 1.0),
            ("sv_dt", 12.0),
            ("sv_gl", 45.0),
            ("sv_vb", 6.0),
            ("sv_re", 150.0),
            ("wh_on", 1.0),
            ("wh_ty", 2.0),
            ("wh_st", 1.0),
            ("wh_ev", 1.0),
            ("wh_at", 2.0),
            ("wh_re", 150.0),
            ("wh_lo", 1_100.0),
            ("wh_hi", 5_810.0),
            ("wh_rs", 3.0),
            ("wh_dr", 6.0),
            // Behind the synth voice.
            ("wh_pl", 13.0),
            ("dl_pp", 1.0),
            ("dl_fb", 0.35),
            ("dl_mx", 0.25),
            ("rv_mx", 0.2),
        ],
    },
    Preset {
        name: "Synth Bass",
        about: "Single notes, an octave down.",
        bank: Bank::Synths,
        values: &[
            ("ly_lv", -8.0),
            ("sv_on", 1.0),
            ("sv_oc", -1.0),
            ("sv_sb", 0.6),
            ("sv_at", 2.0),
            ("sv_re", 80.0),
            ("sv_gl", 8.0),
            ("wh_on", 1.0),
            ("wh_ty", 2.0),
            ("wh_st", 1.0),
            ("wh_ev", 1.0),
            ("wh_at", 2.0),
            ("wh_re", 150.0),
            ("wh_lo", 300.0),
            ("wh_hi", 3_170.0),
            ("wh_rs", 2.5),
            ("wh_dr", 8.0),
            // Behind the synth voice.
            ("wh_pl", 13.0),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        name: "Synth Pluck",
        about: "Single notes, short and bright.",
        bank: Bank::Synths,
        values: &[
            ("ly_lv", 6.0),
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
            ("wh_on", 1.0),
            ("wh_ty", 2.0),
            ("wh_st", 1.0),
            ("wh_ev", 1.0),
            ("wh_at", 2.0),
            ("wh_re", 150.0),
            ("wh_lo", 350.0),
            ("wh_hi", 4_240.0),
            ("wh_rs", 2.0),
            // Behind the synth voice.
            ("wh_pl", 13.0),
            ("dl_pp", 1.0),
            ("dl_fb", 0.4),
            ("dl_mx", 0.3),
            ("rv_mx", 0.22),
        ],
    },
    Preset {
        name: "Warm Pad",
        about: "Single notes that fade in and overlap.",
        bank: Bank::Synths,
        values: &[
            ("ly_lv", 5.0),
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
            ("wh_on", 1.0),
            ("wh_ty", 2.0),
            ("wh_st", 1.0),
            ("wh_ev", 1.0),
            ("wh_at", 2.0),
            ("wh_re", 150.0),
            ("wh_lo", 1_200.0),
            ("wh_hi", 2_090.0),
            ("wh_rs", 0.8),
            // Behind the synth voice.
            ("wh_pl", 13.0),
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
    Preset {
        name: "Talking Guitar",
        about: "Needs a voice on the sidechain input.",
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
        name: "Bass Amp",
        about: "For a real bass.",
        bank: Bank::Tunings,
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
        name: "Guitar to Bass",
        about: "Makes a guitar a bass. Single notes.",
        bank: Bank::Tunings,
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
        name: "Half Step Down",
        about: "Every string down 1 semitone.",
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
        about: "Every string down 2, or drop C from drop D.",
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
        name: "Whole Step Down Live",
        about: "Every string down 2, with hardly any delay.",
        bank: Bank::Tunings,
        values: &[
            ("ps_on", 1.0),
            ("ps_py", 1.0),
            ("ps_qk", 1.0),
            ("ps_st", -2.0),
            ("ps_mx", 1.0),
            ("dl_on", 0.0),
            ("rv_on", 0.0),
        ],
    },
    Preset {
        name: "Drop B (from Drop D)",
        about: "Every string down 3.",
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
        name: "C Standard",
        about: "Every string down 4.",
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
        about: "Every string down 5, or drop A from drop D.",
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
        about: "Every string down 7.",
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
        name: "Trance Gate",
        about: "Held chords chopped in time with the song.",
        bank: Bank::Rhythm,
        values: &[
            ("ly_lv", 5.0),
            ("tr_on", 1.0),
            ("tr_ty", 3.0),
            ("tr_sy", 1.0),
            ("tr_dv", 2.0),
            ("tr_dp", 1.0),
            ("tr_ln", 0.6),
            ("dl_pp", 1.0),
            ("dl_fb", 0.35),
            ("dl_mx", 0.25),
            ("rv_sz", 0.7),
            ("rv_dc", 3.0),
            ("rv_mx", 0.3),
        ],
    },
    Preset {
        name: "Chopped Chords",
        about: "Hold a chord. The rhythm starts with your pick and breathes in level.",
        bank: Bank::Rhythm,
        values: &[
            ("ly_lv", 0.0),
            ("am_on", 1.0),
            ("am_ty", 1.0),
            ("am_gn", 18.0),
            ("cb_on", 1.0),
            ("cb_ty", 1.0),
            ("tr_on", 1.0),
            ("tr_ty", 3.0),
            ("tr_st", 1.0),
            ("tr_sy", 1.0),
            ("tr_dv", 2.0),
            ("tr_dp", 1.0),
            ("tr_ln", 0.7),
            ("tr_sm", 8.0),
            ("tr_pt", 8.0),
            ("tr_s_2", 0.35),
            ("tr_s_3", 0.7),
            ("tr_s_4", 0.0),
            ("tr_s_6", 0.35),
            ("tr_s_8", 0.7),
            ("tr_s_9", 0.0),
            ("tr_s_11", 0.35),
            ("tr_s_12", 0.7),
            ("tr_s_14", 0.35),
            ("tr_s_15", 0.0),
            ("dl_mx", 0.18),
            ("rv_mx", 0.2),
        ],
    },
    Preset {
        name: "Pumping Pad",
        about: "Ducks on every beat, as if under a kick drum.",
        bank: Bank::Rhythm,
        values: &[
            ("ly_lv", 3.5),
            ("tr_on", 1.0),
            ("tr_ty", 4.0),
            ("tr_sy", 1.0),
            ("tr_dv", 8.0),
            ("tr_dp", 0.8),
            ("tr_sh", 0.5),
            // After the reverb, so its tail ducks too.
            ("tr_pl", 21.0),
            ("dl_mx", 0.2),
            ("rv_sz", 0.9),
            ("rv_dc", 5.0),
            ("rv_mx", 0.4),
        ],
    },
    Preset {
        name: "Arpeggiator",
        about: "One held note becomes a pattern.",
        bank: Bank::Rhythm,
        values: &[
            ("ly_lv", 5.0),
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
        name: "Squelch Funk",
        about: "A synthesizer's filter that snaps open with every pick.",
        bank: Bank::Touch,
        values: &[
            ("ly_lv", -0.5),
            ("cp_on", 1.0),
            ("cp_ty", 2.0),
            ("cp_th", -32.0),
            ("cp_ra", 6.0),
            ("cp_at", 4.0),
            ("cp_re", 90.0),
            ("cp_am", 1.0),
            ("wh_on", 1.0),
            ("wh_ty", 4.0),
            ("wh_ev", 1.0),
            ("wh_sn", 0.6),
            ("wh_lo", 200.0),
            ("wh_hi", 3000.0),
            ("wh_rs", 6.0),
            ("wh_dr", 8.0),
            ("wh_re", 160.0),
            ("dl_on", 0.0),
            ("rv_mx", 0.12),
        ],
    },
    Preset {
        name: "Dig In",
        about: "Harder picking brings more drive.",
        bank: Bank::Touch,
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
        name: "Accent Drive",
        about: "Drive only on the hardest notes.",
        bank: Bank::Touch,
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
        name: "Ducking Echoes",
        about: "Echoes step back while you play.",
        bank: Bank::Touch,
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
        name: "Lead in the Clouds",
        about: "High notes get more echo and reverb.",
        bank: Bank::Touch,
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
        name: "Low String Octave",
        about: "Only low notes get an octave below.",
        bank: Bank::Touch,
        values: &[
            ("dl_on", 0.0),
            ("rv_mx", 0.12),
            ("ta_wh", 4.0),
            ("ta_nh", 49.0),
            ("ps_pl", 4.0),
            ("ps_ty", 2.0),
            ("t1>ps_on", 1.0),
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

/// What each effect's own menu offers: plain settings of that effect alone. The first ones step
/// evenly through its main knob, the rest are the uses people look for by name.
pub const EFFECT_PRESETS: &[(Stage, &str, Values)] = &[
    (Stage::Gate, "Light", &[("gt_th", -60.0)]),
    (Stage::Gate, "Medium", &[("gt_th", -40.0)]),
    (Stage::Gate, "Heavy", &[("gt_th", -20.0)]),
    (
        Stage::Gate,
        "Noise Cleanup",
        &[("gt_th", -60.0), ("gt_ra", 3.0), ("gt_rg", 15.0), ("gt_re", 250.0)],
    ),
    (
        Stage::Gate,
        "Tight Metal",
        &[("gt_th", -42.0), ("gt_ra", 20.0), ("gt_rg", 60.0), ("gt_at", 0.5), ("gt_re", 40.0)],
    ),
    (
        Stage::Gate,
        "Behind an Amp",
        &[("gt_ky", 1.0), ("gt_th", -48.0), ("gt_cl", 8.0), ("gt_ra", 20.0), ("gt_rg", 60.0)],
    ),
    (Stage::Eq, "Low Pass", &[("eq_hc", 2_000.0)]),
    (Stage::Eq, "High Pass", &[("eq_lc", 200.0)]),
    (Stage::Eq, "Band Pass", &[("eq_lc", 350.0), ("eq_hc", 3_000.0)]),
    (Stage::Eq, "Remove Rumble", &[("eq_lc", 80.0)]),
    (Stage::Eq, "Remove Fizz", &[("eq_hc", 7_500.0)]),
    (Stage::Eq, "Telephone", &[("eq_lc", 500.0), ("eq_hc", 2_500.0), ("eq_rs", 1.5)]),
    (Stage::Eq, "Underwater", &[("eq_hc", 400.0), ("eq_rs", 2.0)]),
    (Stage::Eq, "Bass Boost", &[("eq_lo", 7.5)]),
    (Stage::Eq, "Bass Cut", &[("eq_lo", -7.5)]),
    (Stage::Eq, "Mid Boost", &[("eq_md", 7.5)]),
    (Stage::Eq, "Mid Scoop", &[("eq_md", -7.5)]),
    (Stage::Eq, "Treble Boost", &[("eq_hi", 7.5)]),
    (Stage::Eq, "Treble Cut", &[("eq_hi", -7.5)]),
    (Stage::Eq, "Smile", &[("eq_lo", 5.0), ("eq_md", -4.0), ("eq_hi", 5.0)]),
    (Stage::Eq, "Less Mud", &[("eq_md", -5.0), ("eq_mf", 350.0)]),
    (Stage::Eq, "More Bite", &[("eq_md", 5.0), ("eq_mf", 3_000.0)]),
    (
        Stage::Eq,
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
    (Stage::Compressor, "Light", &[("cp_th", -15.0), ("cp_mk", 2.0)]),
    (Stage::Compressor, "Medium", &[("cp_th", -30.0), ("cp_mk", 8.0)]),
    (Stage::Compressor, "Heavy", &[("cp_th", -45.0), ("cp_mk", 18.0)]),
    (
        Stage::Compressor,
        "Funk Squash",
        &[("cp_th", -28.0), ("cp_ra", 6.0), ("cp_at", 3.0), ("cp_re", 80.0), ("cp_mk", 8.0)],
    ),
    (
        Stage::Compressor,
        "Long Sustain",
        &[("cp_th", -36.0), ("cp_ra", 8.0), ("cp_re", 400.0), ("cp_mk", 14.0)],
    ),
    (
        Stage::Compressor,
        "Parallel",
        &[("cp_th", -36.0), ("cp_ra", 10.0), ("cp_mk", 12.0), ("cp_mx", 0.5)],
    ),
    (
        Stage::Compressor,
        "Bass Leveler",
        &[("cp_th", -24.0), ("cp_ra", 4.0), ("cp_at", 20.0), ("cp_re", 150.0), ("cp_mk", 5.0)],
    ),
    (
        Stage::Compressor,
        "Smooth Optical",
        &[("cp_ty", 1.0), ("cp_th", -30.0), ("cp_ra", 4.0), ("cp_at", 20.0), ("cp_am", 1.0)],
    ),
    (
        Stage::Compressor,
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
        "Duck Under Drums",
        &[("cp_ky", 1.0), ("cp_th", -35.0), ("cp_ra", 6.0), ("cp_at", 2.0), ("cp_re", 150.0)],
    ),
    (Stage::Sustainer, "Light", &[("su_su", 0.25)]),
    (Stage::Sustainer, "Medium", &[("su_su", 0.5)]),
    (Stage::Sustainer, "Heavy", &[("su_su", 0.75)]),
    (
        Stage::Sustainer,
        "Feedback",
        &[("su_su", 0.9), ("su_bl", 0.8), ("su_hm", 1.0), ("su_bt", 1.5)],
    ),
    (Stage::Sustainer, "Freeze Only", &[("su_su", 0.0), ("su_fl", 0.7)]),
    (Stage::Wah, "Auto-Wah", &[("wh_ev", 1.0), ("wh_sn", 0.6), ("wh_rs", 5.0)]),
    (Stage::Wah, "Slow Sweep", &[("wh_rt", 0.4)]),
    (Stage::Wah, "Medium Sweep", &[("wh_rt", 1.8)]),
    (Stage::Wah, "Fast Sweep", &[("wh_rt", 4.9)]),
    (
        Stage::Wah,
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
        "Analog Sweep",
        &[("wh_ty", 4.0), ("wh_rt", 0.15), ("wh_lo", 250.0), ("wh_hi", 4_000.0), ("wh_rs", 4.0)],
    ),
    (Stage::Wah, "Fixed Wah", &[("wh_lo", 1_000.0), ("wh_hi", 1_000.0), ("wh_rs", 4.0)]),
    (
        Stage::Wah,
        "Bass Auto-Wah",
        &[("wh_ev", 1.0), ("wh_lo", 150.0), ("wh_hi", 1_200.0), ("wh_rs", 2.5), ("wh_mx", 0.7)],
    ),
    (
        Stage::Wah,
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
    (Stage::Wah, "Pedal by Hand", &[("wh_ty", 1.0), ("wh_mn", 1.0), ("wh_hi", 2_000.0)]),
    (
        Stage::Wah,
        "Reverse Auto-Wah",
        &[("wh_ev", 1.0), ("wh_dn", 1.0), ("wh_sn", 0.6), ("wh_rs", 4.0), ("wh_re", 250.0)],
    ),
    (
        Stage::Wah,
        "Low Pass",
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
        "Band Pass",
        &[("wh_st", 1.0), ("wh_mn", 1.0), ("wh_lo", 200.0), ("wh_hi", 3_200.0), ("wh_rs", 2.0)],
    ),
    (
        Stage::Wah,
        "High Pass",
        &[
            ("wh_ty", 3.0),
            ("wh_st", 1.0),
            ("wh_mn", 1.0),
            ("wh_lo", 200.0),
            ("wh_hi", 3_200.0),
            ("wh_rs", 2.0),
        ],
    ),
    (
        Stage::Wah,
        "Low-Pass Auto-Wah",
        &[
            ("wh_ty", 2.0),
            ("wh_ev", 1.0),
            ("wh_at", 2.0),
            ("wh_re", 150.0),
            ("wh_lo", 250.0),
            ("wh_hi", 2_600.0),
            ("wh_rs", 5.0),
        ],
    ),
    (
        Stage::Wah,
        "Low-Pass Reverse",
        &[
            ("wh_ty", 2.0),
            ("wh_ev", 1.0),
            ("wh_dn", 1.0),
            ("wh_at", 2.0),
            ("wh_re", 150.0),
            ("wh_lo", 330.0),
            ("wh_hi", 3_000.0),
            ("wh_rs", 4.0),
        ],
    ),
    (
        Stage::Wah,
        "Slow Synced Sweep",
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
        "Medium Synced Sweep",
        &[
            ("wh_ty", 2.0),
            ("wh_st", 1.0),
            ("wh_sy", 1.0),
            ("wh_lo", 260.0),
            ("wh_hi", 2_400.0),
            ("wh_rs", 3.0),
            ("wh_dv", 8.0),
        ],
    ),
    (
        Stage::Wah,
        "Fast Synced Sweep",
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
    (
        Stage::Wah,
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
    (Stage::Drive, "Overdrive Light", &[("dr_dr", 10.0)]),
    (Stage::Drive, "Overdrive Medium", &[("dr_dr", 20.0)]),
    (Stage::Drive, "Overdrive Heavy", &[("dr_dr", 30.0)]),
    (Stage::Drive, "Distortion Light", &[("dr_ty", 1.0), ("dr_dr", 10.0)]),
    (Stage::Drive, "Distortion Medium", &[("dr_ty", 1.0), ("dr_dr", 20.0)]),
    (Stage::Drive, "Distortion Heavy", &[("dr_ty", 1.0), ("dr_dr", 30.0)]),
    (Stage::Drive, "Fuzz Light", &[("dr_ty", 2.0), ("dr_dr", 10.0)]),
    (Stage::Drive, "Fuzz Medium", &[("dr_ty", 2.0), ("dr_dr", 20.0)]),
    (Stage::Drive, "Fuzz Heavy", &[("dr_ty", 2.0), ("dr_dr", 30.0)]),
    (Stage::Drive, "Boost for Amps", &[("dr_ty", 3.0), ("dr_dr", 5.0), ("dr_lv", 6.0)]),
    (Stage::Drive, "Screamer", &[("dr_ty", 3.0), ("dr_dr", 20.0)]),
    (Stage::Drive, "Hard Clip", &[("dr_ty", 4.0), ("dr_dr", 20.0)]),
    (Stage::Drive, "Big Fuzz", &[("dr_ty", 5.0), ("dr_dr", 20.0)]),
    (Stage::Drive, "Octave Fuzz", &[("dr_ty", 6.0), ("dr_dr", 20.0)]),
    (Stage::Drive, "Metal Folder", &[("dr_ty", 7.0), ("dr_dr", 30.0)]),
    (
        Stage::Drive,
        "Bass Drive",
        &[("dr_ty", 1.0), ("dr_dr", 20.0), ("dr_lc", 2.0), ("dr_mx", 0.5)],
    ),
    (
        Stage::Drive,
        "Warm Light",
        &[("dr_ty", 8.0), ("dr_dr", 9.0), ("dr_tn", 12_000.0), ("dr_lv", 1.8)],
    ),
    (
        Stage::Drive,
        "Warm Medium",
        &[("dr_ty", 8.0), ("dr_dr", 18.0), ("dr_tn", 12_000.0), ("dr_lv", 5.8)],
    ),
    (
        Stage::Drive,
        "Warm Heavy",
        &[("dr_ty", 8.0), ("dr_dr", 27.0), ("dr_tn", 12_000.0), ("dr_lv", 7.3)],
    ),
    (
        Stage::Drive,
        "Warm Parallel",
        &[("dr_ty", 8.0), ("dr_dr", 26.0), ("dr_tn", 6_000.0), ("dr_lv", 7.3), ("dr_mx", 0.35)],
    ),
    (Stage::Drive, "Tape", &[("dr_ty", 9.0), ("dr_dr", 15.0), ("dr_tn", 12_000.0), ("dr_lv", 4.7)]),
    (
        Stage::Drive,
        "Tube",
        &[("dr_ty", 10.0), ("dr_dr", 14.0), ("dr_tn", 10_000.0), ("dr_lv", 4.4)],
    ),
    (Stage::Crusher, "Light", &[("cr_bt", 12.0)]),
    (Stage::Crusher, "Medium", &[("cr_bt", 8.5), ("cr_ds", 2.0)]),
    (Stage::Crusher, "Heavy", &[("cr_bt", 5.0), ("cr_ds", 6.5)]),
    (Stage::Crusher, "Old Sampler", &[("cr_bt", 12.0), ("cr_ds", 2.0), ("cr_tn", 9_000.0)]),
    (Stage::Crusher, "Game Console", &[("cr_bt", 4.0), ("cr_ds", 6.0)]),
    (Stage::Amp, "Clean", &[("am_ty", 0.0), ("am_gn", 10.0)]),
    (
        Stage::Amp,
        "Bright Clean",
        &[("am_ty", 0.0), ("am_gn", 10.0), ("am_tr", 5.0), ("am_bs", -2.0)],
    ),
    (Stage::Amp, "Warm Clean", &[("am_ty", 0.0), ("am_gn", 10.0), ("am_tr", -4.0), ("am_bs", 2.0)]),
    (Stage::Amp, "Edge of Breakup", &[("am_ty", 1.0), ("am_gn", 10.0)]),
    (Stage::Amp, "Crunch", &[("am_ty", 1.0), ("am_gn", 20.0)]),
    (Stage::Amp, "Hot Crunch", &[("am_ty", 1.0), ("am_gn", 30.0)]),
    (Stage::Amp, "High Gain Light", &[("am_ty", 2.0), ("am_gn", 10.0)]),
    (Stage::Amp, "High Gain", &[("am_ty", 2.0), ("am_gn", 20.0)]),
    (Stage::Amp, "High Gain Heavy", &[("am_ty", 2.0), ("am_gn", 30.0)]),
    (
        Stage::Amp,
        "High Gain Scooped",
        &[("am_ty", 2.0), ("am_gn", 22.0), ("am_bs", 3.0), ("am_md", -6.0), ("am_tr", 3.0)],
    ),
    (Stage::Amp, "Chime Clean", &[("am_ty", 4.0), ("am_gn", 8.0), ("am_br", 0.4)]),
    (Stage::Amp, "Chime Breakup", &[("am_ty", 4.0), ("am_gn", 20.0), ("am_ms", 10.0)]),
    (Stage::Amp, "Modern Rhythm", &[("am_ty", 5.0), ("am_gn", 20.0)]),
    (Stage::Amp, "Modern Lead", &[("am_ty", 5.0), ("am_gn", 28.0), ("am_md", 5.0)]),
    (Stage::Amp, "Bass Clean", &[("am_ty", 3.0), ("am_gn", 10.0)]),
    (Stage::Amp, "Bass Growl", &[("am_ty", 3.0), ("am_gn", 24.0), ("am_md", 3.0)]),
    (Stage::Cabinet, "1x12 Combo", &[("cb_ty", 0.0)]),
    (Stage::Cabinet, "4x12 British", &[("cb_ty", 1.0)]),
    (Stage::Cabinet, "2x12 American", &[("cb_ty", 2.0)]),
    (Stage::Cabinet, "8x10 Bass", &[("cb_ty", 3.0)]),
    (Stage::Cabinet, "British Bright", &[("cb_ty", 1.0), ("cb_mc", 0.25)]),
    (Stage::Cabinet, "British Dark", &[("cb_ty", 1.0), ("cb_mc", 0.75)]),
    (
        Stage::Cabinet,
        "Two Microphones",
        &[("cb_ty", 1.0), ("cb_mc", 0.3), ("cb_m2", 2.0), ("cb_p2", 0.4), ("cb_bl", 0.45)],
    ),
    (Stage::Cabinet, "Soft Ribbon", &[("cb_ty", 1.0), ("cb_mt", 1.0), ("cb_mc", 0.3)]),
    (
        Stage::Cabinet,
        "Clear Condenser",
        &[("cb_ty", 2.0), ("cb_mt", 2.0), ("cb_mc", 0.55), ("cb_di", 0.2)],
    ),
    (
        Stage::Cabinet,
        "In the Room",
        &[("cb_ty", 0.0), ("cb_mc", 0.4), ("cb_m2", 4.0), ("cb_bl", 0.4)],
    ),
    (Stage::Pitch, "Octave Up", &[("ps_st", 12.0), ("ps_mx", 0.4)]),
    (Stage::Pitch, "Octave Down", &[("ps_st", -12.0), ("ps_mx", 0.4)]),
    (Stage::Pitch, "Fifth Up", &[("ps_st", 7.0), ("ps_mx", 0.4)]),
    (Stage::Pitch, "Harmony in Thirds", &[("ps_st", 4.0), ("ps_sc", 1.0), ("ps_mx", 0.45)]),
    (Stage::Pitch, "Harmony in Sixths", &[("ps_st", 9.0), ("ps_sc", 1.0), ("ps_mx", 0.45)]),
    (
        Stage::Pitch,
        "Power Chord",
        &[("ps_st", 7.0), ("ps_s2", 12.0), ("ps_l2", 0.6), ("ps_mx", 0.45)],
    ),
    (
        Stage::Pitch,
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
    (
        Stage::Pitch,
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
    (Stage::Pitch, "Touch of Octave", &[("ps_ty", 1.0), ("ps_o1", 0.25)]),
    (Stage::Pitch, "Half Octave", &[("ps_ty", 1.0), ("ps_o1", 0.5)]),
    (Stage::Pitch, "Strong Octave", &[("ps_ty", 1.0), ("ps_o1", 0.75)]),
    (
        Stage::Pitch,
        "Two Octaves",
        &[("ps_ty", 1.0), ("ps_o1", 0.5), ("ps_o2", 0.6), ("ps_tn", 500.0)],
    ),
    (
        Stage::Pitch,
        "Octave Below Only",
        &[("ps_ty", 1.0), ("ps_o1", 1.0), ("ps_dr", 0.0), ("ps_tn", 1_000.0)],
    ),
    (Stage::Pitch, "Analog Octaver", &[("ps_ty", 2.0)]),
    (Stage::Pitch, "Detune", &[("ps_st", 0.0), ("ps_fn", 12.0), ("ps_mx", 0.5)]),
    (
        Stage::Pitch,
        "Tune Down 2 Live",
        &[("ps_py", 1.0), ("ps_qk", 1.0), ("ps_st", -2.0), ("ps_mx", 1.0)],
    ),
    (Stage::Pitch, "Tune Down 1", &[("ps_py", 1.0), ("ps_st", -1.0), ("ps_mx", 1.0)]),
    (Stage::Pitch, "Tune Down 2", &[("ps_py", 1.0), ("ps_st", -2.0), ("ps_mx", 1.0)]),
    (Stage::Pitch, "Tune Down 3", &[("ps_py", 1.0), ("ps_st", -3.0), ("ps_mx", 1.0)]),
    (Stage::Pitch, "Tune Down 4", &[("ps_py", 1.0), ("ps_st", -4.0), ("ps_mx", 1.0)]),
    (Stage::Pitch, "Tune Down 5", &[("ps_py", 1.0), ("ps_st", -5.0), ("ps_mx", 1.0)]),
    (Stage::Pitch, "Tune Down 7", &[("ps_py", 1.0), ("ps_st", -7.0), ("ps_mx", 1.0)]),
    (Stage::Sequencer, "Slow", &[("sq_dv", 8.0)]),
    (Stage::Sequencer, "Medium", &[("sq_dv", 5.0)]),
    (Stage::Sequencer, "Fast", &[("sq_dv", 2.0)]),
    (Stage::Sequencer, "Octaves", &[("sq_pt", 0.0), ("sq_dv", 5.0)]),
    (Stage::Sequencer, "Minor Arpeggio", &[("sq_pt", 2.0)]),
    (Stage::Sequencer, "Power Chord Steps", &[("sq_pt", 5.0), ("sq_dv", 5.0)]),
    (Stage::Sequencer, "Trill", &[("sq_pt", 9.0)]),
    (
        Stage::Sequencer,
        "Five Against Four",
        &[
            ("sq_pt", 11.0),
            ("sq_n", 5.0),
            ("sq_s_2", 7.0),
            ("sq_s_3", 12.0),
            ("sq_s_4", 3.0),
            ("sq_s_5", 10.0),
        ],
    ),
    (Stage::SynthVoice, "Saw Lead", &[("sv_dt", 12.0), ("sv_gl", 22.0)]),
    (Stage::SynthVoice, "Square Lead", &[("sv_wv", 1.0)]),
    (Stage::SynthVoice, "Sine", &[("sv_wv", 3.0)]),
    (
        Stage::SynthVoice,
        "Bass",
        &[("sv_oc", -1.0), ("sv_sb", 0.6), ("sv_at", 2.0), ("sv_re", 80.0)],
    ),
    (
        Stage::SynthVoice,
        "Violin",
        &[
            ("sv_at", 60.0),
            ("sv_re", 220.0),
            ("sv_gl", 35.0),
            ("sv_vb", 24.0),
            ("sv_vr", 5.8),
            ("sv_br", 0.06),
            ("sv_ch", 0.3),
            ("sv_bd", 1.0),
            ("sv_dy", 0.6),
        ],
    ),
    (Stage::SynthVoice, "Supersaw", &[("sv_dt", 25.0), ("sv_sb", 0.3), ("sv_re", 300.0)]),
    (Stage::SynthVoice, "Pad", &[("sv_dt", 12.0), ("sv_at", 600.0), ("sv_re", 1_500.0)]),
    (Stage::SynthVoice, "Pluck", &[("sv_at", 1.0), ("sv_dc", 0.5), ("sv_re", 100.0)]),
    (Stage::SynthVoice, "Electric Piano", &[("sv_wv", 4.0), ("sv_at", 1.0), ("sv_dc", 4.0)]),
    (Stage::SynthVoice, "Bell", &[("sv_wv", 5.0), ("sv_at", 1.0), ("sv_dc", 4.0)]),
    (
        Stage::SynthVoice,
        "Theremin",
        &[("sv_wv", 3.0), ("sv_oc", 1.0), ("sv_at", 80.0), ("sv_gl", 150.0), ("sv_vb", 30.0)],
    ),
    (Stage::Swell, "Quick", &[("sw_at", 120.0)]),
    (Stage::Swell, "Medium", &[("sw_at", 450.0)]),
    (Stage::Swell, "Slow", &[("sw_at", 1_200.0)]),
    (Stage::Vocoder, "Quick and Clear", &[("vc_rs", 4.0)]),
    (Stage::Vocoder, "Medium", &[("vc_rs", 14.0)]),
    (Stage::Vocoder, "Smooth Robot", &[("vc_rs", 43.0)]),
    (Stage::Vocoder, "More Consonants", &[("vc_rs", 5.0), ("vc_hs", 0.6)]),
    (Stage::Vocoder, "Clear Words", &[("vc_cl", 0.7), ("vc_fb", 1.0), ("vc_rs", 7.0)]),
    (Stage::Vocoder, "Giant", &[("vc_cl", 0.5), ("vc_fm", -5.0)]),
    (Stage::Vocoder, "Voice and Guitar", &[("vc_mx", 0.5)]),
    (Stage::RingMod, "Low", &[("rm_fq", 55.0), ("rm_mx", 0.5)]),
    (Stage::RingMod, "Medium", &[("rm_fq", 220.0), ("rm_mx", 0.5)]),
    (Stage::RingMod, "High", &[("rm_fq", 640.0), ("rm_mx", 0.5)]),
    (Stage::RingMod, "Slow Shift", &[("rm_md", 1.0), ("rm_fq", 2.0), ("rm_mx", 0.5)]),
    (Stage::RingMod, "Robot", &[("rm_fq", 55.0)]),
    (Stage::RingMod, "Bells in Tune", &[("rm_nt", 1.0), ("rm_iv", 19.0), ("rm_mx", 0.5)]),
    (Stage::RingMod, "Hollow Octave", &[("rm_nt", 1.0), ("rm_iv", 12.0), ("rm_mx", 0.8)]),
    (
        Stage::RingMod,
        "Endless Rise",
        &[("rm_md", 1.0), ("rm_fq", 1.0), ("rm_fb", 0.7), ("rm_mx", 0.5)],
    ),
    (
        Stage::RingMod,
        "Spiral Down",
        &[("rm_md", 2.0), ("rm_fq", 25.0), ("rm_fb", 0.85), ("rm_mx", 0.45)],
    ),
    (Stage::Modulator, "Light Chorus", &[("ch_dp", 0.25)]),
    (Stage::Modulator, "Medium Chorus", &[("ch_dp", 0.5)]),
    (Stage::Modulator, "Heavy Chorus", &[("ch_dp", 0.75)]),
    (Stage::Modulator, "Slow and Wide", &[("ch_rt", 0.2), ("ch_dp", 0.75)]),
    (Stage::Modulator, "Fast Wobble", &[("ch_rt", 4.0), ("ch_dp", 0.75)]),
    (Stage::Modulator, "Vibrato", &[("ch_rt", 5.0), ("ch_dp", 0.6), ("ch_mx", 1.0)]),
    (Stage::Modulator, "Firm Bass Chorus", &[("ch_dp", 0.6), ("ch_lc", 250.0)]),
    (Stage::Modulator, "Vintage Chorus", &[("ch_ty", 1.0)]),
    (Stage::Modulator, "Deep Vintage Chorus", &[("ch_ty", 1.0), ("ch_rt", 0.35), ("ch_dp", 0.85)]),
    (Stage::Modulator, "String Ensemble", &[("ch_ty", 2.0), ("ch_dp", 0.6)]),
    (
        Stage::Modulator,
        "Ambient Ensemble",
        &[("ch_ty", 2.0), ("ch_rt", 0.2), ("ch_dp", 0.8), ("ch_lc", 200.0), ("ch_tn", 5_000.0)],
    ),
    (
        Stage::Modulator,
        "Light Flanger",
        &[("ch_ty", 3.0), ("ch_rt", 0.2), ("ch_dp", 0.25), ("ch_cf", 300.0), ("ch_fb", 0.2)],
    ),
    (
        Stage::Modulator,
        "Medium Flanger",
        &[("ch_ty", 3.0), ("ch_rt", 0.2), ("ch_cf", 300.0), ("ch_fb", 0.45)],
    ),
    (
        Stage::Modulator,
        "Heavy Flanger",
        &[("ch_ty", 3.0), ("ch_rt", 0.2), ("ch_dp", 0.75), ("ch_cf", 300.0), ("ch_fb", 0.7)],
    ),
    (
        Stage::Modulator,
        "Jet",
        &[("ch_ty", 3.0), ("ch_rt", 0.1), ("ch_dp", 0.9), ("ch_cf", 300.0), ("ch_fb", 0.8)],
    ),
    (
        Stage::Modulator,
        "Hollow",
        &[("ch_ty", 3.0), ("ch_rt", 0.15), ("ch_dp", 0.7), ("ch_cf", 300.0), ("ch_fb", -0.7)],
    ),
    (
        Stage::Modulator,
        "Fast Flanger",
        &[("ch_ty", 3.0), ("ch_rt", 1.5), ("ch_dp", 0.25), ("ch_cf", 300.0), ("ch_fb", 0.2)],
    ),
    (Stage::Modulator, "Tape Flanger", &[("ch_ty", 4.0), ("ch_rt", 0.12), ("ch_dp", 1.0)]),
    (
        Stage::Modulator,
        "Flanger over 4 Bars",
        &[("ch_ty", 4.0), ("ch_sy", 1.0), ("ch_dv", 10.0), ("ch_dp", 1.0)],
    ),
    (
        Stage::Modulator,
        "Classic 4-Stage Phaser",
        &[("ch_ty", 5.0), ("ch_rt", 0.5), ("ch_dp", 0.6), ("ch_st", 0.0), ("ch_fb", 0.0)],
    ),
    (
        Stage::Modulator,
        "Slow Phaser",
        &[("ch_ty", 5.0), ("ch_rt", 0.27), ("ch_dp", 0.6), ("ch_fb", 0.4)],
    ),
    (
        Stage::Modulator,
        "Medium Phaser",
        &[("ch_ty", 5.0), ("ch_rt", 1.4), ("ch_dp", 0.6), ("ch_fb", 0.4)],
    ),
    (
        Stage::Modulator,
        "Fast Phaser",
        &[("ch_ty", 5.0), ("ch_rt", 3.9), ("ch_dp", 0.6), ("ch_fb", 0.4)],
    ),
    (
        Stage::Modulator,
        "Subtle Phaser",
        &[("ch_ty", 5.0), ("ch_rt", 0.4), ("ch_dp", 0.35), ("ch_fb", 0.1), ("ch_mx", 0.35)],
    ),
    (
        Stage::Modulator,
        "Deep Phaser",
        &[("ch_ty", 5.0), ("ch_rt", 0.15), ("ch_dp", 0.9), ("ch_fb", 0.7)],
    ),
    (
        Stage::Modulator,
        "12-Stage Swirl",
        &[("ch_ty", 5.0), ("ch_rt", 0.2), ("ch_dp", 0.7), ("ch_st", 3.0), ("ch_fb", 0.5)],
    ),
    (Stage::Modulator, "Slow Vibe", &[("ch_ty", 6.0), ("ch_rt", 1.2), ("ch_dp", 0.6)]),
    (Stage::Modulator, "Fast Vibe", &[("ch_ty", 6.0), ("ch_rt", 5.5), ("ch_dp", 0.8)]),
    (Stage::Modulator, "Slow Rotary", &[("ch_ty", 7.0), ("ch_dp", 0.7), ("ch_mx", 1.0)]),
    (
        Stage::Modulator,
        "Fast Rotary",
        &[("ch_ty", 7.0), ("ch_fs", 1.0), ("ch_dp", 0.7), ("ch_mx", 1.0)],
    ),
    (Stage::Modulator, "Subtle Rotary", &[("ch_ty", 7.0), ("ch_dp", 0.4), ("ch_mx", 0.6)]),
    (
        Stage::Modulator,
        "Deep Fast Rotary",
        &[("ch_ty", 7.0), ("ch_fs", 1.0), ("ch_dp", 1.0), ("ch_mx", 1.0)],
    ),
    (
        Stage::Modulator,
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
    (Stage::Tremolo, "Light", &[("tr_dp", 0.25)]),
    (Stage::Tremolo, "Medium", &[("tr_dp", 0.5)]),
    (Stage::Tremolo, "Heavy", &[("tr_dp", 0.75)]),
    (Stage::Tremolo, "Slow", &[("tr_rt", 2.5)]),
    (Stage::Tremolo, "Fast", &[("tr_rt", 8.0)]),
    (Stage::Tremolo, "Chopped Eighths", &[("tr_sy", 1.0), ("tr_dp", 1.0), ("tr_sh", 0.9)]),
    (Stage::Tremolo, "Auto-Pan", &[("tr_rt", 0.7), ("tr_dp", 0.8), ("tr_pn", 1.0)]),
    (Stage::Tremolo, "Harmonic", &[("tr_ty", 1.0), ("tr_rt", 4.0), ("tr_dp", 0.8)]),
    (
        Stage::Tremolo,
        "Kick Pump",
        &[("tr_ty", 4.0), ("tr_st", 2.0), ("tr_rt", 2.5), ("tr_dp", 0.8), ("tr_re", 0.8)],
    ),
    (Stage::Tremolo, "Optical", &[("tr_ty", 2.0), ("tr_rt", 4.5), ("tr_dp", 0.7)]),
    (
        Stage::Tremolo,
        "Gate Offbeats",
        &[("tr_ty", 3.0), ("tr_sy", 1.0), ("tr_dp", 1.0), ("tr_dv", 2.0), ("tr_pt", 2.0)],
    ),
    (
        Stage::Tremolo,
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
        "Trance Gate",
        &[("tr_ty", 3.0), ("tr_sy", 1.0), ("tr_dp", 1.0), ("tr_dv", 2.0)],
    ),
    (
        Stage::Tremolo,
        "Gate Build-Up",
        &[("tr_ty", 3.0), ("tr_sy", 1.0), ("tr_dp", 1.0), ("tr_dv", 2.0), ("tr_pt", 7.0)],
    ),
    (
        Stage::Tremolo,
        "Pump",
        &[("tr_ty", 4.0), ("tr_sy", 1.0), ("tr_sh", 0.5), ("tr_dv", 8.0), ("tr_dp", 0.75)],
    ),
    (
        Stage::Tremolo,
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
        "Pump Eighths",
        &[
            ("tr_ty", 4.0),
            ("tr_sy", 1.0),
            ("tr_sh", 0.5),
            ("tr_dv", 5.0),
            ("tr_dp", 0.75),
            ("tr_re", 0.4),
        ],
    ),
    (Stage::Glitch, "Stutter Slow", &[("gl_dv", 5.0)]),
    (Stage::Glitch, "Stutter", &[("gl_dv", 2.0)]),
    (Stage::Glitch, "Stutter Fast", &[("gl_dv", 0.0)]),
    (Stage::Glitch, "Reverse", &[("gl_md", 1.0), ("gl_dv", 5.0)]),
    (Stage::Glitch, "Tape Stop", &[("gl_md", 2.0)]),
    (Stage::Glitch, "Slow Tape Stop", &[("gl_md", 2.0), ("gl_st", 1_500.0)]),
    (Stage::Delay, "Short", &[("dl_sy", 0.0), ("dl_ms", 150.0)]),
    (Stage::Delay, "Medium", &[("dl_sy", 0.0), ("dl_ms", 400.0)]),
    (Stage::Delay, "Long", &[("dl_sy", 0.0), ("dl_ms", 900.0)]),
    (
        Stage::Delay,
        "Slapback",
        &[("dl_sy", 0.0), ("dl_ms", 110.0), ("dl_fb", 0.08), ("dl_tn", 4_500.0), ("dl_mx", 0.3)],
    ),
    (Stage::Delay, "Quarter Notes", &[("dl_dv", 8.0), ("dl_mx", 0.3)]),
    (Stage::Delay, "Dotted Eighths", &[("dl_dv", 7.0), ("dl_fb", 0.4), ("dl_mx", 0.4)]),
    (Stage::Delay, "Eighth Notes", &[("dl_dv", 5.0), ("dl_mx", 0.3)]),
    (Stage::Delay, "Ping-Pong", &[("dl_pp", 1.0), ("dl_fb", 0.45), ("dl_mx", 0.35)]),
    (
        Stage::Delay,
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
        "Analog Pedal",
        &[("dl_ty", 2.0), ("dl_sy", 0.0), ("dl_ms", 330.0), ("dl_fb", 0.45), ("dl_mx", 0.35)],
    ),
    (
        Stage::Delay,
        "Two Heads",
        &[("dl_ty", 1.0), ("dl_dv", 8.0), ("dl_h2", 0.8), ("dl_fb", 0.4), ("dl_mx", 0.35)],
    ),
    (
        Stage::Delay,
        "Ducked",
        &[("dl_dv", 8.0), ("dl_dk", 0.6), ("dl_lc", 200.0), ("dl_fb", 0.45), ("dl_mx", 0.45)],
    ),
    (Stage::Delay, "Solo", &[("dl_sy", 0.0), ("dl_ms", 440.0), ("dl_fb", 0.35), ("dl_mx", 0.25)]),
    (Stage::Reverb, "Small Room", &[("rv_pd", 5.0), ("rv_sz", 0.25), ("rv_dc", 0.6)]),
    (Stage::Reverb, "Medium Room", &[("rv_sz", 0.5), ("rv_dc", 1.8)]),
    (
        Stage::Reverb,
        "Large Hall",
        &[("rv_ty", 3.0), ("rv_pd", 35.0), ("rv_sz", 0.75), ("rv_dc", 3.8), ("rv_mx", 0.32)],
    ),
    (Stage::Reverb, "Plate", &[("rv_ty", 1.0), ("rv_dc", 2.0), ("rv_dm", 0.25)]),
    (Stage::Reverb, "Spring", &[("rv_ty", 2.0), ("rv_pd", 0.0), ("rv_sz", 0.35), ("rv_dc", 1.6)]),
    (
        Stage::Reverb,
        "Shimmer",
        &[("rv_pd", 40.0), ("rv_sz", 0.9), ("rv_dc", 6.0), ("rv_sh", 0.8), ("rv_mx", 0.4)],
    ),
    (
        Stage::Reverb,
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
        "Behind the Playing",
        &[("rv_ty", 3.0), ("rv_dc", 4.0), ("rv_lc", 250.0), ("rv_dk", 0.8), ("rv_mx", 0.45)],
    ),
    (Stage::Autotune, "Natural", &[("at_sp", 195.0), ("at_am", 0.8)]),
    (Stage::Autotune, "Medium", &[("at_sp", 70.0)]),
    (Stage::Autotune, "Robot", &[("at_sp", 0.0)]),
    (Stage::Autotune, "Keep Vibrato", &[("at_sp", 25.0), ("at_vb", 1.0)]),
    (Stage::Autotune, "Doubled", &[("at_sp", 40.0), ("at_mx", 0.5)]),
    (Stage::Acoustic, "Steel", &[("ac_ty", 0.0)]),
    (Stage::Acoustic, "12-String", &[("ac_ty", 1.0)]),
    (Stage::Acoustic, "Nylon", &[("ac_ty", 2.0)]),
    (Stage::Acoustic, "Steel Small Body", &[("ac_bd", 0.25)]),
    (Stage::Acoustic, "Steel Large Body", &[("ac_bd", 0.75)]),
    (Stage::Acoustic, "Steel Bright", &[("ac_tn", 5.0), ("ac_at", 0.7)]),
    (Stage::Acoustic, "Steel Warm", &[("ac_tn", -5.0), ("ac_at", 0.3)]),
    (Stage::Acoustic, "Nylon Soft", &[("ac_ty", 2.0), ("ac_tn", -5.0), ("ac_at", 0.2)]),
    (Stage::Split, "Mostly Dry", &[("sp_mx", 0.25)]),
    (Stage::Split, "Half and Half", &[("sp_mx", 0.5)]),
    (Stage::Split, "Mostly the Path", &[("sp_mx", 0.75)]),
    (Stage::Split, "Left and Right", &[("sp_sp", 1.0)]),
    (Stage::Return, "Quieter", &[("rt_lv", -3.0)]),
    (Stage::Return, "Even", &[("rt_lv", 0.0)]),
    (Stage::Return, "Louder", &[("rt_lv", 3.0)]),
    (Stage::Return, "Last Path Only", &[("rt_la", 1.0)]),
    (Stage::Width, "Mono", &[("wd_wd", 0.0)]),
    (Stage::Width, "Narrow", &[("wd_wd", 0.5)]),
    (Stage::Width, "Wide", &[("wd_wd", 1.5)]),
    (Stage::Width, "Very Wide", &[("wd_wd", 2.0), ("wd_mn", 200.0)]),
    (Stage::Width, "Double Track", &[("wd_ty", 1.0), ("wd_wd", 1.5), ("wd_tm", 18.0)]),
    (Stage::Width, "Mono to Stereo", &[("wd_ty", 2.0), ("wd_wd", 1.0)]),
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
    use crate::params::{EightfoldParams, stage_name, stage_prefix};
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
    fn alone((stage, name, values): &(Stage, &str, Values)) -> Sound {
        let mut lines = vec![(format!("{}on", stage_prefix(*stage)), 1.0)];
        for other in [Stage::Delay, Stage::Reverb].into_iter().filter(|other| other != stage) {
            lines.push((format!("{}on", stage_prefix(other)), 0.0));
        }
        lines.extend(values.iter().map(|(id, value)| ((*id).to_owned(), *value)));
        let text: String = lines.iter().map(|(id, value)| format!("{id} {value}\n")).collect();
        Sound::parse(format!("{} {name}", stage_name(*stage)), &text)
    }

    fn set(params: &EightfoldParams, sound: &Sound) {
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
        let params = EightfoldParams::default();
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
        let params = EightfoldParams::default();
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
        // From a synth voice, a pitch, a cabinet and a delay to sounds that set them differently.
        for (before, after) in [
            ("Synth Pluck", "Robot Voice"),
            ("Endless Rise", "Freeze Pad"),
            ("Funk Clean", "Blooming Hall"),
            ("Talking Guitar", "American Clean"),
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
            let params = EightfoldParams::default();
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
            let params = EightfoldParams::default();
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
        let renders = std::env::var_os("EIGHTFOLD_RENDER").map(std::path::PathBuf::from);
        let listed = |sound: &Sound| wanted.split(';').any(|part| sound.name.contains(part));
        // Every setting of every effect would take far longer than the whole sounds.
        let single = EFFECT_PRESETS.iter().filter(|_| !wanted.is_empty()).map(alone);
        for preset in PRESETS.iter().map(Sound::from).chain(single).filter(listed) {
            let params = EightfoldParams::default();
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
