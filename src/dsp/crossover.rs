//! Splits the input between layers by frequency.

use super::slot::Fader;
use super::smooth::Smooth;
use super::svf::{BUTTERWORTH_Q, Coefficients, Glide, Svf};
use super::{BLOCK, Frame, LAYERS, lerp};

/// The lowest and the highest frequency of every layer.
const EDGES: usize = 2 * LAYERS;

/// The frequencies a layer hears, in hertz. Without an edge it goes on to the end.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Range {
    pub lowest: Option<f32>,
    pub highest: Option<f32>,
}

impl Range {
    fn edges(self) -> [Option<f32>; 2] {
        [self.lowest, self.highest]
    }
}

struct Edge {
    /// In octaves.
    hz: Smooth,
    amount: Fader,
}

/// Fourth-order Linkwitz-Riley crossovers: what one layer hears below a frequency and another above
/// it adds up to the original, turned in phase like an allpass filter. So that they still add up
/// with a third layer, every layer goes through the allpass of each edge that isn't its own.
/// Costs nothing without ranges.
pub struct Crossover {
    sample_rate: f32,
    edges: [Edge; EDGES],
    /// By layer, edge, side and stage.
    filters: [[[[Svf; 2]; 2]; EDGES]; LAYERS],
    /// The low, high and all pass of each edge.
    glides: [[Glide; 3]; EDGES],
}

impl Crossover {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            edges: std::array::from_fn(|_| Edge {
                hz: Smooth::new(sample_rate, 30.0),
                amount: Fader::new(sample_rate),
            }),
            filters: Default::default(),
            glides: Default::default(),
        }
    }

    /// What each layer hears of `input`. A layer that is off has no edges, as nothing is missing
    /// from the others then.
    pub fn split(
        &mut self,
        ranges: [Range; LAYERS],
        input: &[Frame],
        heard: &mut [[Frame; BLOCK]; LAYERS],
    ) {
        for heard in heard.iter_mut() {
            heard[..input.len()].copy_from_slice(input);
        }
        let wanted = ranges.map(Range::edges);
        for (index, wanted) in wanted.as_flattened().iter().enumerate() {
            let edge = &mut self.edges[index];
            edge.amount.set(wanted.is_some());
            if edge.amount.is_off() {
                edge.hz.reset();
                self.glides[index].iter_mut().for_each(Glide::reset);
                for layer in &mut self.filters {
                    layer[index] = Default::default();
                }
                continue;
            }
            if let Some(hz) = wanted {
                edge.hz.set(hz.log2());
            }
            let hz = edge.hz.advance(input.len()).exp2();
            for (glide, coefficients) in self.glides[index].iter_mut().zip([
                Coefficients::low_pass(self.sample_rate, hz, BUTTERWORTH_Q),
                Coefficients::high_pass(self.sample_rate, hz, BUTTERWORTH_Q),
                Coefficients::all_pass(self.sample_rate, hz, BUTTERWORTH_Q),
            ]) {
                glide.aim(coefficients, input.len());
            }
            for frame in 0..input.len() {
                let [low, high, all] = self.glides[index].each_mut().map(Glide::next);
                let amount = edge.amount.next();
                for (layer, (heard, filters)) in heard.iter_mut().zip(&mut self.filters).enumerate()
                {
                    for (sample, [first, second]) in
                        heard[frame].iter_mut().zip(&mut filters[index])
                    {
                        let passed = if layer != index / 2 {
                            first.process(&all, *sample)
                        } else {
                            let own = if index % 2 == 0 { &high } else { &low };
                            second.process(own, first.process(own, *sample))
                        };
                        *sample = lerp(*sample, passed, amount);
                    }
                }
            }
        }
    }

    pub fn reset(&mut self) {
        for edge in &mut self.edges {
            edge.hz.reset();
            edge.amount.reset();
        }
        self.filters = Default::default();
        self.glides = Default::default();
    }
}
