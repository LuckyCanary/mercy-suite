//! Finds the tempo in the playing, for the effects that follow it.

use super::onsets::Onsets;

/// How many notes back it listens, and how far at most.
const NOTES: usize = 24;
const MEMORY_SECONDS: f64 = 10.0;
/// Quieter than this (-46 dB), notes don't count.
const THRESHOLD: f32 = 0.005;
/// The tempos it tries, in octaves around the hint, and how many.
const REACH: f32 = 0.6;
const TEMPOS: usize = 97;
/// How many are tried in each block, so that no block takes long.
const PER_BLOCK: usize = 3;
/// How far off the beat a note still counts, in seconds.
const LOOSE_SECONDS: f32 = 0.045;
/// What a distance of whole beats, halves and quarters of one counts.
const DIVISIONS: [(f32, f32); 3] = [(1.0, 1.0), (2.0, 0.6), (4.0, 0.3)];
/// The least share of the notes that must agree, and how many notes there must be.
const LEAST_AGREED: f32 = 0.3;
const LEAST_NOTES: usize = 6;
/// Nearer than this, a new tempo is the old one, played a little faster or slower.
const NEAR: f32 = 0.05;
/// Another must be found this many times in a row.
const TIMES: usize = 4;
/// Smaller changes than this wait, so that the effects don't move all the time.
const STEP: f32 = 0.006;

pub struct TempoFinder {
    sample_rate: f64,
    onsets: Onsets,
    /// In seconds.
    now: f64,
    /// When the latest notes started, the oldest first.
    notes: [f64; NOTES],
    count: usize,
    /// The next tempo to try for the notes there are.
    next: usize,
    best: (f32, f32),
    /// In beats per minute, as found so far, and as told.
    found: Option<f32>,
    told: Option<f32>,
    /// Another tempo that may take over, and how often it was found.
    other: (f32, usize),
}

impl TempoFinder {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate: f64::from(sample_rate),
            onsets: Onsets::new(sample_rate),
            now: 0.0,
            notes: [0.0; NOTES],
            count: 0,
            next: TEMPOS,
            best: (0.0, 0.0),
            found: None,
            told: None,
            other: (0.0, 0),
        }
    }

    /// Takes in a block of the guitar as played. `hint` is about how fast it is meant to be, which
    /// tells a tempo from its double and its half. Returns the tempo once there is one, and keeps
    /// it through pauses.
    pub fn listen(&mut self, played: impl Iterator<Item = f32>, hint: f32) -> Option<f32> {
        for sample in played {
            self.now += 1.0 / self.sample_rate;
            if self.onsets.hear(sample.abs(), THRESHOLD) {
                self.add_note();
            }
        }
        if self.next < TEMPOS {
            for index in self.next..(self.next + PER_BLOCK).min(TEMPOS) {
                let share = index as f32 / (TEMPOS - 1) as f32 * 2.0 - 1.0;
                let tempo = hint * (REACH * share).exp2();
                // Of tempos that fit alike, the one nearest to the hint.
                let score = self.score(60.0 / tempo) * (1.0 - 0.35 * share * share);
                if score > self.best.0 {
                    self.best = (score, tempo);
                }
            }
            self.next += PER_BLOCK;
            if self.next >= TEMPOS {
                self.decide();
            }
        }
        self.told
    }

    fn add_note(&mut self) {
        if self.count == NOTES {
            self.notes.rotate_left(1);
            self.count -= 1;
        }
        self.notes[self.count] = self.now;
        self.count += 1;
        let old = self.notes[..self.count].iter().filter(|at| self.now - **at > MEMORY_SECONDS);
        let old = old.count();
        self.notes.copy_within(old..self.count, 0);
        self.count -= old;
        if self.count >= LEAST_NOTES {
            (self.next, self.best) = (0, (0.0, 0.0));
        }
    }

    /// The distances between notes up to four beats apart, with how much each counts.
    fn distances(&self, beat: f32) -> impl Iterator<Item = (f32, f32)> + '_ {
        let notes = &self.notes[..self.count];
        notes.iter().enumerate().flat_map(move |(index, to)| {
            let before = notes[..index].iter().rev().map(move |from| (to - from) as f32);
            let near = before.take_while(move |apart| *apart < 4.3 * beat);
            // What was played last counts most.
            let weight = 0.5 + 0.5 * (index + 1) as f32 / notes.len() as f32;
            near.map(move |apart| (apart, weight))
        })
    }

    /// How well a distance fits, and how many parts of a beat it then is.
    fn fit(apart: f32, beat: f32) -> (f32, f32) {
        let fits = DIVISIONS.map(|(parts, worth)| {
            let count = (apart / beat * parts).round().max(1.0) / parts;
            let off = (apart - count * beat).abs();
            // Of a fast beat's quarters nearly every distance is one.
            let loose = LOOSE_SECONDS.min(0.25 * beat / parts);
            (worth * (1.0 - off / loose).max(0.0), count)
        });
        fits.into_iter().fold((0.0, 1.0), |best, fit| if fit.0 > best.0 { fit } else { best })
    }

    fn score(&self, beat: f32) -> f32 {
        let (mut fits, mut all) = (0.0, 1e-9);
        for (apart, weight) in self.distances(beat) {
            fits += weight * Self::fit(apart, beat).0;
            all += weight;
        }
        fits / all
    }

    fn decide(&mut self) {
        let (score, tempo) = self.best;
        if score < LEAST_AGREED {
            return;
        }
        // The beat that comes closest to all distances that fit.
        let (mut sum, mut all) = (0.0, 1e-9);
        for (apart, weight) in self.distances(60.0 / tempo) {
            let (fit, count) = Self::fit(apart, 60.0 / tempo);
            sum += weight * fit * apart * count;
            all += weight * fit * count * count;
        }
        let tempo = 60.0 * all / sum;
        let is_near = |other: f32| (tempo / other - 1.0).abs() < NEAR;
        match self.found {
            Some(found) if is_near(found) => {
                self.found = Some(found + 0.25 * (tempo - found));
                self.other.1 = 0;
            }
            _ => {
                let times = if is_near(self.other.0) { self.other.1 + 1 } else { 1 };
                self.other = (tempo, times);
                if times >= if self.found.is_some() { TIMES } else { 2 } {
                    self.found = Some(tempo);
                    self.other.1 = 0;
                }
            }
        }
        if let Some(found) = self.found
            && self.told.is_none_or(|told| (found / told - 1.0).abs() > STEP)
        {
            self.told = Some(found);
        }
    }

    pub fn reset(&mut self) {
        self.onsets.reset();
        (self.count, self.next) = (0, TEMPOS);
        (self.found, self.told, self.other) = (None, None, (0.0, 0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    /// Plucks at these beats of every bar, for so many bars, each off by up to `loose` seconds.
    fn play(tempo: f32, beats: &[f32], bars: usize, loose: f32) -> Vec<f32> {
        let bar = 240.0 / tempo;
        let mut sound = vec![0.0; ((bars as f32 * bar + 0.5) * RATE) as usize];
        let mut seed = 7u32;
        let mut random = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed as f32 / u32::MAX as f32 * 2.0 - 1.0
        };
        for index in 0..bars {
            for beat in beats {
                let at = index as f32 * bar + beat * 60.0 / tempo + 0.1 + loose * random();
                let level = 0.3 * (1.0 + 0.4 * random());
                let start = (at * RATE) as usize;
                for (i, x) in sound[start..].iter_mut().take(RATE as usize / 2).enumerate() {
                    let t = i as f32 / RATE;
                    *x += level * (-9.0 * t).exp() * (std::f32::consts::TAU * 196.0 * t).sin();
                }
            }
        }
        sound
    }

    fn tempos(finder: &mut TempoFinder, sound: &[f32], hint: f32) -> Vec<Option<f32>> {
        sound.chunks(32).map(|block| finder.listen(block.iter().copied(), hint)).collect()
    }

    const RHYTHMS: [(&str, &[f32]); 6] = [
        ("quarters", &[0.0, 1.0, 2.0, 3.0]),
        ("eighths", &[0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5]),
        ("strumming", &[0.0, 1.0, 1.5, 2.5, 3.0, 3.5]),
        ("syncopated", &[0.0, 0.75, 1.5, 2.0, 2.75, 3.5]),
        ("gallop", &[0.0, 0.5, 0.75, 1.0, 1.5, 1.75, 2.0, 2.5, 2.75, 3.0, 3.5, 3.75]),
        ("tresillo", &[0.0, 1.5, 3.0]),
    ];

    #[test]
    fn it_finds_the_tempo_of_loose_playing() {
        let mut wrong = Vec::new();
        for (name, beats) in RHYTHMS {
            for (tempo, hint) in
                [(120.0, 120.0), (92.0, 120.0), (140.0, 120.0), (76.0, 90.0), (165.0, 140.0)]
            {
                let mut finder = TempoFinder::new(RATE);
                let all = tempos(&mut finder, &play(tempo, beats, 8, 0.012), hint);
                let last = all.last().copied().flatten().unwrap_or(0.0);
                if (last / tempo - 1.0).abs() > 0.02 {
                    wrong.push(format!("{name} at {tempo}: {last}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn it_holds_still_through_pauses_and_follows_a_new_tempo() {
        let mut finder = TempoFinder::new(RATE);
        let strum = RHYTHMS[2].1;
        let first = tempos(&mut finder, &play(100.0, strum, 6, 0.01), 120.0);
        let settled: Vec<f32> = first[first.len() / 2..].iter().map(|x| x.unwrap()).collect();
        let range = settled.iter().fold((999.0f32, 0.0f32), |(a, b), x| (a.min(*x), b.max(*x)));
        assert!(range.1 / range.0 < 1.03, "between {} and {}", range.0, range.1);
        let pause = tempos(&mut finder, &vec![0.0; 15 * RATE as usize], 120.0);
        assert!(pause.iter().all(|tempo| *tempo == pause[0] && tempo.is_some()));
        let next = tempos(&mut finder, &play(130.0, strum, 6, 0.01), 120.0);
        let last = next.last().unwrap().unwrap();
        assert!((last / 130.0 - 1.0).abs() < 0.02, "{last}");
    }

    #[test]
    fn a_held_chord_or_silence_has_no_tempo() {
        let mut finder = TempoFinder::new(RATE);
        let silence = tempos(&mut finder, &vec![0.0; 4 * RATE as usize], 120.0);
        assert!(silence.iter().all(Option::is_none));
        let held = play(20.0, &[0.0], 1, 0.0);
        assert!(tempos(&mut finder, &held, 120.0).iter().all(Option::is_none));
    }

    /// The tempo at every other second of the takes in `EIGHTFOLD_AUDIO`.
    #[test]
    #[ignore = "prints numbers"]
    fn tempo_report() {
        let paths = std::env::var("EIGHTFOLD_AUDIO").expect("EIGHTFOLD_AUDIO lists WAV files");
        for path in paths.split(';') {
            let take = crate::presets::report::read_wav(path);
            for hint in [90.0, 120.0, 150.0] {
                let mut finder = TempoFinder::new(RATE);
                let all = tempos(&mut finder, &take, hint);
                let told = all.iter().step_by(2 * RATE as usize / 32);
                let told: Vec<_> = told.map(|x| x.map_or(0, |x| x.round() as i32)).collect();
                println!("{path} near {hint}: {told:?}");
            }
        }
    }
}
