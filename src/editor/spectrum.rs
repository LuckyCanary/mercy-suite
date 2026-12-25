//! The sound that leaves the plugin by frequency, behind the curve of the EQ.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Color32, Painter, Rect, Shape, pos2};
use nice_plug::prelude::AtomicF32;

use crate::dsp::fft::{Complex, Fft};
use crate::dsp::gain_to_db;
use crate::params::{HIGHEST_HZ, LOWEST_HZ};

/// How many samples are looked at. More would tell low notes further apart, and lag behind.
const SIZE: usize = 4_096;
const COLUMNS: usize = 160;
/// The level of a tone at the lower and the upper edge.
const RANGE_DB: std::ops::Range<f32> = -84.0..-6.0;
/// Music has less the higher it gets, so this much is added per octave above 1 kHz and taken off
/// below. Otherwise there would only be a slope to see.
const TILT_DB: f32 = 3.0;
const FALL_DB_PER_SECOND: f32 = 40.0;

/// The latest samples on their way to the window, in mono.
pub struct Scope {
    samples: Box<[AtomicF32]>,
    next: AtomicUsize,
    sample_rate: AtomicF32,
    is_wanted: AtomicBool,
}

impl Default for Scope {
    fn default() -> Self {
        Self {
            samples: (0..SIZE).map(|_| AtomicF32::new(0.0)).collect(),
            next: AtomicUsize::new(0),
            sample_rate: AtomicF32::new(0.0),
            is_wanted: AtomicBool::new(false),
        }
    }
}

impl Scope {
    /// Whether anyone looks. It costs nothing otherwise.
    pub fn is_wanted(&self) -> bool {
        self.is_wanted.load(Ordering::Relaxed)
    }

    /// For the audio thread, which is the only one to call it.
    pub fn hear(&self, left: &[f32], right: &[f32], sample_rate: f32) {
        self.sample_rate.store(sample_rate, Ordering::Relaxed);
        let mut next = self.next.load(Ordering::Relaxed);
        for (left, right) in left.iter().zip(right) {
            self.samples[next].store(0.5 * (left + right), Ordering::Relaxed);
            next = (next + 1) % SIZE;
        }
        self.next.store(next, Ordering::Release);
    }
}

/// The spectrum as currently drawn.
pub struct Spectrum {
    fft: Fft,
    window: Vec<f32>,
    /// The level of each column, evenly spread in octaves.
    columns_db: Vec<f32>,
    /// Whether it was drawn since the last update.
    is_seen: Cell<bool>,
}

impl Default for Spectrum {
    fn default() -> Self {
        let turn = |index: usize| std::f32::consts::TAU * index as f32 / SIZE as f32;
        Self {
            fft: Fft::new(SIZE),
            // Scaled for a tone to show as loud as it is.
            window: (0..SIZE).map(|i| (2.0 - 2.0 * turn(i).cos()) / SIZE as f32).collect(),
            columns_db: vec![RANGE_DB.start; COLUMNS],
            is_seen: Cell::new(false),
        }
    }
}

fn hz_of(column: f32) -> f32 {
    LOWEST_HZ * (HIGHEST_HZ / LOWEST_HZ).powf(column / (COLUMNS - 1) as f32)
}

impl Spectrum {
    pub fn update(&mut self, scope: &Scope, seconds: f32) {
        let is_seen = self.is_seen.take();
        scope.is_wanted.store(is_seen, Ordering::Relaxed);
        let sample_rate = scope.sample_rate.load(Ordering::Relaxed);
        if !is_seen || sample_rate <= 0.0 {
            return;
        }
        let start = scope.next.load(Ordering::Acquire);
        let samples = scope.samples[start..].iter().chain(&scope.samples[..start]);
        let mut sound: Vec<Complex> = samples
            .zip(&self.window)
            .map(|(sample, gain)| Complex::new(sample.load(Ordering::Relaxed) * gain, 0.0))
            .collect();
        self.fft.forward(&mut sound);
        let levels: Vec<f32> = sound[..SIZE / 2].iter().map(|bin| bin.norm()).collect();
        let place = |hz: f32| (hz / sample_rate * SIZE as f32).min(levels.len() as f32 - 2.0);
        for (column, shown) in self.columns_db.iter_mut().enumerate() {
            let column = column as f32;
            let (from, to) = (place(hz_of(column - 0.5)), place(hz_of(column + 0.5)));
            let first = from.ceil() as usize;
            let within = levels[first..(to.ceil() as usize).max(first)].iter().copied();
            // Between two bins, where the columns are finer than those.
            let (whole, part) = (from as usize, from.fract());
            let between = levels[whole] + part * (levels[whole + 1] - levels[whole]);
            let tilt = TILT_DB * (hz_of(column) / 1_000.0).log2();
            let level = gain_to_db(within.fold(between, f32::max)) + tilt;
            let fallen = *shown - FALL_DB_PER_SECOND * seconds;
            // Rises quickly, but not in one frame, which would flicker.
            let risen = *shown + (level - *shown) * (1.0 - (-seconds / 0.03).exp());
            *shown = risen.max(fallen).max(RANGE_DB.start);
        }
    }

    pub fn draw(&self, painter: &Painter, rect: Rect, color: Color32) {
        self.is_seen.set(true);
        let mut mesh = Mesh::default();
        for (index, db) in self.columns_db.iter().enumerate() {
            let x = rect.left() + rect.width() * index as f32 / (COLUMNS - 1) as f32;
            let share = (db - RANGE_DB.start) / (RANGE_DB.end - RANGE_DB.start);
            let y = rect.bottom() - share.clamp(0.0, 1.0) * rect.height();
            for (y, color) in
                [(y, color.gamma_multiply(0.3)), (rect.bottom(), color.gamma_multiply(0.08))]
            {
                mesh.vertices.push(Vertex { pos: pos2(x, y), uv: WHITE_UV, color });
            }
            if index > 0 {
                let last = 2 * index as u32 + 1;
                mesh.add_triangle(last - 3, last - 2, last - 1);
                mesh.add_triangle(last - 2, last - 1, last);
            }
        }
        painter.add(Shape::mesh(mesh));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_shows_where_and_as_loud_as_it_is_while_someone_looks() {
        let scope = Scope::default();
        let mut spectrum = Spectrum::default();
        spectrum.update(&scope, 0.016);
        assert!(!scope.is_wanted());
        for (rate, hz) in [(48_000.0, 1_000.0f32), (44_100.0, 110.0), (96_000.0, 5_000.0)] {
            let sound: Vec<f32> = (0..2 * SIZE)
                .map(|i| 0.1 * (i as f32 * hz / rate * std::f32::consts::TAU).sin())
                .collect();
            sound.chunks(480).for_each(|sound| scope.hear(sound, sound, rate));
            for _ in 0..120 {
                spectrum.is_seen.set(true);
                spectrum.update(&scope, 0.016);
            }
            assert!(scope.is_wanted());
            let columns = spectrum.columns_db.iter().copied().enumerate();
            let (column, db) = columns.max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
            assert!((hz_of(column as f32) / hz).log2().abs() < 0.15, "{column} for {hz} Hz");
            let expected = -20.0 + TILT_DB * (hz / 1_000.0).log2();
            assert!((db - expected).abs() < 1.6, "{db} dB at {hz} Hz");
        }
        scope.hear(&[0.0; SIZE], &[0.0; SIZE], 96_000.0);
        for _ in 0..180 {
            spectrum.is_seen.set(true);
            spectrum.update(&scope, 0.016);
        }
        assert!(spectrum.columns_db.iter().all(|db| *db == RANGE_DB.start), "it falls back");
    }
}
