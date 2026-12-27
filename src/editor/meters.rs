use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};

use egui::{Align2, Rect, Ui, pos2, vec2};
use nice_plug::prelude::AtomicF32;

use super::spectrum::{Scope, Spectrum};
use super::theme;
use crate::cost;
use crate::dsp::chain::Levels;
use crate::dsp::modulation::{Source, Values};
use crate::dsp::report::{FAR_DB, TARGET_DB};
use crate::dsp::timing::TimingControl;
use crate::dsp::triggers::{Sight, TRIGGERS};
use crate::dsp::{LAYERS, Reduction, Stage, gain_to_db};
use crate::guard::MOST_LOAD;
use crate::params::{EffectParams, Link, SuiteParams};
use crate::takes::tabber::TabControl;

/// While the gain is set by playing: samples in a piece, about 50 ms, and how many as loud have to come.
/// A picked note is as good as at its loudest for three or four, so it takes two of them.
const PIECE: usize = 2_400;
const HARD_PIECES: usize = 6;
/// Quieter than this (-60 dB) the sidechain is silent, and it counts as such after this many
/// seconds.
const SIDECHAIN_FLOOR: f32 = 1e-3;
const SIDECHAIN_GAP: f32 = 3.0;
const FLOOR_DB: f32 = -60.0;
const GATE_FLOOR_DB: f32 = -90.0;
const REDUCTION_RANGE_DB: f32 = 20.0;
/// How fast the bars fall back.
const FALL_DB_PER_SECOND: f32 = 40.0;
/// How long the processor load takes to settle, so that it can be read.
const LOAD_SECONDS: f32 = 0.5;
/// How long a stretch of sound that took too long stays in sight.
const WORST_SECONDS: f32 = 2.0;
/// Hosts need the rest for everything else in the project.
const HIGH_LOAD: f32 = 0.6;

/// Peaks on their way from the audio thread to the window.
#[derive(Default)]
pub struct Meters {
    /// The instrument as the effects get it.
    input: AtomicF32,
    output: [AtomicF32; 2],
    limiter: AtomicF32,
    /// The loudest sample of the sidechain.
    sidechain: AtomicF32,
    /// The gate and the compressor of each layer.
    layers: [[AtomicF32; 2]; LAYERS],
    gates_heard: [AtomicF32; LAYERS],
    /// The latest note in hertz, or zero for none.
    pub(super) pitch: AtomicF32,
    tuning: AtomicBool,
    /// Whether the page for playing is in sight, which has a tuner and the input level.
    playing: AtomicBool,
    /// How many sounds forward or back a pedal asked for.
    steps: AtomicI32,
    /// The place of the favourite a pedal asked for last, from 1, or 0.
    favourite: AtomicUsize,
    /// The tempo of the playing while it is followed, or zero for none yet.
    tempo: AtomicF32,
    silenced: AtomicBool,
    /// Whether the effects take too long. See [`Guard`](crate::guard::Guard).
    pub strained: AtomicBool,
    pub scope: Scope,
    pub timing: TimingControl,
    pub tab: TabControl,
    /// Whether a layer is about to get a new sound.
    changing: [AtomicBool; LAYERS],
    /// The share of the time there is that the audio thread needs, on average and at most.
    load: AtomicF32,
    worst_load: AtomicF32,
    listening: AtomicBool,
    /// The loudest pieces of what came in since the window began to listen, the loudest first. Only
    /// the last of them counts, as a bump against the guitar is loud but over at once.
    loudest: [AtomicF32; HARD_PIECES],
    /// The peak of the piece that is coming in, and how many samples of it are there.
    piece: (AtomicF32, AtomicUsize),
    /// The number of the layer whose sources are in sight, from 1, or 0.
    watched: AtomicUsize,
    /// The layer whose sound is compared and which of the two is heard, from 1, or 0.
    compared: AtomicUsize,
    /// Whether the two are equally loud by now.
    matched: AtomicBool,
    triggers: [SightMeter; TRIGGERS],
    sources: [AtomicF32; Source::ALL.len()],
}

/// A [`Sight`], with NaN for none.
#[derive(Default)]
struct SightMeter {
    now: AtomicF32,
    last: AtomicF32,
    on: AtomicBool,
}

impl Meters {
    /// The layer whose sources the window shows. Those that move nothing listen only then.
    pub fn watched(&self) -> Option<usize> {
        self.watched.load(Ordering::Relaxed).checked_sub(1)
    }

    pub(super) fn watch(&self, layer: Option<usize>) {
        let number = layer.map_or(0, |layer| layer + 1);
        if self.watched.swap(number, Ordering::Relaxed) != number {
            self.show_triggers(&Default::default());
            self.show_sources(&Default::default());
        }
    }

    /// The layer with two versions of its sound, and which of them is heard.
    pub fn compared(&self) -> Option<(usize, usize)> {
        let number = self.compared.load(Ordering::Relaxed).checked_sub(1)?;
        Some((number / 2, number % 2))
    }

    pub(super) fn compare(&self, playing: Option<(usize, usize)>) {
        let number = playing.map_or(0, |(layer, side)| 2 * layer + side + 1);
        self.compared.store(number, Ordering::Relaxed);
    }

    pub fn show_matched(&self, is_matched: bool) {
        self.matched.store(is_matched, Ordering::Relaxed);
    }

    pub(super) fn is_matched(&self) -> bool {
        self.matched.load(Ordering::Relaxed)
    }

    fn show_triggers(&self, sights: &[Sight; TRIGGERS]) {
        for (meter, sight) in self.triggers.iter().zip(sights) {
            meter.now.store(sight.now.unwrap_or(f32::NAN), Ordering::Relaxed);
            meter.last.store(sight.last.unwrap_or(f32::NAN), Ordering::Relaxed);
            meter.on.store(sight.on, Ordering::Relaxed);
        }
    }

    fn show_sources(&self, values: &Values) {
        for (meter, value) in self.sources.iter().zip(values) {
            meter.store(*value, Ordering::Relaxed);
        }
    }

    /// Where a source of the watched layer is now.
    pub(super) fn source(&self, source: Source) -> f32 {
        self.sources[source as usize].load(Ordering::Relaxed)
    }

    pub(super) fn trigger(&self, index: usize) -> Sight {
        let SightMeter { now, last, on } = &self.triggers[index];
        let read = |meter: &AtomicF32| Some(meter.load(Ordering::Relaxed)).filter(|x| !x.is_nan());
        Sight { now: read(now), last: read(last), on: on.load(Ordering::Relaxed) }
    }

    /// Says that a layer gets a new sound. Must come before the sound itself.
    pub(super) fn change_sound(&self, layer: usize) {
        self.changing[layer].store(true, Ordering::Relaxed);
    }

    /// The layers that get a new sound since this was last asked, for the audio thread.
    pub fn changing(&self) -> impl Iterator<Item = usize> {
        (0..LAYERS).filter(|layer| self.changing[*layer].swap(false, Ordering::Relaxed))
    }

    pub fn hear_sidechain(&self, sound: [&[f32]; 2]) {
        let peak = sound.into_iter().flatten().fold(0.0f32, |most, x| most.max(x.abs()));
        self.sidechain.fetch_max(peak, Ordering::Relaxed);
    }

    pub fn step_sound(&self, forward: bool) {
        self.steps.fetch_add(if forward { 1 } else { -1 }, Ordering::Relaxed);
    }

    /// How many sounds to go on by since this was last asked.
    pub(super) fn take_steps(&self) -> i32 {
        self.steps.swap(0, Ordering::Relaxed)
    }

    pub fn ask_favourite(&self, place: usize) {
        self.favourite.store(place + 1, Ordering::Relaxed);
    }

    pub(super) fn take_favourite(&self) -> Option<usize> {
        self.favourite.swap(0, Ordering::Relaxed).checked_sub(1)
    }

    /// Whether the tuner is switched on. It starts off, and costs nothing while it is.
    pub fn is_tuning(&self) -> bool {
        self.tuning.load(Ordering::Relaxed)
    }

    pub(super) fn toggle_tuner(&self) {
        self.tuning.fetch_xor(true, Ordering::Relaxed);
    }

    pub(super) fn show_play(&self, is_shown: bool) {
        self.playing.store(is_shown, Ordering::Relaxed);
    }

    /// Whether the window shows how loud the input is.
    pub fn shows_input(&self) -> bool {
        self.playing.load(Ordering::Relaxed)
    }

    /// Whether a pitch is wanted, by the tuner or the page for playing.
    pub fn shows_pitch(&self) -> bool {
        self.is_tuning() || self.playing.load(Ordering::Relaxed)
    }

    /// Takes in the instrument, with the gain it reaches the effects at.
    pub fn raise_input(&self, left: &[f32], right: &[f32], gain: f32) {
        let samples = left.iter().chain(right).map(|sample| sample.abs());
        let peak = samples.filter(|sample| sample.is_finite()).fold(0.0, f32::max);
        self.input.fetch_max(gain * peak, Ordering::Relaxed);
    }

    pub fn show_tempo(&self, tempo: Option<f32>) {
        self.tempo.store(tempo.unwrap_or(0.0), Ordering::Relaxed);
    }

    pub(super) fn tempo(&self) -> Option<f32> {
        Some(self.tempo.load(Ordering::Relaxed)).filter(|tempo| *tempo > 0.0)
    }

    /// Whether nothing should be heard, for tuning.
    pub fn is_silenced(&self) -> bool {
        self.silenced.load(Ordering::Relaxed)
    }

    pub(super) fn silence(&self, silenced: bool) {
        self.silenced.store(silenced, Ordering::Relaxed);
    }

    pub fn show_pitch(&self, hz: Option<f32>) {
        self.pitch.store(hz.unwrap_or(0.0), Ordering::Relaxed);
    }

    /// For the audio thread, which is the only one to call it: how many seconds it took to make so
    /// many seconds of sound.
    pub fn measure_load(&self, taken: f32, sound: f32) {
        let load = taken / sound;
        let before = self.load.load(Ordering::Relaxed);
        let settled = 1.0 - (-sound / LOAD_SECONDS).exp();
        self.load.store(before + (load - before) * settled, Ordering::Relaxed);
        self.worst_load.fetch_max(load, Ordering::Relaxed);
    }

    /// Whether the window wants to know how loud the input gets. That costs nothing otherwise.
    pub fn is_listening(&self) -> bool {
        self.listening.load(Ordering::Relaxed)
    }

    pub(super) fn listen(&self, on: bool) {
        self.loudest.iter().for_each(|peak| peak.store(0.0, Ordering::Relaxed));
        self.piece.0.store(0.0, Ordering::Relaxed);
        self.piece.1.store(0, Ordering::Relaxed);
        self.listening.store(on, Ordering::Relaxed);
    }

    /// Takes in what the instrument sends, before any gain.
    pub fn hear(&self, left: &[f32], right: &[f32]) {
        let samples = left.iter().chain(right).map(|sample| sample.abs());
        let peak = samples.filter(|sample| sample.is_finite()).fold(0.0, f32::max);
        let mut peak = self.piece.0.load(Ordering::Relaxed).max(peak);
        let count = self.piece.1.load(Ordering::Relaxed) + left.len();
        if count < PIECE {
            self.piece.0.store(peak, Ordering::Relaxed);
            self.piece.1.store(count, Ordering::Relaxed);
            return;
        }
        self.piece.0.store(0.0, Ordering::Relaxed);
        self.piece.1.store(0, Ordering::Relaxed);
        for place in &self.loudest {
            let before = place.load(Ordering::Relaxed);
            if peak > before {
                place.store(peak, Ordering::Relaxed);
                peak = before;
            }
        }
    }

    /// How loud hard playing is, or 0 until there was enough of it.
    pub(super) fn loudest(&self) -> f32 {
        self.loudest[HARD_PIECES - 1].load(Ordering::Relaxed)
    }

    /// Keeps the highest value until the window has shown it.
    pub fn raise(&self, levels: &Levels) {
        let [left, right] = &self.output;
        for (meter, value) in [
            (left, levels.output_peak[0]),
            (right, levels.output_peak[1]),
            (&self.limiter, levels.limiter_db),
        ] {
            meter.fetch_max(value, Ordering::Relaxed);
        }
        for ([gate, compressor], most) in self.layers.iter().zip(&levels.layers) {
            gate.fetch_max(most.gate_db, Ordering::Relaxed);
            compressor.fetch_max(most.compressor_db, Ordering::Relaxed);
        }
        for (meter, most) in self.gates_heard.iter().zip(&levels.layers) {
            meter.fetch_max(most.gate_heard, Ordering::Relaxed);
        }
        if let Some(sights) = &levels.triggers {
            self.show_triggers(sights);
        }
        if let Some(values) = &levels.sources {
            self.show_sources(values);
        }
    }
}

/// The bars as currently drawn.
pub struct Bars {
    input_db: f32,
    output_db: [f32; 2],
    /// What the first gate of each layer listens to.
    gates_db: [f32; LAYERS],
    /// The same of copies, by where they are in memory.
    copied_gates_db: Vec<(usize, f32)>,
    pub limiter_db: f32,
    /// For how many seconds there was no sound on the sidechain.
    without_sidechain: f32,
    layers: [Reduction; LAYERS],
    /// By where the copy is in memory.
    copies: Vec<(usize, f32)>,
    load: f32,
    /// Zero while no sound is being made.
    worst_load: f32,
    pub is_strained: bool,
    pub spectrum: Spectrum,
}

impl Default for Bars {
    fn default() -> Self {
        Self {
            input_db: FLOOR_DB,
            output_db: [FLOOR_DB; 2],
            gates_db: [GATE_FLOOR_DB; LAYERS],
            copied_gates_db: Vec::new(),
            limiter_db: 0.0,
            without_sidechain: SIDECHAIN_GAP,
            layers: Default::default(),
            copies: Vec::new(),
            load: 0.0,
            worst_load: 0.0,
            is_strained: false,
            spectrum: Spectrum::default(),
        }
    }
}

impl Bars {
    pub fn update(&mut self, meters: &Meters, params: &SuiteParams, seconds: f32) {
        let fall = FALL_DB_PER_SECOND * seconds;
        let take = |meter: &AtomicF32| meter.swap(0.0, Ordering::Relaxed);
        self.input_db = gain_to_db(take(&meters.input)).max(self.input_db - fall).max(FLOOR_DB);
        for (bar, meter) in self.output_db.iter_mut().zip(&meters.output) {
            *bar = gain_to_db(take(meter)).max(*bar - fall).max(FLOOR_DB);
        }
        for (bar, [gate, compressor]) in self.layers.iter_mut().zip(&meters.layers) {
            bar.gate_db = take(gate).max(bar.gate_db - fall).max(0.0);
            bar.compressor_db = take(compressor).max(bar.compressor_db - fall).max(0.0);
        }
        let is_silent = take(&meters.sidechain) < SIDECHAIN_FLOOR;
        self.without_sidechain = if is_silent { self.without_sidechain + seconds } else { 0.0 };
        self.limiter_db = take(&meters.limiter).max(self.limiter_db - fall).max(0.0);
        for (bar, meter) in self.gates_db.iter_mut().zip(&meters.gates_heard) {
            *bar = gain_to_db(take(meter)).max(*bar - fall).max(GATE_FLOOR_DB);
        }
        let gates_before = std::mem::take(&mut self.copied_gates_db);
        let before = std::mem::take(&mut self.copies);
        for copy in (0..LAYERS).flat_map(|layer| params.copies(layer)) {
            let key = Arc::as_ptr(&copy.knobs) as usize;
            if let EffectParams::Gate(own) = &*copy.knobs {
                let shown = gates_before.iter().find(|(of, _)| *of == key);
                let shown = shown.map_or(GATE_FLOOR_DB, |(_, db)| *db - fall);
                let now = gain_to_db(take(&own.heard)).max(shown).max(GATE_FLOOR_DB);
                self.copied_gates_db.push((key, now));
            }
            if let Some(most) = copy.knobs.reduction_db() {
                let shown = before.iter().find(|(of, _)| *of == key).map_or(0.0, |(_, db)| *db);
                self.copies.push((key, take(most).max(shown - fall).max(0.0)));
            }
        }
        self.spectrum.update(&meters.scope, seconds);
        self.is_strained = meters.strained.load(Ordering::Relaxed);
        self.load = meters.load.load(Ordering::Relaxed);
        self.worst_load =
            take(&meters.worst_load).max(self.worst_load - seconds / WORST_SECONDS).max(0.0);
    }

    /// Whether there was sound on the sidechain lately. Someone talking takes a breath.
    pub fn hears_sidechain(&self) -> bool {
        self.without_sidechain < SIDECHAIN_GAP
    }

    /// How far an effect turns the sound down, if it is one that does.
    pub fn reduction(&self, layer: usize, link: &Link) -> Option<f32> {
        match link {
            Link::First(Stage::Gate) => Some(self.layers[layer].gate_db),
            Link::First(Stage::Compressor) => Some(self.layers[layer].compressor_db),
            Link::First(_) => None,
            Link::Copy(knobs) => {
                let key = Arc::as_ptr(knobs) as usize;
                self.copies.iter().find(|(of, _)| *of == key).map(|(_, db)| *db)
            }
        }
    }

    /// How loud what a gate listens to is.
    pub fn gate_heard(&self, layer: usize, link: &Link) -> f32 {
        match link {
            Link::First(_) => self.gates_db[layer],
            Link::Copy(knobs) => {
                let key = Arc::as_ptr(knobs) as usize;
                let own = self.copied_gates_db.iter().find(|(of, _)| *of == key);
                own.map_or(GATE_FLOOR_DB, |(_, db)| *db)
            }
        }
    }

    /// Whether something that costs this much most likely fits on top of all that plays, going by the
    /// load it causes now.
    pub fn has_room_for(&self, params: &SuiteParams, more: f32) -> bool {
        if self.is_strained {
            return false;
        }
        let playing = cost::of_all(params);
        let load = if self.worst_load > 0.0 && !params.bypass.value() {
            // Small loads vary too much to tell more than this about how fast the computer is.
            let speed = (100.0 * self.load / playing).clamp(0.3, 10.0);
            100.0 * self.load + more * speed
        } else {
            // Without sound there is no telling, so it counts as the one the costs are from.
            playing + more
        };
        load < 100.0 * MOST_LOAD
    }

    /// The processor load, red when a stretch of sound took dangerously long.
    pub fn draw_load(&self, ui: &Ui, rect: Rect) {
        let playing = self.worst_load > 0.0;
        let text = if playing { format!("CPU {:.0}%", 100.0 * self.load) } else { "CPU -".into() };
        let high = self.worst_load.max(self.load) > HIGH_LOAD;
        let color = if high { theme::WARNING } else { theme::TEXT_WEAK };
        let place = rect.right_center();
        ui.painter().text(place, Align2::RIGHT_CENTER, text, theme::small(), color);
        let bar =
            Rect::from_center_size(pos2(rect.left() + 25.0, rect.center().y), vec2(50.0, 5.0));
        ui.painter().rect_filled(bar, 1.0, theme::TRACK);
        if playing {
            let filled = vec2(bar.width() * self.load.min(1.0), bar.height());
            ui.painter().rect_filled(Rect::from_min_size(bar.min, filled), 1.0, color);
        }
    }

    pub fn are_moving(&self) -> bool {
        self.output_db.iter().any(|db| *db > FLOOR_DB)
            || self.input_db > FLOOR_DB
            || self.limiter_db > 0.0
            || self.worst_load > 0.0
            || self.copies.iter().any(|(_, db)| *db > 0.0)
            || self.layers.iter().any(|layer| layer.gate_db > 0.0 || layer.compressor_db > 0.0)
    }

    /// With a mark where hard picking should reach, and red once it is far above.
    pub fn draw_input(&self, ui: &Ui, bar: Rect) {
        let share = |db: f32| (1.0 - db / FLOOR_DB).clamp(0.0, 1.0);
        let is_loud = self.input_db > TARGET_DB + FAR_DB;
        let color = if is_loud { theme::WARNING } else { theme::ACCENT };
        ui.painter().rect_filled(bar, 2.0, theme::TRACK);
        let filled = vec2(bar.width() * share(self.input_db), bar.height());
        ui.painter().rect_filled(Rect::from_min_size(bar.min, filled), 2.0, color);
        let mark = pos2(bar.left() + bar.width() * share(TARGET_DB), bar.center().y);
        let mark = Rect::from_center_size(mark, vec2(2.0, bar.height() + 8.0));
        ui.painter().rect_filled(mark, 0.0, theme::TEXT);
    }

    /// Left above right, turning red once the output would clip.
    pub fn draw_output(&self, ui: &Ui, rect: Rect) {
        for (index, db) in self.output_db.iter().enumerate() {
            let top = rect.top() + index as f32 * (rect.height() + 2.0) / 2.0;
            let bar = Rect::from_min_size(
                pos2(rect.left(), top),
                vec2(rect.width(), (rect.height() - 2.0) / 2.0),
            );
            let color = if *db > 0.0 { theme::WARNING } else { theme::ACCENT };
            ui.painter().rect_filled(bar, 1.0, theme::TRACK);
            let share = (1.0 - db / FLOOR_DB).clamp(0.0, 1.0);
            let filled = Rect::from_min_size(bar.min, vec2(bar.width() * share, bar.height()));
            ui.painter().rect_filled(filled, 1.0, color);
        }
    }
}

pub fn fill_reduction(ui: &Ui, bar: Rect, db: f32) {
    ui.painter().rect_filled(bar, 1.0, theme::TRACK);
    let share = (db / REDUCTION_RANGE_DB).min(1.0);
    let filled =
        Rect::from_min_max(pos2(bar.right() - bar.width() * share, bar.top()), bar.right_bottom());
    ui.painter().rect_filled(filled, 1.0, theme::WARNING);
}

/// Grows from the right, the way gain reduction pulls a level down.
pub fn draw_reduction(ui: &Ui, rect: Rect, db: f32) {
    let (text, bar) = rect.split_left_right_at_fraction(0.6);
    fill_reduction(ui, Rect::from_center_size(bar.center(), vec2(bar.width(), 5.0)), db);
    if db >= 0.1 {
        ui.painter().text(
            text.right_center() - vec2(5.0, 0.0),
            Align2::RIGHT_CENTER,
            format!("-{db:.1} dB"),
            theme::small(),
            theme::TEXT_WEAK,
        );
    }
}
