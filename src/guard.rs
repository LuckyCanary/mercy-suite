//! Notices when the effects need more time than there is, so that the window can warn of it. What is
//! heard never changes because of that: gaps are easier to live with than effects that go off by
//! themselves in the middle of a song.

use std::sync::atomic::{AtomicBool, Ordering};

use nice_plug::prelude::ProcessMode;

/// The share of the time there is that the effects may take in the long run.
pub const MOST_LOAD: f32 = 0.9;
/// How long the load may stay above that.
const TOO_HIGH_SECONDS: f32 = 0.5;
/// The warning goes once the load was below this for so long, so that it doesn't come and go.
const FINE_LOAD: f32 = 0.75;
const FINE_SECONDS: f32 = 3.0;
/// How long the load takes to settle.
const SETTLE_SECONDS: f32 = 0.1;
/// A buffer held up by something else can take a hundred times too long. Counted in full, that one
/// would look like a load that lasts.
const HIGHEST_LOAD: f32 = 2.0;
/// Buffers in a row that all take longer than they last are heard as gaps, so they count sooner.
const LATE_BUFFERS: usize = 4;
const LATE_SECONDS: f32 = 0.15;
/// The first buffers after a start find nothing in the processor's caches.
const START_SECONDS: f32 = 0.5;

/// Measures the audio thread.
pub struct Guard {
    is_offline: bool,
    played: f32,
    load: f32,
    /// For how long the load has been too high, or low enough again.
    too_high: f32,
    fine: f32,
    /// How many buffers in a row were late, and how long they last.
    late: (usize, f32),
}

impl Guard {
    /// For the start of processing, in the way the host wants it. A render to a file may take as
    /// long as it needs.
    pub fn new(mode: ProcessMode) -> Self {
        let is_offline = mode == ProcessMode::Offline;
        Self { is_offline, played: 0.0, load: 0.0, too_high: 0.0, fine: 0.0, late: (0, 0.0) }
    }

    /// Takes in how many seconds it took to make so many seconds of sound, and tells whether that
    /// has been too much for too long.
    pub fn measure(&mut self, taken: f32, sound: f32, strained: &AtomicBool) {
        if self.is_offline || sound <= 0.0 {
            return;
        }
        self.played += sound;
        if self.played < START_SECONDS {
            return;
        }
        let load = taken / sound;
        let settled = 1.0 - (-sound / SETTLE_SECONDS).exp();
        self.load += (load.min(HIGHEST_LOAD) - self.load) * settled;
        self.too_high = if self.load > MOST_LOAD { self.too_high + sound } else { 0.0 };
        self.fine = if self.load < FINE_LOAD { self.fine + sound } else { 0.0 };
        self.late = if load > 1.0 { (self.late.0 + 1, self.late.1 + sound) } else { (0, 0.0) };
        let is_late = self.late.0 >= LATE_BUFFERS && self.late.1 >= LATE_SECONDS;
        if is_late || self.too_high >= TOO_HIGH_SECONDS {
            strained.store(true, Ordering::Relaxed);
        } else if self.fine >= FINE_SECONDS {
            strained.store(false, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The seconds of sound until it warns, if it does, for buffers that take these shares of the
    /// time they last. They come after a second without any load.
    fn warns_after(
        mode: ProcessMode,
        buffer: f32,
        loads: impl Iterator<Item = f32>,
    ) -> Option<f32> {
        let strained = AtomicBool::new(false);
        let mut guard = Guard::new(mode);
        for _ in 0..(1.0 / buffer).ceil() as usize {
            guard.measure(0.0, buffer, &strained);
        }
        for (index, load) in loads.enumerate() {
            guard.measure(load * buffer, buffer, &strained);
            if strained.load(Ordering::Relaxed) {
                return Some((index + 1) as f32 * buffer);
            }
        }
        None
    }

    /// From 32 samples to 8,192, at 48 kHz.
    const BUFFERS: [f32; 5] = [0.000_67, 0.002_7, 0.010_7, 0.042_7, 0.170_7];

    #[test]
    fn it_warns_of_an_overload_that_lasts() {
        for buffer in BUFFERS {
            let long = |load: f32| std::iter::repeat_n(load, (10.0 / buffer) as usize);
            let warns = |load| warns_after(ProcessMode::Realtime, buffer, long(load));
            assert_eq!(warns(0.85), None, "{buffer}");
            let high = warns(0.95).expect("a load that leaves nothing over");
            assert!((0.5..1.3).contains(&high), "{high} for {buffer}");
            let late = warns(1.5).expect("a load that can't be kept up with");
            assert!(late < 0.17 + 4.0 * buffer, "{late} for {buffer}");
            assert!(warns_after(ProcessMode::Buffered, buffer, long(1.5)).is_some());
        }
    }

    #[test]
    fn it_does_not_warn_of_a_spike() {
        for buffer in BUFFERS {
            // Once a second, a buffer waits for 0.3 seconds, or for ten times as long as it lasts.
            let every = (1.0 / buffer) as usize;
            let spike = (0.3 / buffer).max(10.0);
            let loads = (0..20 * every).map(|i| if i % every == 0 { spike } else { 0.6 });
            assert_eq!(warns_after(ProcessMode::Realtime, buffer, loads), None, "{buffer}");
        }
        // Nor of the buffers right after a start.
        let strained = AtomicBool::new(false);
        let mut guard = Guard::new(ProcessMode::Realtime);
        for index in 0..200 {
            guard.measure(if index < 40 { 0.1 } else { 0.001 }, 0.01, &strained);
        }
        assert!(!strained.load(Ordering::Relaxed));
    }

    #[test]
    fn a_render_may_take_as_long_as_it_needs() {
        let slow = std::iter::repeat_n(50.0, 2_000);
        assert_eq!(warns_after(ProcessMode::Offline, 0.01, slow), None);
    }

    #[test]
    fn the_warning_goes_once_there_is_room_again() {
        let strained = AtomicBool::new(false);
        let mut guard = Guard::new(ProcessMode::Realtime);
        let mut play = |load: f32, seconds: f32| {
            for _ in 0..(100.0 * seconds) as usize {
                guard.measure(load * 0.01, 0.01, &strained);
            }
            strained.load(Ordering::Relaxed)
        };
        assert!(play(2.0, 2.0));
        assert!(play(0.8, 20.0), "still close to it");
        assert!(play(0.3, 1.0), "maybe only for a moment");
        assert!(!play(0.3, 4.0));
        assert!(play(2.0, 2.0), "it warns again");
    }
}
