//! The pitch of a whole recording, which knows what comes after each moment.

/// Pitch worked out with the sound before and after each moment at hand, every 5 ms: the period in
/// samples and how unlike itself the wave is a period later. Only where it is sure of a note.
pub fn sung_pitch(input: &[f32], rate: f32, lowest_hz: f32) -> Vec<Option<(f32, f32)>> {
    const FACTOR: usize = 4;
    const THREADS: usize = 4;
    let low = input.as_chunks::<FACTOR>().0.iter().map(|x| x.iter().sum::<f32>() / FACTOR as f32);
    // Without the rumble below any voice.
    let keep = (-std::f32::consts::TAU * 60.0 * FACTOR as f32 / rate).exp();
    let mut slow = 0.0;
    let x: Vec<f32> = low
        .map(|x| {
            slow = x + keep * (slow - x);
            x - slow
        })
        .collect();
    let rate = rate / FACTOR as f32;
    let (window, longest) = ((0.03 * rate) as usize, (rate / lowest_hz) as usize);
    let shortest = (rate / 1_000.0) as usize;
    let (step, edge) = (rate / 200.0, window / 2 + longest);
    let estimate = |index: usize| {
        let middle = (index as f32 * step) as usize;
        if middle < edge || middle + edge >= x.len() {
            return None;
        }
        let around = &x[middle - window / 2..middle + window / 2];
        if around.iter().map(|x| x * x).sum::<f32>() / (window as f32) < 3e-5 {
            return None;
        }
        let mut total = 0.0;
        let mut difference = vec![1.0; longest + 1];
        for lag in 1..=longest {
            let start = middle - window / 2 - lag / 2;
            let (a, b) = (&x[start..start + window], &x[start + lag..start + lag + window]);
            let sum: f32 = a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum();
            total += sum;
            difference[lag] = sum * lag as f32 / total.max(1e-12);
        }
        let mut lag = (shortest..longest).find(|lag| difference[*lag] < 0.15)?;
        while lag + 1 < longest && difference[lag + 1] < difference[lag] {
            lag += 1;
        }
        let (a, b, c) = (difference[lag - 1], difference[lag], difference[lag + 1]);
        let nudge = (0.5 * (a - c) / (a - 2.0 * b + c).max(1e-9)).clamp(-0.5, 0.5);
        Some(((lag as f32 + nudge) * FACTOR as f32, b))
    };
    // Minutes of sound take seconds, so several threads share them.
    let count = (x.len() as f32 / step) as usize;
    let share = count.div_ceil(THREADS).max(1);
    let raw: Vec<Option<(f32, f32)>> = std::thread::scope(|scope| {
        let parts: Vec<_> = (0..count)
            .step_by(share)
            .map(|from| {
                let estimate = &estimate;
                scope.spawn(move || {
                    (from..(from + share).min(count)).map(estimate).collect::<Vec<_>>()
                })
            })
            .collect();
        parts.into_iter().flat_map(|part| part.join().expect("no estimate panics")).collect()
    });
    // A single estimate that its neighbours don't bear out isn't sure.
    (0..raw.len())
        .map(|at| {
            let near = &raw[at.checked_sub(3)?..(at + 4).min(raw.len())];
            let here = raw[at]?;
            near.iter()
                .all(|other| other.is_some_and(|o| (12.0 * (o.0 / here.0).log2()).abs() < 1.0))
                .then_some(here)
        })
        .collect()
}
