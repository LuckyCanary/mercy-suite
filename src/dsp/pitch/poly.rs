use std::f32::consts::TAU;

use super::super::Frame;
use super::super::fft::{Complex, Fft};
use super::skirts::Skirts;
use super::{LATEST_SECONDS, VOICES};

/// Long enough to tell apart the partials of the lowest guitar and bass notes, which needs bins
/// narrower than 12 Hz.
const FRAME_SECONDS: f32 = 0.085;
const OVERLAP: usize = 4;
/// Fast looks as far back, but plays only the newest of each frame, this share of it.
const FAST_SHARE: usize = 4;
/// Bins this far below the loudest (-80 dB) can't be peaks.
const FLOOR: f32 = 1e-4;
/// Peaks down to this far below the loudest (-60 dB) are taken for steady partials.
const PARTIAL_FLOOR: f32 = 1e-3;
/// The most partials looked for, the loudest first, which bounds the work on noise.
const MOST_PARTIALS: usize = 80;
/// How far a peak may be from the frequency its phase moves at, in bins. Beyond it is a side lobe
/// of another.
const PARTIAL_WIDTH: f32 = 1.0;
/// How many bins of a partial's skirts to move with it. The window of Fast ends abruptly, which
/// spreads them wide.
const REACH: usize = 6;
const FAST_REACH: usize = 20;

/// A steady wave in a frame.
struct Partial {
    /// Its place among the peaks.
    peak: usize,
    /// In bins, seldom a whole one.
    frequency: f32,
    /// On both sides, with its phase in the middle of what is played.
    size: [Complex; 2],
}

/// Shifts chords as well as single notes, by moving every peak of the spectrum and the bins
/// around it to the new frequency (Laroche and Dolson's phase-locked vocoder). Each peak keeps
/// the phase relation to its neighbours, which keeps the sound from going hollow, and its phase
/// turns at the new frequency from frame to frame. A steady partial moves as the whole shape such
/// a wave has in the spectrum, to exactly its new frequency. Cutting that shape off where the next
/// peak begins, and moving it by whole bins, is what makes the plain method rough on low notes and
/// chords; only what the partials leave over moves that way. What it plays of a frame is as late as
/// that is long.
pub struct PhaseVocoder {
    size: usize,
    hop: usize,
    fft: Fft,
    window: Vec<f32>,
    /// How many of the newest samples of a frame are played, which is also the delay.
    reach: usize,
    /// The moment in the frame at which phases are measured: the middle of what is played.
    centre: usize,
    /// For what is played. Also undoes the transform's gain and the overlapping windows.
    fades: Vec<f32>,
    input: [Vec<f32>; 2],
    /// Overlapping frames add up here until their sound is due. Longer than a frame, for voices
    /// that come later than the others.
    output: [Vec<f32>; 2],
    /// Where the next sample goes, which is also the oldest one.
    position: usize,
    /// Where the output is due next.
    due: usize,
    countdown: usize,
    buffer: Vec<Complex>,
    skirts: Skirts,
    /// Bins from 0 to half the frame size. Once the partials are found, what they leave over.
    spectra: [Vec<Complex>; 2],
    shifted: [Vec<Complex>; 2],
    phases: [Vec<f32>; 2],
    last_phases: [Vec<f32>; 2],
    magnitudes: Vec<f32>,
    peaks: Vec<usize>,
    /// The sizes of the peaks, in no order.
    ranked: Vec<f32>,
    /// The exact frequency of each peak, in bins.
    frequencies: Vec<f32>,
    partials: Vec<Partial>,
    /// The first bin of each peak's region. One more entry ends the last region.
    bounds: Vec<usize>,
    /// What each voice has turned each bin's phase by so far, kept by input bin so the next
    /// frame's peak continues from the peak it grew out of.
    turns: [Vec<f32>; VOICES],
    next_turns: [Vec<f32>; VOICES],
}

impl PhaseVocoder {
    pub fn new(sample_rate: f32) -> Self {
        let size = ((FRAME_SECONDS * sample_rate) as usize).next_power_of_two();
        let window: Vec<f32> =
            (0..size).map(|i| 0.5 - 0.5 * (TAU * i as f32 / size as f32).cos()).collect();
        let overlap: f32 = (0..OVERLAP).map(|frame| window[frame * size / OVERLAP].powi(2)).sum();
        let scale = 1.0 / (size as f32 * overlap);
        let fades = window.iter().map(|x| x * scale).collect();
        Self::with(sample_rate, size / OVERLAP, window, fades, REACH)
    }

    /// Late by only a quarter of a frame. The window rises over most of the frame and falls at its
    /// very end, so low notes are still told apart by what came before.
    pub fn fast(sample_rate: f32) -> Self {
        let size = ((FRAME_SECONDS * sample_rate) as usize).next_power_of_two();
        let reach = size / FAST_SHARE;
        let half = reach / 2;
        let quarter = TAU / 4.0;
        let window = (0..size)
            .map(|i| {
                if i < size - half {
                    (quarter * (i as f32 + 0.5) / (size - half) as f32).sin().powi(2)
                } else {
                    (quarter * (size - i) as f32 / half as f32).sin()
                }
            })
            .collect::<Vec<f32>>();
        let scale = 2.0 / (OVERLAP * size) as f32;
        let fades = (0..reach)
            .map(|i| {
                let hann = 0.5 - 0.5 * (TAU * i as f32 / reach as f32).cos();
                // Both windows together make a round one, whose overlaps add up evenly.
                scale * hann / window[size - reach + i]
            })
            .collect();
        Self::with(sample_rate, reach / OVERLAP, window, fades, FAST_REACH)
    }

    fn with(
        sample_rate: f32,
        hop: usize,
        window: Vec<f32>,
        fades: Vec<f32>,
        skirts: usize,
    ) -> Self {
        let size = window.len();
        let bins = size / 2 + 1;
        let fft = Fft::new(size);
        let centre = size - fades.len() / 2;
        Self {
            size,
            hop,
            skirts: Skirts::new(&fft, &window, centre, skirts),
            fft,
            window,
            reach: fades.len(),
            centre,
            fades,
            input: std::array::from_fn(|_| vec![0.0; size]),
            output: std::array::from_fn(|_| {
                vec![0.0; size + (LATEST_SECONDS * sample_rate) as usize + 1]
            }),
            position: 0,
            due: 0,
            countdown: hop,
            buffer: vec![Complex::ZERO; size],
            spectra: std::array::from_fn(|_| vec![Complex::ZERO; bins]),
            shifted: std::array::from_fn(|_| vec![Complex::ZERO; bins]),
            phases: std::array::from_fn(|_| vec![0.0; bins]),
            last_phases: std::array::from_fn(|_| vec![0.0; bins]),
            magnitudes: vec![0.0; bins],
            peaks: Vec::with_capacity(bins),
            ranked: Vec::with_capacity(bins),
            frequencies: Vec::with_capacity(bins),
            partials: Vec::with_capacity(bins),
            bounds: Vec::with_capacity(bins + 1),
            turns: std::array::from_fn(|_| vec![0.0; bins]),
            next_turns: std::array::from_fn(|_| vec![0.0; bins]),
        }
    }

    /// In samples.
    pub fn latency(&self) -> usize {
        self.reach
    }

    /// The voices together, each at its level on either side, a frame's length late and that many
    /// samples on top.
    pub fn process(
        &mut self,
        ratios: [f32; VOICES],
        levels: [Frame; VOICES],
        late: [f32; VOICES],
        frame: Frame,
    ) -> Frame {
        let mut shifted = [0.0; 2];
        for ((output, input), (out, sample)) in
            self.output.iter_mut().zip(&mut self.input).zip(shifted.iter_mut().zip(frame))
        {
            *out = std::mem::take(&mut output[self.due]);
            input[self.position] = sample;
        }
        self.position = (self.position + 1) % self.size;
        self.due = (self.due + 1) % self.output[0].len();
        self.countdown -= 1;
        if self.countdown == 0 {
            self.countdown = self.hop;
            self.next_frame(ratios, levels, late);
        }
        shifted
    }

    fn next_frame(&mut self, ratios: [f32; VOICES], levels: [Frame; VOICES], late: [f32; VOICES]) {
        self.analyse();
        self.find_peaks();
        self.find_partials();
        for voice in 0..VOICES {
            if levels[voice] != [0.0; 2] {
                self.shift(voice, ratios[voice], levels[voice]);
                // Voices that are as late as the next go back into sound together with it.
                let next = (voice + 1..VOICES).find(|next| levels[*next] != [0.0; 2]);
                if next.is_none_or(|next| late[next] as usize != late[voice] as usize) {
                    self.synthesise(late[voice] as usize);
                }
            }
        }
        std::mem::swap(&mut self.phases, &mut self.last_phases);
    }

    /// Both channels in one transform, the right one as the imaginary part.
    fn analyse(&mut self) {
        let (size, half) = (self.size, self.size / 2);
        for i in 0..size {
            let at = (self.position + i) % size;
            // Turned by half a frame, so phases are measured at the frame's centre. Moving a peak
            // by a bin then leaves its phase alone.
            self.buffer[(i + size - self.centre) % size] = Complex::new(
                self.input[0][at] * self.window[i],
                self.input[1][at] * self.window[i],
            );
        }
        self.fft.forward(&mut self.buffer);
        for bin in 0..=half {
            let ours = self.buffer[bin];
            let mirrored = self.buffer[(size - bin) % size].conj();
            let left = (ours + mirrored).scale(0.5);
            let difference = ours - mirrored;
            let right = Complex::new(0.5 * difference.im, -0.5 * difference.re);
            self.spectra[0][bin] = left;
            self.spectra[1][bin] = right;
            self.magnitudes[bin] = left.norm() + right.norm();
            self.phases[0][bin] = left.arg();
            self.phases[1][bin] = right.arg();
        }
    }

    /// Local maxima, each owning the bins down to the quietest one between it and its neighbours.
    fn find_peaks(&mut self) {
        let half = self.size / 2;
        let m = &self.magnitudes;
        let loudest = m.iter().fold(0.0f32, |a, b| a.max(*b));
        self.peaks.clear();
        for bin in 1..half {
            if m[bin] > loudest * FLOOR && m[bin] > m[bin - 1] && m[bin] >= m[bin + 1] {
                self.peaks.push(bin);
            }
        }
        self.bounds.clear();
        self.bounds.push(0);
        for pair in self.peaks.windows(2) {
            let quietest = (pair[0] + 1..=pair[1]).min_by(|a, b| m[*a].total_cmp(&m[*b]));
            self.bounds.push(quietest.unwrap_or(pair[1]));
        }
        self.bounds.push(half + 1);
    }

    /// Works out the frequency of each peak and takes the steady partials out of the spectrum.
    fn find_partials(&mut self) {
        let per_bin = TAU * self.hop as f32 / self.size as f32;
        self.ranked.clear();
        self.ranked.extend(self.peaks.iter().map(|peak| self.magnitudes[*peak]));
        let loudest = self.ranked.iter().fold(0.0f32, |a, b| a.max(*b));
        let mut floor = loudest * PARTIAL_FLOOR;
        if self.ranked.len() > MOST_PARTIALS {
            let (_, next, _) =
                self.ranked.select_nth_unstable_by(MOST_PARTIALS, |a, b| b.total_cmp(a));
            floor = floor.max(*next);
        }
        self.frequencies.clear();
        self.partials.clear();
        for (index, &peak) in self.peaks.iter().enumerate() {
            // From how far its phase moved since the last frame beyond what its bin explains.
            let channel = usize::from(self.spectra[1][peak].norm() > self.spectra[0][peak].norm());
            let phase = self.phases[channel][peak];
            let moved = wrap(phase - self.last_phases[channel][peak] - per_bin * peak as f32);
            let frequency = peak as f32 + moved / per_bin;
            self.frequencies.push(frequency);
            let apart = peak as f32 - frequency;
            if self.magnitudes[peak] > floor && apart.abs() < PARTIAL_WIDTH {
                let whole = self.skirts.at(apart).recip();
                let size = [0, 1].map(|side: usize| self.spectra[side][peak] * whole);
                self.partials.push(Partial { peak: index, frequency, size });
            }
        }
        self.tell_apart();
        for partial in &self.partials {
            for (spectrum, size) in self.spectra.iter_mut().zip(partial.size) {
                let taken = Complex::new(-size.re, -size.im);
                self.skirts.add(spectrum, partial.frequency, taken);
            }
        }
    }

    /// At its peak each partial also has some of the skirts of those around it. They come off with
    /// what is known of the others so far, which soon settles.
    fn tell_apart(&mut self) {
        let reach = self.skirts.reach() as f32;
        let count = self.partials.len();
        for index in (0..count).chain(0..count) {
            let (before, others) = self.partials.split_at(index);
            let (partial, after) = others.split_first().expect("the index is of a partial");
            let bin = self.peaks[partial.peak];
            let mut size = [0, 1].map(|side: usize| self.spectra[side][bin]);
            let near = |other: &&Partial| (bin as f32 - other.frequency).abs() < reach;
            let below = before.iter().rev().take_while(near);
            for other in below.chain(after.iter().take_while(near)) {
                let skirt = self.skirts.at(bin as f32 - other.frequency);
                for (size, other) in size.iter_mut().zip(other.size) {
                    *size = *size - other * skirt;
                }
            }
            let whole = self.skirts.at(bin as f32 - partial.frequency).recip();
            let size = size.map(|size| size * whole);
            self.partials[index].size = size;
        }
    }

    /// Adds one voice's copy of every peak, moved to `ratio` times its frequency.
    fn shift(&mut self, voice: usize, ratio: f32, levels: Frame) {
        let half = self.size / 2;
        let per_bin = TAU * self.hop as f32 / self.size as f32;
        if self.peaks.is_empty() {
            self.next_turns[voice].fill(0.0);
        }
        for (index, (&peak, &frequency)) in self.peaks.iter().zip(&self.frequencies).enumerate() {
            let offset = ((ratio - 1.0) * frequency).round() as isize;
            let turn = wrap(self.turns[voice][peak] + per_bin * (ratio - 1.0) * frequency);
            let rotation = Complex::from_angle(turn);
            let (low, high) = (self.bounds[index], self.bounds[index + 1]);
            self.next_turns[voice][low..high].fill(turn);
            for bin in low..high {
                let target = bin as isize + offset;
                if target > 0 && target < half as isize {
                    for ((shifted, spectrum), level) in
                        self.shifted.iter_mut().zip(&self.spectra).zip(levels)
                    {
                        shifted[target as usize] += spectrum[bin] * rotation.scale(level);
                    }
                }
            }
        }
        for partial in &self.partials {
            let turn = self.next_turns[voice][self.peaks[partial.peak]];
            let rotation = Complex::from_angle(turn);
            for (side, shifted) in self.shifted.iter_mut().enumerate() {
                let size = partial.size[side] * rotation.scale(levels[side]);
                self.skirts.add(shifted, ratio * partial.frequency, size);
            }
        }
        std::mem::swap(&mut self.turns[voice], &mut self.next_turns[voice]);
    }

    fn synthesise(&mut self, late: usize) {
        let (size, half) = (self.size, self.size / 2);
        // Both channels back in one transform: left + i right, mirrored so each comes out real.
        for bin in 0..=half {
            let (left, right) = (self.shifted[0][bin], self.shifted[1][bin]);
            self.buffer[bin] = Complex::new(left.re - right.im, left.im + right.re);
            if bin > 0 && bin < half {
                self.buffer[size - bin] = Complex::new(left.re + right.im, right.re - left.im);
            }
        }
        for shifted in &mut self.shifted {
            shifted.fill(Complex::ZERO);
        }
        self.fft.inverse(&mut self.buffer);
        for (i, gain) in self.fades.iter().enumerate() {
            let value = self.buffer[(2 * size - self.reach + i - self.centre) % size];
            let at = (self.due + late + i) % self.output[0].len();
            self.output[0][at] += value.re * gain;
            self.output[1][at] += value.im * gain;
        }
    }

    pub fn reset(&mut self) {
        for line in self.input.iter_mut().chain(&mut self.output) {
            line.fill(0.0);
        }
        for phases in self.last_phases.iter_mut().chain(&mut self.turns) {
            phases.fill(0.0);
        }
        (self.position, self.due) = (0, 0);
        self.countdown = self.hop;
    }
}

/// The same angle between -pi and pi.
fn wrap(angle: f32) -> f32 {
    angle - TAU * (angle / TAU).round()
}
