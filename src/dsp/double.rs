//! Compares a take with one of the same part on another track, as wide guitars need two that are
//! tight with each other. The delay of the interface doesn't matter, as both have it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

/// Picks further apart than this, in seconds, are heard as two.
const TIGHT: f64 = 0.03;
/// Picks closer than this are meant to be the same one.
const SAME: f64 = 0.06;
/// So many of the picks of both takes have to be the same ones, or they play different parts.
const ALIKE: f64 = 0.7;
const FEWEST: usize = 8;
/// A single slip isn't worth a word.
const SLIPS: usize = 2;
pub const PLACES: usize = 3;

/// Where a take isn't tight with the other, in seconds of the song.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Loose {
    pub count: usize,
    /// How many picks were compared.
    pub of: usize,
    pub at: [f64; PLACES],
}

/// The pick nearest to a place, of a list in order.
fn nearest(picks: &[f64], at: f64) -> Option<f64> {
    let next = picks.partition_point(|pick| *pick < at);
    let around = &picks[next.saturating_sub(1)..picks.len().min(next + 1)];
    around.iter().copied().min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()))
}

/// The part of a list in order between two places.
fn between(picks: &[f64], from: f64, to: f64) -> &[f64] {
    let start = picks.partition_point(|pick| *pick < from);
    let end = picks.partition_point(|pick| *pick <= to);
    &picks[start..end.max(start)]
}

/// How many picks have the same one in the other list, and which of these aren't tight. Nothing
/// if they play different parts.
fn compare(own: &[f64], other: &[f64]) -> Option<(usize, Loose)> {
    let is_same = |list: &[f64], at: f64| nearest(list, at).filter(|pick| (pick - at).abs() < SAME);
    let mut loose = Loose::default();
    for at in own {
        let Some(same) = is_same(other, *at) else { continue };
        loose.of += 1;
        if (same - at).abs() > TIGHT {
            if let Some(place) = loose.at.get_mut(loose.count) {
                *place = *at;
            }
            loose.count += 1;
        }
    }
    let back = other.iter().filter(|at| is_same(own, **at).is_some()).count();
    let share = |same: usize, all: usize| same as f64 / all.max(1) as f64;
    let is_alike = share(loose.of, own.len()).min(share(back, other.len())) >= ALIKE;
    (is_alike && loose.of >= FEWEST).then_some((loose.of, loose))
}

/// What was picked on one track, in order.
struct Track {
    id: u64,
    picks: Vec<f64>,
}

/// Where the picks of all tracks were recorded. The plugins of a project share it.
#[derive(Default)]
pub struct Takes(Mutex<Vec<Track>>);

impl Takes {
    pub fn shared() -> Arc<Self> {
        static SHARED: LazyLock<Arc<Takes>> = LazyLock::new(Arc::default);
        SHARED.clone()
    }

    fn tracks(&self) -> MutexGuard<'_, Vec<Track>> {
        self.0.lock().unwrap_or_else(|error| error.into_inner())
    }

    /// Remembers a take in place of what the track had there, and tells where it isn't tight with
    /// the track that is most like it. A song that loops while recording jumps back in the list.
    pub fn add(&self, id: u64, take: &[f64]) -> Option<Loose> {
        let from = take.iter().copied().reduce(f64::min)?;
        let to = take.iter().copied().reduce(f64::max)?;
        let mut tracks = self.tracks();
        let index = tracks.iter().position(|track| track.id == id).unwrap_or_else(|| {
            tracks.push(Track { id, picks: Vec::new() });
            tracks.len() - 1
        });
        for round in take.chunk_by(|a, b| a <= b) {
            let gone = round[0] - SAME..=round[round.len() - 1] + SAME;
            let picks = &mut tracks[index].picks;
            picks.retain(|pick| !gone.contains(pick));
            picks.extend(round);
            picks.sort_unstable_by(f64::total_cmp);
        }
        let own = between(&tracks[index].picks, from, to);
        let others = tracks.iter().filter(|track| track.id != id);
        let compared =
            others.filter_map(|other| compare(own, between(&other.picks, from - SAME, to + SAME)));
        let (_, loose) = compared.max_by_key(|(same, _)| *same)?;
        (loose.count >= SLIPS).then_some(loose)
    }
}

/// The place of one plugin among the takes, until it is gone.
pub struct Place {
    id: u64,
    takes: Arc<Takes>,
}

impl Place {
    pub fn new(takes: Arc<Takes>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self { id: NEXT.fetch_add(1, Ordering::Relaxed), takes }
    }

    /// See [`Takes::add`].
    pub fn add(&self, take: &[f64]) -> Option<Loose> {
        self.takes.add(self.id, take)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.takes.tracks().retain(|track| track.id != self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eighths at 120 bpm from a place in the song, each so many milliseconds late.
    fn take(from: f64, late: impl IntoIterator<Item = i32>) -> Vec<f64> {
        let late = late.into_iter().enumerate();
        late.map(|(i, late)| from + i as f64 * 0.25 + f64::from(late) / 1_000.0).collect()
    }

    fn human(i: i32) -> i32 {
        (i * 7) % 19 - 9
    }

    #[test]
    fn a_double_is_loose_only_where_it_was_played_loosely() {
        let takes = Arc::new(Takes::default());
        let (left, right) = (Place::new(takes.clone()), Place::new(takes));
        assert_eq!(left.add(&take(10.0, (0..40).map(human))), None, "nothing to compare with");
        assert_eq!(right.add(&take(10.0, (0..40).map(|i| human(i + 5)))), None);
        let slips = |i| if [8, 20, 21, 30].contains(&i) { 45 } else { 0 };
        let loose = right.add(&take(10.0, (0..40).map(slips))).unwrap();
        assert_eq!((loose.count, loose.of), (4, 40));
        assert!((loose.at[0] - 12.045).abs() < 1e-6 && (loose.at[2] - 15.295).abs() < 1e-6);
        // Only that part again, and tight.
        assert_eq!(right.add(&take(12.0, (0..15).map(|_| 0))), None);
        // The rest of it is still known, on both tracks.
        let loose = left.add(&take(10.0, (0..40).map(|i| if i < 2 { 40 } else { 0 }))).unwrap();
        assert_eq!((loose.count, loose.of), (3, 40), "the first two, and the last slip");
    }

    #[test]
    fn other_parts_are_no_doubles() {
        let takes = Arc::new(Takes::default());
        let (rhythm, other) = (Place::new(takes.clone()), Place::new(takes));
        rhythm.add(&take(0.0, (0..64).map(human)));
        // A slow part on the same beats, one between the beats, and one elsewhere.
        let slow: Vec<f64> = (0..16).map(|i| f64::from(i) + 0.04).collect();
        assert_eq!(other.add(&slow), None);
        assert_eq!(other.add(&take(0.125, (0..60).map(human))), None);
        assert_eq!(other.add(&take(60.0, (0..64).map(|_| 40))), None);
        assert_eq!(other.add(&[]), None);
        drop(rhythm);
        assert_eq!(other.add(&take(0.0, (0..64).map(|_| 50))), None, "its track is gone");
    }

    #[test]
    fn of_a_loop_the_last_round_counts() {
        let takes = Arc::new(Takes::default());
        let (left, right) = (Place::new(takes.clone()), Place::new(takes));
        left.add(&take(4.0, (0..16).map(|_| 0)));
        let rounds = |a: i32, b: i32| {
            [take(4.0, (0..16).map(move |_| a)), take(4.0, (0..16).map(move |_| b))].concat()
        };
        assert_eq!(right.add(&rounds(45, 5)), None);
        assert_eq!(right.add(&rounds(5, 45)).unwrap().count, 16);
    }
}
