use std::sync::Arc;

use super::auto_level::{AutoLevel, AutoLevelSettings};
use super::copies::{Lines, Mailbox, Plan, Publisher};
use super::crossover::{Crossover, Range};
use super::layer::{Cycles, Heard, Layer, LayerSettings, Reduction};
use super::limiter::{Limiter, LimiterSettings};
use super::looper::{LoopControl, Looper, LooperSettings};
use super::modulation::{MACROS, Values};
use super::slot::Fader;
use super::smooth::Smooth;
use super::triggers::{Sight, TRIGGERS};
use super::{BLOCK, Frame, LAYERS, db_to_gain, lerp, on_heap};

/// Louder input than this (+60 dB) is a fault upstream, and would overflow in the feedback loops.
const LOUDEST_INPUT: f32 = 1000.0;

/// Keeps out what isn't sound: faults, and numbers so small that processors take many times longer
/// to work with them.
fn tame(sample: f32) -> f32 {
    if sample.is_normal() { sample.clamp(-LOUDEST_INPUT, LOUDEST_INPUT) } else { 0.0 }
}

/// What all layers share, and each layer's own settings.
#[derive(Clone)]
pub struct Settings {
    /// In beats per minute, for the copies.
    pub tempo: f32,
    pub bypass: bool,
    pub input_db: f32,
    pub output_db: f32,
    /// Finds the gains by itself, if it is on.
    pub auto_level: Option<AutoLevelSettings>,
    pub limiter: (bool, LimiterSettings),
    pub looper: LooperSettings,
    /// From 0 to 1.
    pub macros: [f32; MACROS],
    /// The layer whose sources the window shows.
    pub watched: Option<usize>,
    pub layers: [LayerSettings; LAYERS],
}

/// Layers that all play the same input, mixed into one limiter.
pub struct Chain {
    input: Smooth,
    auto_level: AutoLevel,
    /// What it adds behind the layers.
    even: Smooth,
    /// Gives each layer the frequencies it hears.
    crossover: Crossover,
    layers: Box<[Layer; LAYERS]>,
    looper: Looper,
    limiter: Limiter,
    output: Smooth,
    bypass: Fader,
    /// `dry` is the untouched input, delayed by the plugin's latency so that bypassing causes no
    /// jump, `waiting` belongs to the layers, and the others are what they hear: see [`Heard`].
    lines: Lines,
    /// What the slowest layer adds to the latency with the settings last given.
    layer_latency: usize,
    mailbox: Arc<Mailbox>,
    /// The plan taken over last, until everything it replaces is silent and handed back.
    replaced: Option<Box<Plan>>,
}

/// What the meters show for one stretch of audio.
#[derive(Default)]
pub struct Levels {
    pub output_peak: Frame,
    pub limiter_db: f32,
    pub layers: [Reduction; LAYERS],
    pub layer_peaks: [f32; LAYERS],
    /// Those of the layer that is watched.
    pub triggers: Option<[Sight; TRIGGERS]>,
    /// Where its sources are.
    pub sources: Option<Values>,
}

impl Chain {
    pub fn new(sample_rate: f32) -> Self {
        super::shaper::prepare();
        let limiter = Limiter::new(sample_rate);
        let layers: Box<[Layer; LAYERS]> = on_heap(|_| Layer::new(sample_rate));
        let longest = limiter.latency() + layers[0].longest_latency();
        Self {
            input: Smooth::new(sample_rate, 20.0),
            auto_level: AutoLevel::new(sample_rate),
            even: Smooth::new(sample_rate, 20.0),
            crossover: Crossover::new(sample_rate),
            layers,
            output: Smooth::new(sample_rate, 20.0),
            bypass: Fader::new(sample_rate),
            lines: Lines::new(longest),
            layer_latency: 0,
            looper: Looper::new(sample_rate),
            mailbox: Arc::default(),
            replaced: None,
            limiter,
        }
    }

    /// What gives this chain its copies. There must only be one.
    pub fn publisher(&self, sample_rate: f32) -> Publisher {
        let layer = self.layers[0].longest_latencies();
        Publisher::new(self.mailbox.clone(), sample_rate, self.limiter.latency(), layer)
    }

    /// Hands back what the last plan replaced, and takes over the next.
    fn exchange_plans(&mut self) {
        if let Some(plan) = &mut self.replaced {
            let layers = self.layers.iter_mut().zip(&mut plan.layers);
            // Every layer must get its turn, so this can't stop at the first that isn't ready.
            if !layers.fold(true, |ready, (layer, plan)| layer.hand_back(plan) && ready) {
                return;
            }
            self.mailbox.give_back(&mut self.replaced);
        }
        if self.replaced.is_none()
            && let Some(mut plan) = self.mailbox.take()
        {
            for (layer, plan) in self.layers.iter_mut().zip(&mut plan.layers) {
                layer.take_over(plan);
            }
            if let Some(lines) = &mut plan.lines {
                self.lines.move_into(lines);
            }
            self.replaced = Some(plan);
        }
    }

    /// Lets the window work the looper.
    pub fn attach_looper(&mut self, control: Arc<LoopControl>) {
        self.looper.attach(control);
    }

    /// Says that a layer is about to get a new sound, so the echoes of the old one ring out.
    pub fn change_sound(&mut self, layer: usize) {
        self.layers[layer].change_sound();
        self.auto_level.change_sound();
    }

    /// Whether an effect that can sound on forever is on.
    pub fn rings(&self, settings: &Settings) -> bool {
        let mut layers = self.layers.iter().zip(&settings.layers);
        self.looper.is_active() || layers.any(|(layer, settings)| layer.rings(settings))
    }

    /// In samples, for the settings last given: that of the slowest layer that is on. The others
    /// wait for it, or they would comb against each other.
    pub fn latency(&self) -> usize {
        self.limiter.latency() + self.layer_latency
    }

    /// Puts the waves that follow the tempo where they belong `beats` into the song, for the next
    /// sample.
    pub fn align(&mut self, cycles: &[Cycles; LAYERS], tempo: f32, beats: f64) {
        for (layer, cycles) in self.layers.iter_mut().zip(cycles) {
            layer.align(cycles, tempo, beats);
        }
    }

    /// Takes any number of samples, the same for both channels.
    /// The voice for the vocoder comes from the sidechain, when the host sends one.
    pub fn process(
        &mut self,
        settings: &Settings,
        left: &mut [f32],
        right: &mut [f32],
        sidechain: Option<[&[f32]; 2]>,
    ) -> Levels {
        self.exchange_plans();
        for layer in &mut self.layers {
            layer.read_copies(settings.tempo);
        }
        // What the sources move changes with every block.
        let mut layers = self.layers.iter().zip(&settings.layers);
        let is_moved = layers.any(|(layer, settings)| layer.is_moved(settings));
        let mut moved = (is_moved || settings.watched.is_some()).then(|| settings.clone());
        if settings.auto_level.is_none() {
            // What it learned may be about another guitar by the time it is switched on again.
            self.auto_level.reset();
        }
        let mut levels = Levels::default();
        for (index, (left, right)) in
            left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)).enumerate()
        {
            let mut frames = [[0.0; 2]; BLOCK];
            let frames = &mut frames[..left.len()];
            for ((frame, left), right) in frames.iter_mut().zip(left.iter()).zip(right.iter()) {
                *frame = [*left, *right];
            }
            let mut input_db = settings.input_db;
            if let Some(auto) = settings.auto_level.as_ref().filter(|_| !settings.bypass) {
                input_db += self.auto_level.hear_input(auto, db_to_gain(input_db), frames);
            }
            let input_gain = db_to_gain(input_db);
            let mut voice = [0.0; BLOCK];
            if let Some([key_left, key_right]) = sidechain {
                let start = index * BLOCK;
                let keys = key_left[start..].iter().zip(&key_right[start..]);
                for (voice, (left, right)) in voice[..frames.len()].iter_mut().zip(keys) {
                    *voice = tame(0.5 * (left + right));
                }
            }
            if let Some(Settings { layers, macros, tempo, watched, .. }) = &mut moved {
                let mut played = [0.0; BLOCK];
                for (played, [left, right]) in played.iter_mut().zip(frames.iter()) {
                    *played = tame(0.5 * (left + right)) * input_gain;
                }
                for (index, (layer, settings)) in self.layers.iter_mut().zip(layers).enumerate() {
                    let is_watched = *watched == Some(index);
                    let played = &played[..frames.len()];
                    layer.move_knobs(settings, macros, played, *tempo, is_watched);
                }
            }
            self.process_block(moved.as_ref().unwrap_or(settings), input_gain, frames, &voice);
            for ((frame, left), right) in frames.iter().zip(left).zip(right) {
                [*left, *right] = *frame;
                for (peak, sample) in levels.output_peak.iter_mut().zip(frame) {
                    *peak = peak.max(sample.abs());
                }
            }
            for (layer, most) in self.layers.iter().zip(&mut levels.layers) {
                layer.measure(most);
            }
            for (layer, peak) in self.layers.iter().zip(&mut levels.layer_peaks) {
                *peak = peak.max(layer.peak);
            }
            levels.limiter_db = levels.limiter_db.max(self.limiter.peak_reduction_db);
        }
        levels.triggers =
            settings.watched.map(|layer| self.layers[layer].sights(&settings.layers[layer]));
        levels.sources = settings.watched.map(|layer| self.layers[layer].source_values());
        levels
    }

    fn process_block(
        &mut self,
        settings: &Settings,
        input_gain: f32,
        frames: &mut [Frame],
        voice: &[f32; BLOCK],
    ) {
        self.layer_latency = 0;
        for (layer, settings) in self.layers.iter_mut().zip(&settings.layers) {
            let latency = layer.prepare(settings);
            if settings.on {
                self.layer_latency = self.layer_latency.max(latency);
            }
        }
        let latency = self.latency();
        let mut dry = [[0.0; 2]; BLOCK];
        let dry = &mut dry[..frames.len()];
        for (delayed, frame) in dry.iter_mut().zip(frames.iter_mut()) {
            for ((delayed, sample), line) in delayed.iter_mut().zip(frame).zip(&mut self.lines.dry)
            {
                *sample = tame(*sample);
                line.push(*sample);
                *delayed = line.read(latency);
            }
        }

        self.bypass.set(settings.bypass);
        if self.bypass.is_fully_on() {
            // The limiter keeps its delayed sound current, and the rest starts over with a fade.
            self.limiter.process(false, &settings.limiter.1, frames);
            let layers = self.layers.iter_mut().zip(&mut self.lines.waiting);
            for ((layer, waiting), settings) in layers.zip(&settings.layers) {
                layer.switch_off(settings, waiting);
            }
            frames.copy_from_slice(dry);
            return;
        }

        self.input.set(input_gain);
        for (frame, voice) in frames.iter_mut().zip(voice) {
            let gain = self.input.next();
            *frame = frame.map(|sample| sample * gain);
            self.lines.played.push(0.5 * (frame[0] + frame[1]));
            self.lines.voice.push(*voice);
        }
        if settings.auto_level.is_some() {
            self.auto_level.before(frames);
        }
        let mut mix = [[0.0; 2]; BLOCK];
        let mix = &mut mix[..frames.len()];
        let Lines { played, voice, waiting, .. } = &mut self.lines;
        let ranges = settings.layers.each_ref().map(|layer| match layer.on {
            true => layer.range,
            false => Range::default(),
        });
        let mut mono = [0.0; BLOCK];
        for (mono, frame) in mono.iter_mut().zip(&*frames) {
            *mono = 0.5 * (frame[0] + frame[1]);
        }
        let mut ranged = [[[0.0; 2]; BLOCK]; LAYERS];
        self.crossover.split(ranges, frames, &mut ranged);
        let any_solo = settings.layers.iter().any(|layer| layer.on && layer.solo);
        let layers = self.layers.iter_mut().zip(waiting);
        for (((layer, waiting), settings), ranged) in layers.zip(&settings.layers).zip(&ranged) {
            let heard = Heard { frames: &ranged[..frames.len()], played, voice };
            let audible = !settings.mute && (settings.solo || !any_solo);
            layer.process(settings, audible, self.layer_latency, &heard, waiting, mix);
        }
        frames.copy_from_slice(mix);
        // Before the looper, as a loop isn't part of the sound.
        let even_db = match &settings.auto_level {
            Some(auto) => self.auto_level.hear_output(auto, frames),
            None => 0.0,
        };
        self.even.set(db_to_gain(even_db));
        if even_db != 0.0 || !self.even.is_settled() {
            for frame in frames.iter_mut() {
                let gain = self.even.next();
                *frame = frame.map(|sample| sample * gain);
            }
        }
        self.looper.process(&settings.looper, settings.tempo, mono.into_iter(), frames);
        // A sudden loud sound comes before it can be turned down.
        let is_limited = settings.limiter.0 || settings.auto_level.is_some();
        self.limiter.process(is_limited, &settings.limiter.1, frames);

        self.output.set(db_to_gain(settings.output_db));
        for (frame, dry) in frames.iter_mut().zip(dry) {
            let gain = self.output.next();
            let amount = self.bypass.next();
            for (sample, dry) in frame.iter_mut().zip(dry) {
                let mixed = lerp(*sample * gain, *dry, amount);
                // Fades end in denormal numbers, which would slow down whatever comes next.
                *sample = if mixed.is_subnormal() { 0.0 } else { mixed };
            }
        }
    }

    pub fn reset(&mut self) {
        self.input.reset();
        self.auto_level.reset();
        self.even.reset();
        self.crossover.reset();
        for (layer, waiting) in self.layers.iter_mut().zip(&mut self.lines.waiting) {
            layer.reset(waiting);
        }
        self.looper.reset();
        self.limiter.reset();
        self.output.reset();
        self.bypass.reset();
        for line in &mut self.lines.dry {
            line.clear();
        }
        self.lines.played.clear();
        self.lines.voice.clear();
    }
}
