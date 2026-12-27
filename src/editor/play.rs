//! The page for playing: the sound, the few knobs that matter most for it, the tuner and the level
//! of the guitar.

use std::cell::Cell;

use egui::{Align2, FontId, Id, Pos2, Rect, Sense, Ui, Vec2, pos2, vec2};
use nice_plug::prelude::FloatParam;

use super::cards::CARD_HEIGHT;
use super::chain::color_of;
use super::controls::{Control, Hand, KNOB_SIZE, Kind, Origin, Panel, text_button};
use super::meters::{Bars, Meters};
use super::tuner::{Needle, TunerPage};
use super::{GAP, help, level, theme};
use crate::cost;
use crate::dsp::Stage;
use crate::dsp::modulation::Source;
use crate::modulation::source_name;
use crate::params::{Link, SuiteParams, stage_name};

/// How many knobs there are beside the level of the sound.
const MOST_KNOBS: usize = 7;
const KNOB_SCALE: f32 = 1.5;
const NAME_HEIGHT: f32 = 130.0;
const LEVEL_HEIGHT: f32 = 150.0;
const INPUT_WIDTH: f32 = 380.0;

/// The knobs worth having at hand, by the labels on the cards, the most important first. Those of
/// effects that don't play are passed over, so every sound gets the ones that fit it.
const MAIN: &[(Stage, &str)] = &[
    (Stage::Amp, "Gain"),
    (Stage::Drive, "Drive"),
    (Stage::Acoustic, "Body"),
    (Stage::Vocoder, "Clarity"),
    (Stage::Pitch, "Mix"),
    (Stage::Pitch, "1 down"),
    (Stage::Autotune, "Speed"),
    (Stage::Sustainer, "Sustain"),
    (Stage::Wah, "Position"),
    (Stage::Wah, "Sensitivity"),
    (Stage::Swell, "Attack"),
    (Stage::Reverb, "Mix"),
    (Stage::Delay, "Mix"),
    (Stage::Modulator, "Mix"),
    (Stage::Tremolo, "Depth"),
    (Stage::Amp, "Treble"),
    (Stage::Amp, "Bass"),
    (Stage::Amp, "Mid"),
    (Stage::Drive, "Tone"),
    (Stage::Acoustic, "Tone"),
    (Stage::Reverb, "Decay"),
    (Stage::Delay, "Feedback"),
    (Stage::Modulator, "Depth"),
    (Stage::Gate, "Threshold"),
    (Stage::Compressor, "Threshold"),
    (Stage::Eq, "Low"),
    (Stage::Eq, "High"),
    (Stage::Width, "Width"),
];

/// The effects with knobs in sight, in the order they play, each with the labels of those knobs.
/// Only the first of each kind that plays counts.
fn main_knobs(params: &SuiteParams, layer: usize, most: usize) -> Vec<(Link, Vec<&'static str>)> {
    let heard = cost::playing(params);
    let is_heard = |link: &Link| heard.iter().any(|(of, other, _)| *of == layer && other == link);
    let links = params.links(layer).into_iter().filter(is_heard);
    let mut effects: Vec<(Link, Vec<&'static str>)> = Vec::new();
    for link in links {
        if effects.iter().all(|(other, _)| other.stage() != link.stage()) {
            effects.push((link, Vec::new()));
        }
    }
    let mut left = most;
    for (stage, label) in MAIN {
        let Some((link, labels)) = effects.iter_mut().find(|(link, _)| link.stage() == *stage)
        else {
            continue;
        };
        let face = link.face(&params.layers[layer]);
        let works = face.knobs.iter().any(|knob| knob.label == *label);
        if left > 0 && works && !face.idle.contains(label) {
            labels.push(label);
            left -= 1;
        }
    }
    effects.retain(|(_, labels)| !labels.is_empty());
    effects
}

/// The macros that move something, which are the knobs someone made for the sound.
fn used_macros<'a>(params: &'a SuiteParams, layer: usize) -> Vec<(Source, Control<'a>)> {
    let assignments = params.assignments(layer);
    let macros = Source::ALL.into_iter().skip(Source::Macro1 as usize).zip(params.macros.all());
    let used = macros.filter(|(source, _)| assignments.iter().any(|own| own.source == *source));
    let control = |(source, knob): (Source, &'a FloatParam)| {
        let label = source_name(source);
        (source, Control { label, setting: knob.into(), origin: Origin::Minimum })
    };
    used.map(control).take(MOST_KNOBS).collect()
}

/// What the page shows of the rest of the window.
pub struct Sight<'a> {
    pub layer: usize,
    pub meters: &'a Meters,
    pub bars: &'a Bars,
    pub needle: &'a Needle,
    pub tuner: &'a TunerPage,
    /// The name of the sound, and what it is for.
    pub name: &'a str,
    pub about: &'a str,
    /// Whether all the levels are shown in place of the knobs.
    pub levels: &'a Cell<bool>,
    pub is_limited: bool,
}

/// Returns whether the name was clicked, to choose another sound. With the levels open there is only
/// the name, in the first of three rows.
pub fn draw(ui: &Ui, hand: Hand, sight: &Sight, page: Rect) -> bool {
    if sight.levels.get() {
        let name = page.with_max_y(page.top() + CARD_HEIGHT);
        let is_clicked = draw_name(ui, hand, sight, name);
        draw_levels_button(ui, hand, sight, name.right_top() + vec2(-14.0, 12.0));
        return is_clicked;
    }
    let (name, rest) = page.split_top_bottom_at_y(page.top() + NAME_HEIGHT);
    let (knobs, bottom) = rest.split_top_bottom_at_y(rest.bottom() - LEVEL_HEIGHT);
    let knobs = knobs.shrink2(vec2(0.0, GAP));
    let (tuner, input) = bottom.split_left_right_at_x(bottom.right() - INPUT_WIDTH);
    let is_clicked = draw_name(ui, hand, sight, name);
    draw_knobs(ui, hand, sight.layer, knobs);
    sight.tuner.draw_small(ui, sight.needle, tuner.with_max_x(tuner.right() - GAP));
    draw_input(ui, hand, sight, input);
    is_clicked
}

fn draw_name(ui: &Ui, hand: Hand, sight: &Sight, rect: Rect) -> bool {
    let response = ui.interact(rect, Id::unique("playing sound"), Sense::click());
    let hint = "The sound. Click to choose another or save your own.";
    hand.notes.point(&response, Kind::Button, "Sound", hint);
    let painter = ui.painter();
    let fill = if response.hovered() { theme::RAISED } else { theme::CARD };
    painter.rect_filled(rect, theme::CORNER, fill);
    let mut job = egui::text::LayoutJob::simple_singleline(
        sight.name.to_owned(),
        FontId::proportional(46.0),
        theme::TEXT,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 40.0);
    let galley = painter.layout_job(job);
    let place = pos2(rect.center().x, rect.top() + 0.42 * rect.height());
    painter.galley(place - galley.size() / 2.0, galley, theme::TEXT);
    let place = pos2(rect.center().x, rect.bottom() - 28.0);
    let font = theme::heading();
    painter.text(place, Align2::CENTER_CENTER, sight.about, font, theme::TEXT_WEAK);
    response.clicked()
}

fn draw_knobs(ui: &Ui, hand: Hand, layer: usize, rect: Rect) {
    let params = hand.params;
    ui.painter().rect_filled(rect, theme::CORNER, theme::CARD);
    let macros = used_macros(params, layer);
    let effects = main_knobs(params, layer, MOST_KNOBS - macros.len());
    let count = macros.len() + effects.iter().map(|(_, labels)| labels.len()).sum::<usize>() + 1;
    let place = rect.width() / (MOST_KNOBS + 1) as f32;
    let size = KNOB_SCALE * KNOB_SIZE;
    let mut middle = pos2(rect.center().x - 0.5 * (count - 1) as f32 * place, rect.center().y);
    let mut next = |title: &str, color| {
        let knob = Rect::from_center_size(middle + vec2(0.0, 12.0), size);
        let above = pos2(middle.x, knob.top() - 12.0);
        ui.painter().text(above, Align2::CENTER_CENTER, title, theme::heading(), color);
        middle.x += place;
        knob
    };

    hand.notes.help.set(Some(&help::MACROS));
    for (source, control) in macros {
        let panel = Panel { ui, hand, color: theme::MOTION, on: true };
        let hint = help::MACROS.control(source_name(source));
        panel.knob(next("Macro", theme::MOTION), control, hint, None);
    }
    for (link, labels) in &effects {
        let (stage, face) = (link.stage(), link.face(&params.layers[layer]));
        let (color, help) = (color_of(stage), help::of(stage));
        let hand = Hand { for_copy: link.is_copy(), ..hand };
        let panel = Panel { ui, hand, color, on: true };
        let moves = params.moves(layer, link);
        hand.notes.help.set(Some(help));
        for knob in face.knobs.iter().filter(|knob| labels.contains(&knob.label)) {
            let moves = moves.iter().find(|moves| knob.setting.is(moves.param));
            let place = next(stage_name(stage), color);
            panel.knob(place, *knob, help.control(knob.label), moves);
        }
    }
    hand.notes.help.set(Some(&help::TRIM));
    let panel = Panel { ui, hand, color: theme::ACCENT, on: true };
    let label = "Sound level";
    let setting = (&params.layers[layer].mix.level).into();
    let control = Control { label, setting, origin: Origin::Minimum };
    panel.knob(next("Level", theme::ACCENT), control, help::TRIM.control(label), None);
    hand.notes.help.set(None);
}

fn draw_input(ui: &Ui, hand: Hand, sight: &Sight, rect: Rect) {
    ui.painter().rect_filled(rect, theme::CORNER, theme::CARD);
    let inside = rect.shrink2(vec2(20.0, 14.0));
    ui.painter().text(
        inside.left_top(),
        Align2::LEFT_TOP,
        "Input",
        theme::heading(),
        theme::TEXT_WEAK,
    );
    draw_levels_button(ui, hand, sight, inside.right_top() - vec2(0.0, 2.0));
    let bar = Rect::from_min_size(inside.min + vec2(0.0, 28.0), vec2(inside.width(), 14.0));
    sight.bars.draw_input(ui, bar);
    let over = ui.rect_contains_pointer(bar);
    let hint = "How loud your guitar reaches the effects. Your hardest picking should come up to \
                the mark.";
    hand.notes.note(bar, over, Kind::Button, "Input level", hint, None);
    let below = Rect::from_min_max(pos2(inside.left(), bar.bottom() + 16.0), inside.max);
    let place = Rect::from_center_size(below.center(), Vec2::new(200.0, 62.0));
    level::draw(ui, hand, place, sight.meters, &hand.params.trim.gain);
}

/// Opens or closes the levels, with its right top corner at `corner`.
fn draw_levels_button(ui: &Ui, hand: Hand, sight: &Sight, corner: Pos2) {
    let is_open = sight.levels.get();
    let size = vec2(100.0, 20.0);
    let rect = Rect::from_min_size(corner - vec2(size.x, 0.0), size);
    let (label, hint) = if is_open {
        ("Close levels", "Back to the knobs and the tuner.")
    } else {
        ("All levels", "Input, output, the automatic level and the limiter at the end.")
    };
    let response = text_button(ui, rect, Id::unique("levels"), label);
    hand.notes.point(&response, Kind::Button, label, hint);
    if !is_open && sight.is_limited {
        ui.painter().circle_filled(rect.right_top() + vec2(-6.0, 5.0), 2.0, theme::ACCENT);
    }
    if response.clicked() {
        sight.levels.set(!is_open);
    }
}

#[cfg(test)]
mod tests {
    use nice_plug::prelude::Param;

    use super::*;

    fn labels(params: &SuiteParams) -> Vec<(Stage, &'static str)> {
        let effects = main_knobs(params, 0, MOST_KNOBS);
        let all = effects
            .into_iter()
            .flat_map(|(link, labels)| labels.into_iter().map(move |label| (link.stage(), label)));
        all.collect()
    }

    fn switch(params: &SuiteParams, stage: Stage, on: bool) {
        let value = f32::from(u8::from(on));
        // SAFETY: the parameters are alive and used on one thread.
        unsafe { params.layers[0].switch(stage).as_ptr()._internal_set_normalized_value(value) };
    }

    #[test]
    fn only_what_plays_has_knobs_and_the_amp_comes_first() {
        let params = SuiteParams::default();
        for stage in Stage::ALL {
            switch(&params, stage, false);
        }
        assert!(labels(&params).is_empty());
        switch(&params, Stage::Reverb, true);
        assert_eq!(labels(&params).len(), 2);
        for stage in Stage::ALL {
            switch(&params, stage, true);
        }
        let all = labels(&params);
        assert_eq!(all.len(), MOST_KNOBS);
        assert!(all.contains(&(Stage::Amp, "Gain")));
    }

    #[test]
    fn every_effect_has_the_knobs_by_these_names() {
        // Those that only some of its types or modes have.
        let sometimes =
            [(Stage::Pitch, "1 down"), (Stage::Wah, "Position"), (Stage::Wah, "Sensitivity")];
        let params = SuiteParams::default();
        for (stage, label) in MAIN.iter().filter(|main| !sometimes.contains(main)) {
            let link = Link::First(*stage);
            let face = link.face(&params.layers[0]);
            assert!(face.knobs.iter().any(|knob| knob.label == *label), "{label}");
        }
        for (stage, label) in MAIN {
            assert!(!help::of(*stage).control(label).is_empty(), "{label} has no help");
        }
    }
}
