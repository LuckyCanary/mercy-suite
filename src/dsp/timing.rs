//! Where the picks fall between the beats of the song.

use std::sync::atomic::{AtomicBool, Ordering};

use super::db_to_gain;
use super::handover::Shared;
use super::onsets::Onsets;

/// How many picks are looked at.
pub const PICKS: usize = 32;
/// Fewer say nothing about how someone plays.
pub const FEWEST: usize = 8;
/// Quieter than this, or than that far below the loudest pick, it is noise or a sloppy finger.
const FLOOR_DB: f32 = -60.0;
const BELOW_PEAK_DB: f32 = -30.0;
/// Picks that wait for the window to be done with the list.
const WAITING: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pick {
    /// Its place in the song, in beats.
    pub beat: f64,
    /// How long a beat was then, in milliseconds.
    pub beat_ms: f32,
}

impl Pick {
    /// How many milliseconds it is late, or early below zero, to the nearest of so many steps in a
    /// beat, when everything arrives with a delay.
    pub fn late_by(&self, steps: u32, delay_ms: f32) -> f32 {
        let steps = f64::from(steps);
        let place = (self.beat - f64::from(delay_ms / self.beat_ms)) * steps;
        ((place - place.round()) / steps) as f32 * self.beat_ms
    }
}

/// The latest picks, the oldest first.
#[derive(Clone, Copy, Debug)]
pub struct Picks {
    list: [Pick; PICKS],
    count: usize,
}

impl Default for Picks {
    fn default() -> Self {
        Self { list: [Pick::default(); PICKS], count: 0 }
    }
}

impl Picks {
    pub fn add(&mut self, pick: Pick) {
        if self.count == PICKS {
            self.list.rotate_left(1);
            self.count -= 1;
        }
        self.list[self.count] = pick;
        self.count += 1;
    }

    pub fn all(&self) -> &[Pick] {
        &self.list[..self.count]
    }

    /// The delay with which most of them would be on the beat. Around a circle, as the last step
    /// before a beat is next to the beat.
    pub fn delay_ms(&self, steps: u32) -> Option<f32> {
        if self.count < FEWEST {
            return None;
        }
        let steps_f = f64::from(steps);
        let (mut x, mut y) = (0.0, 0.0);
        for pick in self.all() {
            let angle = std::f64::consts::TAU * (pick.beat * steps_f).fract();
            (x, y) = (x + angle.cos(), y + angle.sin());
        }
        let share = (y.atan2(x) / std::f64::consts::TAU / steps_f) as f32;
        let middle = share * self.all()[self.count - 1].beat_ms;
        // The mean leans to picks that went wrong, the median doesn't.
        let mut rest: Vec<f32> =
            self.all().iter().map(|pick| pick.late_by(steps, middle)).collect();
        Some(middle + median(&mut rest))
    }

    /// How they were played, once there are enough.
    pub fn verdict(&self, steps: u32, delay_ms: f32) -> Option<Verdict> {
        if self.count < FEWEST {
            return None;
        }
        let mut late: Vec<f32> =
            self.all().iter().map(|pick| pick.late_by(steps, delay_ms)).collect();
        let half = late.len() / 2;
        let turned = median(&mut late[half..].to_vec()) - median(&mut late[..half].to_vec());
        let middle = median(&mut late);
        let mut apart: Vec<f32> = late.iter().map(|late| (late - middle).abs()).collect();
        Some(Verdict { late_ms: middle, spread_ms: median(&mut apart), turned_ms: turned })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Verdict {
    /// How late the picks are, or early below zero.
    pub late_ms: f32,
    /// Half of the picks are closer than this to that.
    pub spread_ms: f32,
    /// How much later the newer half is than the older one.
    pub turned_ms: f32,
}

fn median(values: &mut [f32]) -> f32 {
    values.sort_unstable_by(f32::total_cmp);
    values[values.len() / 2]
}

/// What the audio thread and the window share.
#[derive(Default)]
pub struct TimingControl {
    wanted: AtomicBool,
    /// Whether the song plays.
    playing: AtomicBool,
    picks: Shared<Picks>,
}

impl TimingControl {
    /// Whether someone looks at it. It costs nothing otherwise.
    pub fn is_wanted(&self) -> bool {
        self.wanted.load(Ordering::Relaxed)
    }

    pub fn want(&self, wanted: bool) {
        self.wanted.store(wanted, Ordering::Relaxed);
    }

    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::Relaxed)
    }

    pub fn picks(&self) -> Picks {
        *self.picks.wait()
    }

    #[cfg(test)]
    pub fn show(&self, picks: Picks) {
        *self.picks.wait() = picks;
    }
}

/// The audio thread's side.
pub struct Timer {
    rate: f32,
    onsets: Onsets,
    peak: f32,
    was_playing: bool,
    /// Whether the list still has the picks of the last time.
    is_stale: bool,
    waiting: [Pick; WAITING],
    count: usize,
}

impl Timer {
    pub fn new(rate: f32) -> Self {
        Self {
            rate,
            onsets: Onsets::new(rate),
            peak: 0.0,
            was_playing: false,
            is_stale: false,
            waiting: [Pick::default(); WAITING],
            count: 0,
        }
    }

    /// Takes in the guitar with its place in the song in beats, while the song plays. What was
    /// played stays in sight after a stop, until the song starts again.
    pub fn hear(
        &mut self,
        control: &TimingControl,
        song: Option<f64>,
        tempo: f32,
        left: &[f32],
        right: &[f32],
    ) {
        control.playing.store(song.is_some(), Ordering::Relaxed);
        if song.is_some() && !self.was_playing {
            (self.is_stale, self.count, self.peak) = (true, 0, 0.0);
        }
        self.was_playing = song.is_some();
        let beats_per_sample = f64::from(tempo / (60.0 * self.rate));
        for (index, (left, right)) in left.iter().zip(right).enumerate() {
            let size = left.abs().max(right.abs());
            self.peak = self.peak.max(size);
            let threshold = db_to_gain(FLOOR_DB).max(db_to_gain(BELOW_PEAK_DB) * self.peak);
            let is_picked = self.onsets.hear(size, threshold);
            if let Some(song) = song.filter(|_| is_picked && self.count < WAITING) {
                let beat = song + index as f64 * beats_per_sample;
                self.waiting[self.count] = Pick { beat, beat_ms: 60_000.0 / tempo };
                self.count += 1;
            }
        }
        if !self.is_stale && self.count == 0 {
            return;
        }
        if let Some(mut picks) = control.picks.peek() {
            if std::mem::take(&mut self.is_stale) {
                *picks = Picks::default();
            }
            self.waiting[..self.count].iter().for_each(|pick| picks.add(*pick));
            self.count = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::*;

    const RATE: f32 = 48_000.0;
    const TEMPO: f32 = 120.0;

    /// Picks eighths at 120 bpm, each so many milliseconds late.
    fn play(late: &[f32]) -> Vec<f32> {
        let mut sound = vec![0.0; (late.len() + 2) * RATE as usize / 4];
        for (index, late) in late.iter().enumerate() {
            let from = ((index + 1) as f32 * 0.25 + late / 1_000.0) * RATE;
            for (i, sample) in sound[from as usize..].iter_mut().take(11_000).enumerate() {
                let t = i as f32 / RATE;
                *sample += 0.4 * (-12.0 * t).exp() * (TAU * 196.0 * t).cos();
            }
        }
        sound
    }

    fn hear(control: &TimingControl, timer: &mut Timer, sound: &[f32]) {
        for (index, block) in sound.chunks(441).enumerate() {
            let song = 8.0 + (index * 441) as f64 / f64::from(RATE) * 2.0;
            timer.hear(control, Some(song), TEMPO, block, block);
        }
    }

    #[test]
    fn picks_are_as_late_as_they_were_played() {
        let control = TimingControl::default();
        let mut timer = Timer::new(RATE);
        let late = [0.0, 12.0, -15.0, 30.0, -30.0, 5.0, 0.0, 20.0];
        hear(&control, &mut timer, &play(&late));
        let picks = control.picks();
        assert_eq!(picks.all().len(), late.len());
        for (pick, late) in picks.all().iter().zip(late) {
            assert!((pick.late_by(2, 0.0) - late).abs() < 2.0, "{pick:?} instead of {late}");
        }
        // They stay after a stop, and go once the song starts again.
        timer.hear(&control, None, TEMPO, &[0.0; 64], &[0.0; 64]);
        assert!(!control.is_playing() && control.picks().all().len() == late.len());
        timer.hear(&control, Some(0.0), TEMPO, &[0.0; 64], &[0.0; 64]);
        assert!(control.is_playing() && control.picks().all().is_empty());
    }

    #[test]
    fn picks_wait_while_the_window_reads_the_list() {
        let control = TimingControl::default();
        let mut timer = Timer::new(RATE);
        let sound = play(&[0.0; 3]);
        let held = control.picks.wait();
        hear(&control, &mut timer, &sound);
        drop(held);
        timer.hear(&control, Some(20.0), TEMPO, &[0.0; 64], &[0.0; 64]);
        assert_eq!(control.picks().all().len(), 3);
    }

    fn picks(late: impl Iterator<Item = f32>) -> Picks {
        let mut picks = Picks::default();
        for (index, late) in late.enumerate() {
            let beat = index as f64 / 2.0 + f64::from(late) / 500.0;
            picks.add(Pick { beat, beat_ms: 500.0 });
        }
        picks
    }

    #[test]
    fn the_delay_is_found_even_across_the_middle_between_two_steps() {
        for delay in [-20.0, 0.0, 14.0, 60.0, 110.0] {
            // One pick in eight goes wrong.
            let wobble = |i: usize| if i % 8 == 3 { 60.0 } else { (i % 3) as f32 - 1.0 };
            let picks = picks((0..32).map(|i| delay + wobble(i)));
            let found = picks.delay_ms(2).unwrap();
            assert!((found - delay).abs() < 1.5, "{found} instead of {delay}");
            let verdict = picks.verdict(2, found).unwrap();
            assert!(verdict.late_ms.abs() < 1.5 && verdict.spread_ms < 1.5, "{verdict:?}");
        }
        assert_eq!(picks((0..5).map(|_| 0.0)).delay_ms(2), None, "too few");
    }

    #[test]
    fn rushing_and_dragging_show_whatever_the_delay() {
        // The list keeps the last 32 of these.
        let rushed = picks((0..40).map(|i| 20.0 - i as f32)).verdict(2, 0.0).unwrap();
        assert!((rushed.turned_ms + 16.0).abs() < 1.5, "{rushed:?}");
        let dragged = picks((0..32).map(|i| i as f32)).verdict(2, 9.0).unwrap();
        assert!((dragged.turned_ms - 16.0).abs() < 1.5, "{dragged:?}");
    }
}
