//! Keeps the plugin from overloading the computer. When the effects need more time than there is
//! for long enough, they stop, and the input is passed on as it came.

use std::sync::atomic::{AtomicBool, Ordering};

use nice_plug::prelude::ProcessMode;

/// The share of the time there is that the effects may take in the long run.
pub const MOST_LOAD: f32 = 0.9;
/// How long the load may stay above that.
const TOO_HIGH_SECONDS: f32 = 0.5;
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

/// Measures the audio thread. That the effects are stopped is kept outside, as it outlasts a
/// restart by the host and only the window ends it.
pub struct Guard {
    is_offline: bool,
    played: f32,
    load: f32,
    /// For how long the load has been too high.
    too_high: f32,
    /// How many buffers in a row were late, and how long they last.
    late: (usize, f32),
}

impl Guard {
    /// For the start of processing, in the way the host wants it. A render to a file may take as
    /// long as it needs, so nothing ever stops one.
    pub fn new(mode: ProcessMode) -> Self {
        let is_offline = mode == ProcessMode::Offline;
        Self { is_offline, played: 0.0, load: 0.0, too_high: 0.0, late: (0, 0.0) }
    }

    /// Whether the next buffer has to do without effects.
    pub fn holds(&self, stopped: &AtomicBool) -> bool {
        !self.is_offline && stopped.load(Ordering::Relaxed)
    }

    /// Takes in how many seconds it took to make so many seconds of sound, and stops the effects
    /// if that has been too much for too long.
    pub fn measure(&mut self, taken: f32, sound: f32, stopped: &AtomicBool) {
        if self.is_offline || sound <= 0.0 {
            return;
        }
        if self.holds(stopped) {
            // Whatever comes after is measured from the start.
            *self = Self::new(ProcessMode::Realtime);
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
        self.late = if load > 1.0 { (self.late.0 + 1, self.late.1 + sound) } else { (0, 0.0) };
        let is_late = self.late.0 >= LATE_BUFFERS && self.late.1 >= LATE_SECONDS;
        if is_late || self.too_high >= TOO_HIGH_SECONDS {
            stopped.store(true, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::chain::Chain;
    use crate::params::EightfoldParams;

    /// The seconds of sound until the effects stop, if they do, for buffers that take these shares
    /// of the time they last. They come after a second without any load.
    fn stops_after(
        mode: ProcessMode,
        buffer: f32,
        loads: impl Iterator<Item = f32>,
    ) -> Option<f32> {
        let stopped = AtomicBool::new(false);
        let mut guard = Guard::new(mode);
        for _ in 0..(1.0 / buffer).ceil() as usize {
            guard.measure(0.0, buffer, &stopped);
        }
        for (index, load) in loads.enumerate() {
            guard.measure(load * buffer, buffer, &stopped);
            if guard.holds(&stopped) {
                return Some((index + 1) as f32 * buffer);
            }
        }
        None
    }

    /// From 32 samples to 8,192, at 48 kHz.
    const BUFFERS: [f32; 5] = [0.000_67, 0.002_7, 0.010_7, 0.042_7, 0.170_7];

    #[test]
    fn an_overload_that_lasts_stops_the_effects() {
        for buffer in BUFFERS {
            let long = |load: f32| std::iter::repeat_n(load, (10.0 / buffer) as usize);
            let stops = |load| stops_after(ProcessMode::Realtime, buffer, long(load));
            assert_eq!(stops(0.85), None, "{buffer}");
            let high = stops(0.95).expect("a load that leaves nothing over");
            assert!((0.5..1.3).contains(&high), "{high} for {buffer}");
            let late = stops(1.5).expect("a load that can't be kept up with");
            assert!(late < 0.17 + 4.0 * buffer, "{late} for {buffer}");
            assert!(stops_after(ProcessMode::Buffered, buffer, long(1.5)).is_some());
        }
    }

    #[test]
    fn a_spike_stops_nothing() {
        for buffer in BUFFERS {
            // Once a second, a buffer waits for 0.3 seconds, or for ten times as long as it lasts.
            let every = (1.0 / buffer) as usize;
            let spike = (0.3 / buffer).max(10.0);
            let loads = (0..20 * every).map(|i| if i % every == 0 { spike } else { 0.6 });
            assert_eq!(stops_after(ProcessMode::Realtime, buffer, loads), None, "{buffer}");
        }
        // Nor do the buffers right after a start.
        let stopped = AtomicBool::new(false);
        let mut guard = Guard::new(ProcessMode::Realtime);
        for index in 0..200 {
            guard.measure(if index < 40 { 0.1 } else { 0.001 }, 0.01, &stopped);
        }
        assert!(!guard.holds(&stopped));
    }

    #[test]
    fn a_render_may_take_as_long_as_it_needs() {
        let slow = std::iter::repeat_n(50.0, 2_000);
        assert_eq!(stops_after(ProcessMode::Offline, 0.01, slow), None);
        // Also when the effects were stopped while playing.
        assert!(!Guard::new(ProcessMode::Offline).holds(&AtomicBool::new(true)));
    }

    /// Goes on until the window says otherwise, and starts from scratch then.
    #[test]
    fn stopped_effects_stay_stopped_until_they_are_resumed() {
        let stopped = AtomicBool::new(false);
        let mut guard = Guard::new(ProcessMode::Realtime);
        let play = |guard: &mut Guard, load: f32| {
            for _ in 0..200 {
                guard.measure(load * 0.01, 0.01, &stopped);
            }
            guard.holds(&stopped)
        };
        assert!(play(&mut guard, 2.0));
        assert!(play(&mut guard, 0.01), "that it is quick now is because nothing plays");
        guard = Guard::new(ProcessMode::Realtime);
        assert!(play(&mut guard, 0.01), "the host starting over changes nothing");
        stopped.store(false, Ordering::Relaxed);
        assert!(!play(&mut guard, 0.5));
        assert!(play(&mut guard, 2.0), "it stops again");
    }

    /// The input comes through as late as before, with a fade each way.
    #[test]
    fn while_stopped_the_input_plays_in_time() {
        let params = EightfoldParams::default();
        let mut chain = Chain::new(48_000.0);
        params.attach(chain.publisher(48_000.0));
        let stopped = AtomicBool::new(false);
        let guard = Guard::new(ProcessMode::Realtime);
        let input: Vec<f32> = (0..96_000).map(|i| 0.3 * (i as f32 * 0.02).sin()).collect();
        let (mut left, mut right) = (input.clone(), input.clone());
        let mut late = Vec::new();
        for (index, (left, right)) in left.chunks_mut(480).zip(right.chunks_mut(480)).enumerate() {
            stopped.store((50..150).contains(&index), Ordering::Relaxed);
            let mut settings = params.settings(120.0);
            settings.bypass |= guard.holds(&stopped);
            chain.process(&settings, left, right, None);
            late.push(chain.latency());
        }
        assert!(late.iter().all(|other| *other == late[0]), "the host would have to adjust");
        let differs = |at: usize| (left[at] - input[at - late[0]]).abs() > 1e-6;
        // The fade lasts 20 ms.
        assert!((26_000..72_000).all(|at| !differs(at)));
        assert!((12_000..24_000).any(differs) && (80_000..96_000).any(differs));
        let steps = left[4_800..].windows(2).map(|pair| (pair[1] - pair[0]).abs());
        assert!(steps.fold(0.0, f32::max) < 0.05, "clicks");
    }
}
