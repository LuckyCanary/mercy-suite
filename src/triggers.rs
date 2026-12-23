//! The settings of the triggers, which switch things by how and what is played.

use nice_plug::prelude::*;

use crate::dsp::triggers::{Act, OnLayer, TRIGGERS, TriggerSettings, When};
use crate::modulation::LfoLength;
use crate::params::{decibels, milliseconds};

/// A layer's triggers.
#[derive(Params)]
pub struct TriggersParams {
    #[nested(id_prefix = "ta", group = "Trigger 1")]
    first: TriggerParams,
    #[nested(id_prefix = "tb", group = "Trigger 2")]
    second: TriggerParams,
    #[nested(id_prefix = "tc", group = "Trigger 3")]
    third: TriggerParams,
}

#[derive(Params)]
pub struct TriggerParams {
    #[id = "wh"]
    pub when: EnumParam<Condition>,
    #[id = "lv"]
    pub level: FloatParam,
    #[id = "gp"]
    pub gap: FloatParam,
    #[id = "hd"]
    pub harder: FloatParam,
    #[id = "nl"]
    pub low: IntParam,
    #[id = "nh"]
    pub high: IntParam,
    #[id = "sp"]
    pub speed: FloatParam,
    #[id = "sc"]
    pub seconds: FloatParam,
    #[id = "ev"]
    pub every: EnumParam<LfoLength>,
    #[id = "do"]
    pub act: EnumParam<Action>,
    #[id = "tm"]
    pub time: FloatParam,
    #[id = "bt"]
    pub length: EnumParam<LfoLength>,
    #[id = "st"]
    pub start: EnumParam<Grid>,
    #[id = "mn"]
    pub shortest: FloatParam,
    #[id = "fd"]
    pub fade: FloatParam,
    #[id = "ly"]
    pub layer: EnumParam<LayerAction>,
}

#[derive(Enum, Clone, Copy, PartialEq, Debug)]
pub enum Condition {
    #[id = "louder"]
    #[name = "Louder than"]
    Louder,
    #[id = "softer"]
    #[name = "Softer than"]
    Softer,
    #[id = "harder"]
    #[name = "Hard pick"]
    Harder,
    #[id = "above"]
    #[name = "Notes above"]
    Above,
    #[id = "below"]
    #[name = "Notes below"]
    Below,
    #[id = "between"]
    #[name = "Notes within"]
    Between,
    #[id = "fast"]
    #[name = "Fast playing"]
    Faster,
    #[id = "slow"]
    #[name = "Slow playing"]
    Slower,
    #[id = "held"]
    #[name = "Held note"]
    Held,
    #[id = "silence"]
    Silence,
    #[id = "song"]
    #[name = "Song position"]
    Song,
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum Action {
    #[id = "while"]
    #[name = "While it lasts"]
    While,
    #[id = "time"]
    #[name = "For a time"]
    Time,
    #[id = "beats"]
    #[name = "For beats"]
    Beats,
    #[id = "toggle"]
    Toggle,
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum Grid {
    #[id = "now"]
    #[name = "At once"]
    AtOnce,
    #[id = "beat"]
    #[name = "Next beat"]
    Beat,
    #[id = "bar"]
    #[name = "Next bar"]
    Bar,
}

#[derive(Enum, Clone, Copy, PartialEq)]
pub enum LayerAction {
    #[id = "none"]
    #[name = "Untouched"]
    Nothing,
    #[id = "plays"]
    Plays,
    #[id = "rests"]
    Rests,
}

impl TriggersParams {
    /// The prefix tells the layers' settings apart in the host's lists.
    pub fn new(prefix: &str) -> Self {
        let new = |number: usize| TriggerParams::new(&format!("{prefix}Trigger {number}"));
        Self { first: new(1), second: new(2), third: new(3) }
    }

    pub fn all(&self) -> [&TriggerParams; TRIGGERS] {
        [&self.first, &self.second, &self.third]
    }

    pub fn settings(&self) -> [TriggerSettings; TRIGGERS] {
        self.all().map(TriggerParams::settings)
    }
}

impl TriggerParams {
    fn new(name: &str) -> Self {
        let named = |setting: &str| format!("{name} {setting}");
        let note = |setting: &str, default: i32| {
            // From the low B of a five-string bass to the highest E of a guitar.
            IntParam::new(named(setting), default, IntRange::Linear { min: 23, max: 88 })
                .with_value_to_string(formatters::v2s_i32_key_formatter())
                .with_string_to_value(formatters::s2v_i32_key_formatter())
        };
        let skewed = |min: f32, max: f32| FloatRange::Skewed { min, max, factor: 0.5 };
        Self {
            when: EnumParam::new(named("When"), Condition::Louder),
            level: decibels(&named("Level"), -20.0, -70.0, 0.0),
            gap: decibels(&named("Gap"), 6.0, 0.0, 30.0),
            harder: decibels(&named("Harder By"), 6.0, 1.0, 20.0),
            low: note("Lowest Note", 52),
            high: note("Highest Note", 64),
            speed: FloatParam::new(named("Speed"), 6.0, skewed(1.0, 16.0))
                .with_unit(" n/s")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            seconds: FloatParam::new(named("After"), 1.0, skewed(0.1, 10.0))
                .with_unit(" s")
                .with_value_to_string(formatters::v2s_f32_rounded(2)),
            every: EnumParam::new(named("Every"), LfoLength::FourBars),
            act: EnumParam::new(named("Does"), Action::While),
            time: milliseconds(&named("Time"), 1_000.0, 20.0, 20_000.0),
            length: EnumParam::new(named("Length"), LfoLength::Bar),
            start: EnumParam::new(named("Start"), Grid::AtOnce),
            shortest: milliseconds(&named("Shortest"), 50.0, 1.0, 5_000.0),
            fade: milliseconds(&named("Fade"), 20.0, 1.0, 10_000.0),
            layer: EnumParam::new(named("Layer"), LayerAction::Nothing),
        }
    }

    fn settings(&self) -> TriggerSettings {
        let db = self.level.value();
        let gap_db = self.gap.value();
        let speed = self.speed.value();
        let seconds = self.seconds.value();
        let (low, high) = (self.low.value() as f32, self.high.value() as f32);
        let length = self.length.value().beats();
        let is_song = self.when.value() == Condition::Song;
        TriggerSettings {
            when: match self.when.value() {
                Condition::Louder => When::Louder { db, gap_db },
                Condition::Softer => When::Softer { db, gap_db },
                Condition::Harder => When::Harder { db: self.harder.value() },
                Condition::Above => When::Above { note: low },
                Condition::Below => When::Below { note: high },
                Condition::Between => When::Between { low, high },
                Condition::Faster => When::Faster { speed },
                Condition::Slower => When::Slower { speed },
                Condition::Held => When::Held { seconds },
                Condition::Silence => When::Silence { seconds },
                Condition::Song => When::Song { every: self.every.value().beats(), last: length },
            },
            // The song's part already has a length and a start of its own.
            act: match self.act.value() {
                _ if is_song => Act::While,
                Action::While => Act::While,
                Action::Time => Act::Seconds(self.time.value() / 1000.0),
                Action::Beats => Act::Beats(length),
                Action::Toggle => Act::Toggle,
            },
            grid: match self.start.value() {
                _ if is_song => None,
                Grid::AtOnce => None,
                Grid::Beat => Some(1.0),
                Grid::Bar => Some(4.0),
            },
            shortest_seconds: if is_song { 0.0 } else { self.shortest.value() / 1000.0 },
            fade_seconds: self.fade.value() / 1000.0,
            layer: match self.layer.value() {
                LayerAction::Nothing => OnLayer::Nothing,
                LayerAction::Plays => OnLayer::Plays,
                LayerAction::Rests => OnLayer::Rests,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::*;
    use crate::dsp::chain::Chain;
    use crate::dsp::triggers::Triggers;
    use crate::modulation::Assignment;
    use crate::params::EightfoldParams;

    const RATE: f32 = 48_000.0;
    const BLOCK: usize = 32;

    /// The defaults with every effect off and these settings.
    fn with(settings: &[(&str, f32)]) -> EightfoldParams {
        let params = EightfoldParams::default();
        let map = params.param_map();
        for (id, plain) in [("dl_on", 0.0), ("rv_on", 0.0)].iter().chain(settings) {
            let (_, param, _) = map.iter().find(|(known, ..)| known == id).expect(id);
            // SAFETY: the parameters are alive and used on one thread.
            unsafe { param._internal_set_normalized_value(param.preview_normalized(*plain)) };
        }
        params
    }

    /// Notes that ring until the pick touches the string for the next, each with its start in
    /// seconds, pitch and level.
    fn notes(played: &[(f32, f32, f32)], seconds: f32) -> Vec<f32> {
        let sample = |i: usize| {
            let time = i as f32 / RATE;
            let Some((start, hz, level)) = played.iter().rfind(|(start, ..)| *start <= time) else {
                return 0.0;
            };
            let since = time - start;
            if played.iter().any(|(next, ..)| (0.0..0.03).contains(&(next - time)) && next > start)
            {
                return 0.0;
            }
            level * (-2.0 * since).exp() * (TAU * (hz * since).fract()).sin()
        };
        (0..(seconds * RATE) as usize).map(sample).collect()
    }

    /// How far the first trigger is on after every block. The song starts at a beat, if it plays.
    fn run(settings: &[(&str, f32)], input: &[f32], song: Option<f64>) -> Vec<f32> {
        let params = with(settings);
        let settings = params.layers[0].triggers.settings();
        let mut triggers = Triggers::new(RATE);
        let block = |(index, block): (usize, &[f32])| {
            // At 120 beats per minute.
            let beats = song.map(|start| start + (index * BLOCK) as f64 / f64::from(RATE) * 2.0);
            triggers.advance(&settings, [true, false, false], -50.0, block, beats, 120.0)[0]
        };
        input.chunks(BLOCK).enumerate().map(block).collect()
    }

    /// Whether it is on at each of these times.
    fn at(values: &[f32], times: &[f32]) -> Vec<bool> {
        times.iter().map(|time| values[(time * RATE) as usize / BLOCK] > 0.5).collect()
    }

    fn silence(seconds: f32) -> Vec<f32> {
        vec![0.0; (seconds * RATE) as usize]
    }

    #[test]
    fn a_level_switches_with_a_gap_before_it_lets_go() {
        // From -10 dB it falls by 17 dB a second.
        let input = notes(&[(0.2, 110.0, 0.316)], 2.0);
        let louder = |gap: f32| run(&[("ta_lv", -20.0), ("ta_gp", gap)], &input, None);
        assert_eq!(at(&louder(0.0), &[0.1, 0.4, 0.7, 1.1]), [false, true, true, false]);
        assert_eq!(at(&louder(12.0), &[0.1, 0.4, 1.1, 1.9]), [false, true, true, false]);
        let softer = run(&[("ta_wh", 1.0), ("ta_lv", -20.0), ("ta_gp", 0.0)], &input, None);
        assert_eq!(at(&softer, &[0.1, 0.4, 1.1]), [true, false, true]);
    }

    #[test]
    fn a_pick_harder_than_usual_counts_until_one_that_is_not() {
        let levels = [0.1, 0.1, 0.1, 0.4, 0.1, 0.1];
        let picks: Vec<_> =
            levels.iter().enumerate().map(|(i, level)| (i as f32 * 0.5, 110.0, *level)).collect();
        let values = run(&[("ta_wh", 2.0), ("ta_hd", 6.0)], &notes(&picks, 3.0), None);
        let times = [0.25, 0.75, 1.25, 1.52, 1.75, 2.25, 2.75];
        assert_eq!(at(&values, &times), [false, false, false, true, true, false, false]);
    }

    #[test]
    fn notes_switch_by_their_pitch() {
        // The open low E, E an octave up, and the high E.
        let input = notes(&[(0.0, 82.41, 0.3), (0.5, 164.81, 0.3), (1.0, 329.63, 0.3)], 1.5);
        let times = [0.3, 0.8, 1.3];
        let above = run(&[("ta_wh", 3.0), ("ta_nl", 52.0)], &input, None);
        assert_eq!(at(&above, &times), [false, true, true]);
        let below = run(&[("ta_wh", 4.0), ("ta_nh", 52.0)], &input, None);
        assert_eq!(at(&below, &times), [true, true, false]);
        for (low, high) in [(45.0, 60.0), (60.0, 45.0)] {
            let within = [("ta_wh", 5.0), ("ta_nl", low), ("ta_nh", high)];
            assert_eq!(at(&run(&within, &input, None), &times), [false, true, false]);
        }
    }

    #[test]
    fn fast_and_slow_playing_are_told_apart() {
        // Two notes a second, then eight.
        let slow = (0..4).map(|i| (i as f32 * 0.5, 110.0, 0.3));
        let fast = (0..12).map(|i| (2.0 + i as f32 * 0.125, 110.0, 0.3));
        let input = notes(&slow.chain(fast).collect::<Vec<_>>(), 4.5);
        let times = [1.9, 3.2, 4.4];
        let faster = run(&[("ta_wh", 6.0), ("ta_sp", 5.0)], &input, None);
        assert_eq!(at(&faster, &times), [false, true, false]);
        let slower = run(&[("ta_wh", 7.0), ("ta_sp", 5.0)], &input, None);
        assert_eq!(at(&slower, &times), [true, false, true]);
    }

    #[test]
    fn a_steady_or_beating_note_is_one_pick() {
        // Two strings a little apart beat against each other, and low notes are slow waves.
        for (hz, other) in [(82.41, 83.4), (41.2, 41.2), (110.0, 113.0), (31.0, 31.0)] {
            let one = notes(&[(0.1, hz, 0.2)], 3.0);
            let two = notes(&[(0.1, other, 0.14)], 3.0);
            let input: Vec<f32> = one.iter().zip(&two).map(|(a, b)| a + b).collect();
            // Every pick would start the time held anew.
            let held = run(&[("ta_wh", 8.0), ("ta_sc", 1.5)], &input, None);
            assert_eq!(at(&held, &[1.5, 1.7, 2.0]), [false, true, true], "{hz} Hz");
        }
    }

    #[test]
    fn held_notes_and_silence_count_their_time() {
        let mut input = notes(&[(0.0, 110.0, 0.3), (0.5, 110.0, 0.3)], 1.8);
        input.extend(silence(2.0));
        let held = run(&[("ta_wh", 8.0), ("ta_sc", 0.8)], &input, None);
        assert_eq!(at(&held, &[0.45, 1.2, 1.4, 2.5]), [false, false, true, false]);
        let silent = run(&[("ta_wh", 9.0), ("ta_sc", 1.0)], &input, None);
        assert_eq!(at(&silent, &[0.5, 1.7, 2.5, 3.5]), [false, false, false, true]);
    }

    #[test]
    fn a_part_of_the_song_comes_round() {
        // The last beat of every two bars, from a beat before the end of the first bar.
        let song = [("ta_wh", 10.0), ("ta_ev", 9.0), ("ta_bt", 5.0)];
        let values = run(&song, &silence(6.0), Some(3.0));
        // Beats 7 and 15 start after two and six seconds.
        assert_eq!(
            at(&values, &[0.2, 1.9, 2.1, 2.4, 2.6, 5.9]),
            [false, false, true, true, false, false]
        );
    }

    #[test]
    fn it_stays_on_as_long_as_asked() {
        let input = notes(&[(0.0, 110.0, 0.3)], 0.2);
        let mut twice = [input.clone(), silence(1.3)].concat();
        twice.extend([input, silence(1.3)].concat());
        let louder = ("ta_lv", -30.0);
        let time = run(&[louder, ("ta_do", 1.0), ("ta_tm", 700.0)], &twice, None);
        assert_eq!(
            at(&time, &[0.1, 0.6, 0.8, 1.6, 2.1, 2.3]),
            [true, true, false, true, true, false]
        );
        // A half note lasts a second.
        let beats = run(&[louder, ("ta_do", 2.0), ("ta_bt", 7.0)], &twice, None);
        assert_eq!(at(&beats, &[0.1, 0.9, 1.1]), [true, true, false]);
        let toggle = run(&[louder, ("ta_do", 3.0)], &twice, None);
        assert_eq!(at(&toggle, &[0.1, 1.4, 1.6, 2.9]), [true, true, false, false]);
    }

    #[test]
    fn changes_wait_for_the_beat_only_while_the_song_plays() {
        let input = [silence(0.1), notes(&[(0.0, 110.0, 0.3)], 0.9)].concat();
        let on_bar = [("ta_lv", -30.0), ("ta_gp", 30.0), ("ta_st", 2.0)];
        // Beat 4 comes after half a second.
        let playing = run(&on_bar, &input, Some(3.0));
        assert_eq!(at(&playing, &[0.2, 0.45, 0.55]), [false, false, true]);
        let stopped = run(&on_bar, &input, None);
        assert_eq!(at(&stopped, &[0.05, 0.2]), [false, true]);
    }

    #[test]
    fn it_is_calm_and_lets_go_slowly_when_asked() {
        let played: Vec<_> = (0..8).map(|i| (i as f32 * 0.25, 110.0, 0.3)).collect();
        let input: Vec<f32> = notes(&played, 2.0)
            .into_iter()
            .enumerate()
            .map(|(i, x)| if i % 12_000 < 4_000 { x } else { 0.0 })
            .collect();
        let changes = |shortest: f32| {
            let settings = [("ta_lv", -20.0), ("ta_gp", 0.0), ("ta_mn", shortest)];
            let values = run(&settings, &input, None);
            values.windows(2).filter(|pair| (pair[0] > 0.5) != (pair[1] > 0.5)).count()
        };
        assert!(changes(1.0) >= 14, "{} changes", changes(1.0));
        assert!(changes(700.0) <= 3, "{} changes", changes(700.0));

        let input = [notes(&[(0.0, 110.0, 0.3)], 0.5), silence(1.5)].concat();
        let fading = run(&[("ta_lv", -40.0), ("ta_gp", 0.0), ("ta_fd", 1_000.0)], &input, None);
        let end = fading.iter().rposition(|value| *value == 1.0).unwrap();
        let half = fading[end + (0.5 * RATE) as usize / BLOCK];
        assert!((half - 0.5).abs() < 0.01, "halfway at {half}");
        assert_eq!(*fading.last().unwrap(), 0.0);
    }

    fn play(params: &EightfoldParams, input: &[f32], buffer: usize) -> Vec<f32> {
        let mut chain = Chain::new(RATE);
        params.attach(chain.publisher(RATE));
        let (mut left, mut right) = (input.to_vec(), input.to_vec());
        for (left, right) in left.chunks_mut(buffer).zip(right.chunks_mut(buffer)) {
            chain.process(&params.settings(120.0), left, right, None);
        }
        left.drain(..chain.latency());
        left
    }

    fn power(samples: &[f32]) -> f32 {
        samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32
    }

    #[test]
    fn effects_change_places_with_the_playing() {
        // A closed low cut in exchange for a closed high cut, so loud notes are lost to one and
        // soft ones to the other.
        let params = with(&[("ta_lv", -20.0), ("fl_on", 0.0), ("fl_lc", 2_000.0), ("eq_on", 1.0)]);
        params.assign(0, Assignment::read("t1>fl_on", 1.0).unwrap());
        params.assign(0, Assignment::read("t1>eq_on", -1.0).unwrap());
        let input = notes(&[(0.0, 110.0, 0.02), (1.0, 110.0, 0.5)], 2.0);
        for buffer in [32, 480, 96_000] {
            let output = play(&params, &input, buffer);
            let loss = |range: std::ops::Range<usize>| {
                power(&output[range.clone()]) / power(&input[range])
            };
            assert!(loss(12_000..40_000) > 0.5, "the soft note passes");
            assert!(loss(52_000..62_000) < 0.01, "the loud note is filtered");
        }
    }

    #[test]
    fn a_layer_plays_or_rests_with_a_trigger() {
        let input = notes(&[(0.0, 110.0, 0.02), (1.0, 110.0, 0.5)], 1.5);
        for (action, soft, loud) in [(0.0, true, true), (1.0, false, true), (2.0, true, false)] {
            let output = play(&with(&[("ta_lv", -20.0), ("ta_ly", action)]), &input, 512);
            let heard = |range: std::ops::Range<usize>| {
                power(&output[range.clone()]) > 0.5 * power(&input[range])
            };
            assert_eq!((heard(12_000..40_000), heard(56_000..68_000)), (soft, loud), "{action}");
        }
        // The other layers keep their own.
        let both = with(&[("ta_lv", -20.0), ("ta_ly", 1.0), ("l2_ly_on", 1.0)]);
        let output = play(&both, &input, 512);
        assert!(power(&output[12_000..40_000]) > 0.5 * power(&input[12_000..40_000]));
    }

    #[test]
    fn watching_changes_nothing_that_is_heard() {
        let params = with(&[("dr_on", 1.0)]);
        let input = notes(&[(0.0, 110.0, 0.3)], 0.5);
        let mut chain = Chain::new(RATE);
        params.attach(chain.publisher(RATE));
        let mut settings = params.settings(120.0);
        settings.watched = Some(0);
        let (mut left, mut right) = (input.clone(), input.clone());
        let levels = chain.process(&settings, &mut left, &mut right, None);
        left.drain(..chain.latency());
        assert!(left == play(&params, &input, input.len()));
        let sight = levels.triggers.unwrap()[0];
        assert!(sight.on && sight.now.unwrap() > -25.0 && sight.last.unwrap() > -13.0, "{sight:?}");
    }
}
