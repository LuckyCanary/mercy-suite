use super::super::bands::{BANDS, Bands, Filterbank, SILENCE, shares};

/// Wider low bands than the ear's own bring the octaves 10 to 15 ms after the pick instead of 25.
/// From about 15 Hz on, the notes of low chords blur into each other.
const NARROWEST_HZ: f32 = 10.0;

/// The octaves below chords as well as single notes, without delaying the sound: a band's wave
/// turned half as fast is an octave down.
pub struct Octaves {
    bank: Filterbank,
    /// For one down and two down.
    levels: [[f32; BANDS]; 2],
    /// Where the waves of the lower octaves have turned to.
    first: Bands,
    second: Bands,
}

/// Halves the angles of `whole`, whose sizes are 1. There are two such halves, opposite each other,
/// and the one that goes on from the last is right.
fn halve(whole: &Bands, half: &mut Bands) {
    for band in 0..BANDS {
        let (re, im) = (whole.re[band], whole.im[band]);
        let longer = (0.5 * (1.0 + re.abs())).sqrt();
        let shorter = 0.5 * im / longer;
        let (re, im) =
            if re >= 0.0 { (longer, shorter) } else { (shorter.abs(), longer.copysign(im)) };
        let goes_on = re * half.re[band] + im * half.im[band] >= 0.0;
        let sign = if goes_on { 1.0 } else { -1.0 };
        half.re[band] = sign * re;
        half.im[band] = sign * im;
    }
}

impl Octaves {
    pub fn new(sample_rate: f32) -> Self {
        let bank = Filterbank::new(sample_rate, NARROWEST_HZ);
        Self {
            levels: [0.5, 0.25].map(|turns| bank.levels(turns)),
            bank,
            first: Bands::ZERO,
            second: Bands::ZERO,
        }
    }

    /// One octave down and two down.
    pub fn process(&mut self, input: f32) -> [f32; 2] {
        let squares = self.bank.hear(input);
        let shares = shares(&squares);
        let bands = self.bank.bands();
        let mut whole = Bands::ZERO;
        let mut sizes = [0.0; BANDS];
        for band in 0..BANDS {
            let size = squares[band].sqrt();
            whole.re[band] = bands.re[band] / size.max(SILENCE);
            whole.im[band] = bands.im[band] / size.max(SILENCE);
            sizes[band] = size * shares[band];
        }
        halve(&whole, &mut self.first);
        halve(&self.first, &mut self.second);

        let mut octaves = [[0.0; BANDS]; 2];
        for band in 0..BANDS {
            octaves[0][band] = self.levels[0][band] * sizes[band] * self.first.re[band];
            octaves[1][band] = self.levels[1][band] * sizes[band] * self.second.re[band];
        }
        octaves.map(|bands| bands.iter().sum())
    }

    /// Between blocks: see [`Filterbank::tidy`].
    pub fn tidy(&mut self) {
        self.bank.tidy();
    }

    pub fn reset(&mut self) {
        self.bank.reset();
        self.first = Bands::ZERO;
        self.second = Bands::ZERO;
    }
}
