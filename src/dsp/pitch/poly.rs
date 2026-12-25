use std::f32::consts::TAU;

use super::super::Frame;
use super::super::fft::{Complex, Fft};
use super::{LATEST_SECONDS, VOICES};

/// Long enough to tell apart the partials of the lowest guitar and bass notes, which needs bins
/// narrower than 12 Hz. It is also the delay this mode adds.
const FRAME_SECONDS: f32 = 0.085;
const OVERLAP: usize = 4;
/// Bins this far below the loudest (-80 dB) can't be peaks.
const FLOOR: f32 = 1e-4;

/// Shifts chords as well as single notes, by moving every peak of the spectrum and the bins
/// around it to the new frequency (Laroche and Dolson's phase-locked vocoder). Each peak keeps
/// the phase relation to its neighbours, which keeps the sound from going hollow, and its phase
/// turns at the new frequency from frame to frame. It needs a whole frame of sound before it can
/// play any of it.
pub struct PhaseVocoder {
    size: usize,
    hop: usize,
    fft: Fft,
    window: Vec<f32>,
    /// Undoes the transform's gain and the overlapping windows.
    scale: f32,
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
    /// Bins from 0 to half the frame size.
    spectra: [Vec<Complex>; 2],
    shifted: [Vec<Complex>; 2],
    last_phases: [Vec<f32>; 2],
    magnitudes: Vec<f32>,
    peaks: Vec<usize>,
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
        let hop = size / OVERLAP;
        let window: Vec<f32> =
            (0..size).map(|i| 0.5 - 0.5 * (TAU * i as f32 / size as f32).cos()).collect();
        let overlap: f32 = (0..OVERLAP).map(|frame| window[frame * hop].powi(2)).sum();
        let bins = size / 2 + 1;
        Self {
            size,
            hop,
            fft: Fft::new(size),
            scale: 1.0 / (size as f32 * overlap),
            window,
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
            last_phases: std::array::from_fn(|_| vec![0.0; bins]),
            magnitudes: vec![0.0; bins],
            peaks: Vec::with_capacity(bins),
            bounds: Vec::with_capacity(bins + 1),
            turns: std::array::from_fn(|_| vec![0.0; bins]),
            next_turns: std::array::from_fn(|_| vec![0.0; bins]),
        }
    }

    /// In samples.
    pub fn latency(&self) -> usize {
        self.size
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
        for (phases, spectrum) in self.last_phases.iter_mut().zip(&self.spectra) {
            for (phase, bin) in phases.iter_mut().zip(spectrum) {
                *phase = bin.arg();
            }
        }
    }

    /// Both channels in one transform, the right one as the imaginary part.
    fn analyse(&mut self) {
        let (size, half) = (self.size, self.size / 2);
        for i in 0..size {
            let at = (self.position + i) % size;
            // Turned by half a frame, so phases are measured at the frame's centre. Moving a peak
            // by a bin then leaves its phase alone.
            self.buffer[(i + half) % size] = Complex::new(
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

    /// Adds one voice's copy of every peak, moved to `ratio` times its frequency.
    fn shift(&mut self, voice: usize, ratio: f32, levels: Frame) {
        let half = self.size / 2;
        let per_bin = TAU * self.hop as f32 / self.size as f32;
        if self.peaks.is_empty() {
            self.next_turns[voice].fill(0.0);
        }
        for (index, &peak) in self.peaks.iter().enumerate() {
            // The peak's exact frequency, in bins, from how far its phase moved since the last
            // frame beyond what its bin explains.
            let channel = usize::from(self.spectra[1][peak].norm() > self.spectra[0][peak].norm());
            let phase = self.spectra[channel][peak].arg();
            let moved = wrap(phase - self.last_phases[channel][peak] - per_bin * peak as f32);
            let frequency = peak as f32 + moved / per_bin;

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
        for i in 0..size {
            let value = self.buffer[(i + half) % size];
            let at = (self.due + late + i) % self.output[0].len();
            let gain = self.window[i] * self.scale;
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
