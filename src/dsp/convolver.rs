//! Plays sound through a recorded response, such as a speaker's, without adding any delay.
//!
//! The first samples of the response are applied one by one, the next in short blocks through the
//! frequency domain, and the rest in long blocks. A long block has as much time as it lasts before
//! it is heard, so its work is spread evenly over that time instead of coming all at once.

use super::fft::{Complex, Fft};
use super::{BLOCK, Frame};

/// The samples applied one by one, and the length of the short blocks.
const SHORT: usize = BLOCK;
const LONG: usize = 512;
/// Where the long blocks start. The first is heard one whole block after its last sample came in.
const LONG_START: usize = 2 * LONG;
/// A long block's work happens in this many turns: the way into the frequency domain, all but two
/// for the products, and the way back.
const TURNS: usize = LONG / SHORT;

/// Part of a response in blocks of one length. Left and right go through the transform together,
/// as the real and the imaginary part.
struct Blocks {
    size: usize,
    fft: Fft,
    /// Each block's spectrum, one after the other: what the sound's own spectrum is multiplied
    /// with. The mean of both sides.
    same: Vec<Complex>,
    /// What its mirror image is multiplied with, half the difference of the sides. Empty if there
    /// is none.
    mirrored: Vec<Complex>,
    /// The spectra of the latest input blocks, going round.
    heard: Vec<Complex>,
    newest: usize,
    filled: usize,
    sum: Vec<Complex>,
}

impl Blocks {
    fn new(size: usize, response: &[Frame]) -> Self {
        let bins = 2 * size;
        let count = response.len().div_ceil(size);
        let fft = Fft::new(bins);
        let is_mono = response.iter().all(|[left, right]| left == right);
        let mut same = Vec::with_capacity(count * bins);
        let mut mirrored = Vec::new();
        for block in response.chunks(size) {
            let spectrum = |of: fn(&Frame) -> f32, into: &mut Vec<Complex>| {
                let start = into.len();
                let scale = 0.5 / bins as f32;
                into.extend(block.iter().map(|frame| Complex::new(scale * of(frame), 0.0)));
                into.resize(start + bins, Complex::ZERO);
                fft.forward(&mut into[start..]);
            };
            spectrum(|[left, right]| left + right, &mut same);
            if !is_mono {
                spectrum(|[left, right]| left - right, &mut mirrored);
            }
        }
        Self {
            size,
            fft,
            same,
            mirrored,
            heard: vec![Complex::ZERO; count * bins],
            newest: 0,
            filled: 0,
            sum: vec![Complex::ZERO; bins],
        }
    }

    fn count(&self) -> usize {
        self.heard.len() / self.sum.len()
    }

    /// Starts on a block that has come in, given along with the one before it.
    fn begin(&mut self, input: &[Frame]) {
        let count = self.count();
        self.newest = (self.newest + 1) % count;
        self.filled = (self.filled + 1).min(count);
        let bins = self.sum.len();
        let heard = &mut self.heard[self.newest * bins..][..bins];
        for (heard, [left, right]) in heard.iter_mut().zip(input) {
            *heard = Complex::new(*left, *right);
        }
        self.fft.forward(heard);
        self.sum.fill(Complex::ZERO);
    }

    /// Adds what blocks `from` to `to` of the response make of the sound.
    fn add(&mut self, from: usize, to: usize) {
        let (count, bins) = (self.count(), self.sum.len());
        for block in from..to.min(self.filled) {
            let heard = &self.heard[(self.newest + count - block) % count * bins..][..bins];
            let same = &self.same[block * bins..][..bins];
            for ((sum, heard), same) in self.sum.iter_mut().zip(heard).zip(same) {
                *sum += *heard * *same;
            }
            if !self.mirrored.is_empty() {
                let mirrored = &self.mirrored[block * bins..][..bins];
                for (bin, (sum, mirrored)) in self.sum.iter_mut().zip(mirrored).enumerate() {
                    *sum += heard[(bins - bin) % bins].conj() * *mirrored;
                }
            }
        }
    }

    fn finish(&mut self, output: &mut [Frame]) {
        self.fft.inverse(&mut self.sum);
        for (output, sum) in output.iter_mut().zip(&self.sum[self.size..]) {
            *output = [sum.re, sum.im];
        }
    }

    fn reset(&mut self) {
        self.filled = 0;
        self.sum.fill(Complex::ZERO);
    }
}

/// The long blocks with the sound on its way through them.
struct Tail {
    blocks: Blocks,
    /// The block before, then the one coming in.
    input: Vec<Frame>,
    /// How much of a block has come in.
    position: usize,
    playing: Vec<Frame>,
    /// Plays once the block coming in is complete.
    next: Vec<Frame>,
}

impl Tail {
    fn new(response: &[Frame]) -> Self {
        Self {
            blocks: Blocks::new(LONG, response),
            input: vec![[0.0; 2]; 2 * LONG],
            position: 0,
            playing: vec![[0.0; 2]; LONG],
            next: vec![[0.0; 2]; LONG],
        }
    }

    /// Takes a short block in, and does one turn of the work.
    fn advance(&mut self, short: &[Frame]) {
        self.input[LONG + self.position..][..SHORT].copy_from_slice(short);
        self.position = (self.position + SHORT) % LONG;
        let turn = self.position / SHORT;
        let share = |turn: usize| self.blocks.count() * turn / (TURNS - 2);
        if turn == 0 {
            std::mem::swap(&mut self.playing, &mut self.next);
            self.blocks.begin(&self.input);
            self.input.copy_within(LONG.., 0);
        } else if turn == TURNS - 1 {
            self.blocks.finish(&mut self.next);
        } else {
            self.blocks.add(share(turn - 1), share(turn));
        }
    }

    fn reset(&mut self) {
        self.blocks.reset();
        self.position = 0;
        for sound in [&mut self.input, &mut self.playing, &mut self.next] {
            sound.fill([0.0; 2]);
        }
    }
}

pub struct Convolver {
    /// The start of the response.
    head: Vec<Frame>,
    /// The short block before, then the one coming in.
    input: [Frame; 2 * SHORT],
    position: usize,
    /// None if the response ends before.
    body: Option<Blocks>,
    from_body: [Frame; SHORT],
    tail: Option<Tail>,
}

impl Convolver {
    pub fn new(response: &[Frame]) -> Self {
        let part = |from: usize, to: usize| {
            response.get(from..to.min(response.len())).filter(|part| !part.is_empty())
        };
        Self {
            head: response[..SHORT.min(response.len())].into(),
            input: [[0.0; 2]; 2 * SHORT],
            position: 0,
            body: part(SHORT, LONG_START).map(|part| Blocks::new(SHORT, part)),
            from_body: [[0.0; 2]; SHORT],
            tail: part(LONG_START, response.len()).map(Tail::new),
        }
    }

    /// Replaces any number of frames.
    pub fn process(&mut self, mut frames: &mut [Frame]) {
        while !frames.is_empty() {
            let count = frames.len().min(SHORT - self.position);
            let (run, rest) = frames.split_at_mut(count);
            self.process_run(run);
            frames = rest;
        }
    }

    /// Frames that all belong to the same short block.
    fn process_run(&mut self, frames: &mut [Frame]) {
        let start = SHORT + self.position;
        self.input[start..][..frames.len()].copy_from_slice(frames);
        frames.copy_from_slice(&self.from_body[self.position..][..frames.len()]);
        if let Some(tail) = &self.tail {
            let playing = &tail.playing[tail.position + self.position..];
            for (frame, playing) in frames.iter_mut().zip(playing) {
                *frame = [frame[0] + playing[0], frame[1] + playing[1]];
            }
        }
        for (late, [left, right]) in self.head.iter().enumerate() {
            for (frame, heard) in frames.iter_mut().zip(&self.input[start - late..]) {
                *frame = [frame[0] + left * heard[0], frame[1] + right * heard[1]];
            }
        }

        self.position += frames.len();
        if self.position == SHORT {
            self.position = 0;
            if let Some(body) = &mut self.body {
                body.begin(&self.input);
                body.add(0, body.count());
                body.finish(&mut self.from_body);
            }
            if let Some(tail) = &mut self.tail {
                tail.advance(&self.input[SHORT..]);
            }
            self.input.copy_within(SHORT.., 0);
        }
    }

    pub fn reset(&mut self) {
        self.input = [[0.0; 2]; 2 * SHORT];
        self.position = 0;
        self.from_body = [[0.0; 2]; SHORT];
        if let Some(body) = &mut self.body {
            body.reset();
        }
        if let Some(tail) = &mut self.tail {
            tail.reset();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(seed: u32, count: usize) -> Vec<Frame> {
        let mut state = seed;
        let mut next = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            state as f32 / u32::MAX as f32 - 0.5
        };
        (0..count).map(|_| [next(), next()]).collect()
    }

    /// Against the definition, for responses that end in each part and runs of any length.
    #[test]
    fn matches_the_definition_without_delay() {
        for (length, stereo) in
            [(1, true), (20, true), (32, false), (33, true), (900, false), (1_024, true)]
                .into_iter()
                .chain([(1_025, true), (4_000, true), (4_000, false)])
        {
            let mut response = noise(3, length);
            if !stereo {
                response.iter_mut().for_each(|frame| frame[1] = frame[0]);
            }
            let input = noise(7, 6_000);
            let mut convolver = Convolver::new(&response);
            let mut output = input.clone();
            // What it heard before a reset must not come back.
            convolver.process(&mut output[..1_234]);
            convolver.reset();
            output.copy_from_slice(&input);
            let mut rest = &mut output[..];
            for size in [1, 32, 7, 64, 31, 500].into_iter().cycle() {
                let (run, after) = rest.split_at_mut(size.min(rest.len()));
                convolver.process(run);
                rest = after;
                if rest.is_empty() {
                    break;
                }
            }
            for at in (0..input.len()).step_by(37) {
                for side in 0..2 {
                    let expected: f32 = (0..=at.min(length - 1))
                        .map(|late| response[late][side] * input[at - late][side])
                        .sum();
                    let actual = output[at][side];
                    assert!(
                        (actual - expected).abs() < 2e-3,
                        "{length} long, at {at}: {actual} instead of {expected}"
                    );
                }
            }
        }
    }
}
