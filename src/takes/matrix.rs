//! Multiplies matrices for a network, on processors with AVX2 and FMA about ten times as fast as
//! without.

/// How many outputs are worked out side by side, and for how many rows at once: with these, the
/// sums just fit the processor's registers.
const SIDE: usize = 16;
const ROWS: usize = 6;

/// Adds to `rows` of [`SIDE`] outputs. The arguments are the inputs, the steps from one row of them
/// to the next, how many there are, the weights, the outputs and the steps between their rows.
type Kernel = unsafe fn(*const f32, usize, usize, *const f32, *mut f32, usize);

/// Weights from some inputs to some outputs.
pub struct Matrix {
    pub inputs: usize,
    /// Rounded up to a multiple of [`SIDE`]. The outputs too many stay 0.
    pub width: usize,
    /// For [`SIDE`] outputs at a time, those of the first input, of the second and so on.
    weights: Vec<f32>,
}

impl Matrix {
    /// From the weights of all inputs for the first output, then for the second and so on.
    pub fn new(inputs: usize, outputs: usize, weights: &[f32]) -> Self {
        assert_eq!(weights.len(), inputs * outputs);
        let width = outputs.next_multiple_of(SIDE);
        let mut packed = vec![0.0; inputs * width];
        for (output, weights) in weights.chunks_exact(inputs).enumerate() {
            let start = output / SIDE * SIDE * inputs + output % SIDE;
            for (packed, weight) in packed[start..].iter_mut().step_by(SIDE).zip(weights) {
                *packed = *weight;
            }
        }
        Self { inputs, width, weights: packed }
    }

    /// Adds what comes out for each row of inputs, which are `step` apart and may overlap, to a row
    /// of `width` in `out`.
    pub fn add(&self, input: &[f32], step: usize, out: &mut [f32]) {
        self.add_with(kernels(), input, step, out);
    }

    fn add_with(&self, kernels: &[Kernel; ROWS], input: &[f32], step: usize, out: &mut [f32]) {
        let rows = out.len() / self.width;
        if rows == 0 {
            return;
        }
        assert!(input.len() >= (rows - 1) * step + self.inputs);
        for (block, weights) in self.weights.chunks_exact(SIDE * self.inputs).enumerate() {
            let mut row = 0;
            while row < rows {
                // A row on its own takes about as long as four.
                let count = if rows - row == ROWS + 1 { 4 } else { ROWS.min(rows - row) };
                let kernel = kernels[count - 1];
                // SAFETY: the kernel reads `inputs` from each of its rows, the last of which ends
                // within `input` as asserted, and `SIDE * inputs` weights, which is what a chunk
                // has. It writes `SIDE` outputs from `block * SIDE` on, less than `width`, in rows
                // that `out` has. `kernels` only gives what this processor can run.
                unsafe {
                    kernel(
                        input.as_ptr().add(row * step),
                        step,
                        self.inputs,
                        weights.as_ptr(),
                        out.as_mut_ptr().add(row * self.width + block * SIDE),
                        self.width,
                    );
                }
                row += count;
            }
        }
    }
}

/// Whether the processor has what the fast versions need.
pub fn is_fast() -> bool {
    #[cfg(target_arch = "x86_64")]
    return is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma");
    #[cfg(not(target_arch = "x86_64"))]
    false
}

/// Fills `out` with the sum of rows that start `step` apart, each by its factor.
pub fn mix<const N: usize>(out: &mut [f32], rows: &[f32], step: usize, factors: &[f32; N]) {
    assert!(rows.len() >= (N - 1) * step + out.len());
    #[cfg(target_arch = "x86_64")]
    if is_fast() {
        // SAFETY: the processor has what this needs, and the rows are as long as `out`.
        return unsafe { fast::mix(out, rows, step, factors) };
    }
    mix_from(0, out, rows, step, factors);
}

fn mix_from<const N: usize>(
    start: usize,
    out: &mut [f32],
    rows: &[f32],
    step: usize,
    factors: &[f32; N],
) {
    for at in start..out.len() {
        out[at] = (0..N).map(|row| rows[row * step + at] * factors[row]).sum();
    }
}

/// For one row, two and so on.
fn kernels() -> &'static [Kernel; ROWS] {
    #[cfg(target_arch = "x86_64")]
    if is_fast() {
        return &fast::KERNELS;
    }
    &PLAIN
}

const PLAIN: [Kernel; ROWS] =
    [plain::<1>, plain::<2>, plain::<3>, plain::<4>, plain::<5>, plain::<6>];

unsafe fn plain<const N: usize>(
    input: *const f32,
    step: usize,
    inputs: usize,
    weights: *const f32,
    out: *mut f32,
    width: usize,
) {
    for row in 0..N {
        let mut sums = [0.0f32; SIDE];
        // SAFETY: the caller vouches for all of these.
        let out = unsafe {
            for i in 0..inputs {
                let value = *input.add(row * step + i);
                let weights = &*weights.add(i * SIDE).cast::<[f32; SIDE]>();
                sums.iter_mut().zip(weights).for_each(|(sum, weight)| *sum += value * weight);
            }
            &mut *out.add(row * width).cast::<[f32; SIDE]>()
        };
        out.iter_mut().zip(sums).for_each(|(out, sum)| *out += sum);
    }
}

#[cfg(target_arch = "x86_64")]
mod fast {
    use std::arch::x86_64::*;

    use super::{Kernel, ROWS, SIDE, mix_from};

    pub const KERNELS: [Kernel; ROWS] =
        [kernel::<1>, kernel::<2>, kernel::<3>, kernel::<4>, kernel::<5>, kernel::<6>];

    /// There have to be `N` rows as long as `out`.
    #[target_feature(enable = "avx2,fma")]
    pub unsafe fn mix<const N: usize>(
        out: &mut [f32],
        rows: &[f32],
        step: usize,
        factors: &[f32; N],
    ) {
        let eights = out.len() / 8;
        for at in (0..eights).map(|eight| 8 * eight) {
            let mut sum = _mm256_setzero_ps();
            for (row, factor) in factors.iter().enumerate() {
                // SAFETY: eight more fit in `out`, and so in the row.
                let value = unsafe { _mm256_loadu_ps(rows.as_ptr().add(row * step + at)) };
                sum = _mm256_fmadd_ps(value, _mm256_set1_ps(*factor), sum);
            }
            // SAFETY: as above.
            unsafe { _mm256_storeu_ps(out.as_mut_ptr().add(at), sum) };
        }
        mix_from(8 * eights, out, rows, step, factors);
    }

    #[target_feature(enable = "avx2,fma")]
    unsafe fn kernel<const N: usize>(
        input: *const f32,
        step: usize,
        inputs: usize,
        weights: *const f32,
        out: *mut f32,
        width: usize,
    ) {
        let mut sums = [[_mm256_setzero_ps(); 2]; N];
        // SAFETY: the caller vouches for all of these.
        unsafe {
            for i in 0..inputs {
                let left = _mm256_loadu_ps(weights.add(i * SIDE));
                let right = _mm256_loadu_ps(weights.add(i * SIDE + 8));
                for (row, sums) in sums.iter_mut().enumerate() {
                    let value = _mm256_broadcast_ss(&*input.add(row * step + i));
                    sums[0] = _mm256_fmadd_ps(value, left, sums[0]);
                    sums[1] = _mm256_fmadd_ps(value, right, sums[1]);
                }
            }
            for (row, sums) in sums.iter().enumerate() {
                for (half, sum) in sums.iter().enumerate() {
                    let out = out.add(row * width + 8 * half);
                    _mm256_storeu_ps(out, _mm256_add_ps(_mm256_loadu_ps(out), *sum));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiplies_as_by_hand() {
        let value = |i: usize| ((i * 7919) % 101) as f32 / 50.0 - 1.0;
        for (inputs, outputs, step, rows) in [(3, 16, 1, 7), (5, 40, 9, 12), (30, 33, 10, 1)] {
            let weights: Vec<f32> = (0..inputs * outputs).map(value).collect();
            let input: Vec<f32> = (0..rows * step + inputs).map(|i| value(i + 13)).collect();
            let matrix = Matrix::new(inputs, outputs, &weights);
            for kernels in [&PLAIN, kernels()] {
                let mut out = vec![1.0; rows * matrix.width];
                matrix.add_with(kernels, &input, step, &mut out);
                for (row, out) in out.chunks(matrix.width).enumerate() {
                    for (output, out) in out.iter().enumerate() {
                        let sum: f32 = match weights.chunks(inputs).nth(output) {
                            Some(weights) => {
                                weights.iter().zip(&input[row * step..]).map(|(a, b)| a * b).sum()
                            }
                            None => 0.0,
                        };
                        assert!((out - 1.0 - sum).abs() < 1e-4, "{out} for {sum}");
                    }
                }
            }
        }
    }

    #[test]
    fn mixes_rows_of_any_length() {
        let rows: Vec<f32> = (0..60).map(|i| i as f32).collect();
        for length in [1, 7, 8, 19] {
            let mut out = vec![9.0; length];
            mix(&mut out, &rows, 20, &[2.0, 0.0, -1.0]);
            let by_hand: Vec<f32> = (0..length).map(|i| i as f32 - 40.0).collect();
            assert_eq!(out, by_hand);
        }
    }
}
