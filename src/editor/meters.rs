use std::sync::atomic::{AtomicBool, Ordering};

use egui::{Align2, Rect, Ui, pos2, vec2};
use nice_plug::prelude::AtomicF32;

use super::theme;
use crate::dsp::chain::Levels;
use crate::dsp::{LAYERS, Reduction, gain_to_db};

const FLOOR_DB: f32 = -60.0;
const REDUCTION_RANGE_DB: f32 = 20.0;
/// How fast the bars fall back.
const FALL_DB_PER_SECOND: f32 = 40.0;

/// Peaks on their way from the audio thread to the window.
#[derive(Default)]
pub struct Meters {
    output: [AtomicF32; 2],
    limiter: AtomicF32,
    /// The gate and the compressor of each layer.
    layers: [[AtomicF32; 2]; LAYERS],
    /// The latest note in hertz, or zero for none.
    pub(super) pitch: AtomicF32,
    tuning: AtomicBool,
    listening: AtomicBool,
    /// The loudest sample that came in since the window began to listen for one.
    loudest: AtomicF32,
}

impl Meters {
    /// Whether the tuner is switched on. It starts off, and costs nothing while it is.
    pub fn is_tuning(&self) -> bool {
        self.tuning.load(Ordering::Relaxed)
    }

    pub(super) fn toggle_tuner(&self) {
        self.tuning.fetch_xor(true, Ordering::Relaxed);
    }

    pub fn show_pitch(&self, hz: Option<f32>) {
        self.pitch.store(hz.unwrap_or(0.0), Ordering::Relaxed);
    }

    /// Whether the window wants to know how loud the input gets. That costs nothing otherwise.
    pub fn is_listening(&self) -> bool {
        self.listening.load(Ordering::Relaxed)
    }

    pub(super) fn listen(&self, on: bool) {
        self.loudest.store(0.0, Ordering::Relaxed);
        self.listening.store(on, Ordering::Relaxed);
    }

    /// Takes in what the instrument sends, before any gain.
    pub fn hear(&self, left: &[f32], right: &[f32]) {
        let samples = left.iter().chain(right).map(|sample| sample.abs());
        let peak = samples.filter(|sample| sample.is_finite()).fold(0.0, f32::max);
        self.loudest.fetch_max(peak, Ordering::Relaxed);
    }

    pub(super) fn loudest(&self) -> f32 {
        self.loudest.load(Ordering::Relaxed)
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
    }
}

/// The bars as currently drawn.
pub struct Bars {
    output_db: [f32; 2],
    pub limiter_db: f32,
    pub layers: [Reduction; LAYERS],
}

impl Default for Bars {
    fn default() -> Self {
        Self { output_db: [FLOOR_DB; 2], limiter_db: 0.0, layers: Default::default() }
    }
}

impl Bars {
    pub fn update(&mut self, meters: &Meters, seconds: f32) {
        let fall = FALL_DB_PER_SECOND * seconds;
        let take = |meter: &AtomicF32| meter.swap(0.0, Ordering::Relaxed);
        for (bar, meter) in self.output_db.iter_mut().zip(&meters.output) {
            *bar = gain_to_db(take(meter)).max(*bar - fall).max(FLOOR_DB);
        }
        for (bar, [gate, compressor]) in self.layers.iter_mut().zip(&meters.layers) {
            bar.gate_db = take(gate).max(bar.gate_db - fall).max(0.0);
            bar.compressor_db = take(compressor).max(bar.compressor_db - fall).max(0.0);
        }
        self.limiter_db = take(&meters.limiter).max(self.limiter_db - fall).max(0.0);
    }

    pub fn are_moving(&self) -> bool {
        self.output_db.iter().any(|db| *db > FLOOR_DB)
            || self.limiter_db > 0.0
            || self.layers.iter().any(|layer| layer.gate_db > 0.0 || layer.compressor_db > 0.0)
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

/// Grows from the right, the way gain reduction pulls a level down.
pub fn draw_reduction(ui: &Ui, rect: Rect, db: f32) {
    let bar = Rect::from_center_size(rect.center(), vec2(rect.width(), 5.0));
    ui.painter().rect_filled(bar, 1.0, theme::TRACK);
    let share = (db / REDUCTION_RANGE_DB).min(1.0);
    let filled =
        Rect::from_min_max(pos2(bar.right() - bar.width() * share, bar.top()), bar.right_bottom());
    ui.painter().rect_filled(filled, 1.0, theme::WARNING);
    if db >= 0.1 {
        ui.painter().text(
            pos2(bar.left() - 6.0, rect.center().y),
            Align2::RIGHT_CENTER,
            format!("-{db:.1} dB"),
            theme::small(),
            theme::TEXT_WEAK,
        );
    }
}
