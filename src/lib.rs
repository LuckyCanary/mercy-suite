mod cost;
mod dsp;
mod editor;
mod files;
mod guard;
mod guitar_pro;
mod library;
mod modulation;
mod params;
mod pedal;
mod presets;
#[cfg(test)]
mod reference;
mod takes;
mod triggers;
mod wav;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use nice_plug::prelude::*;
use nice_plug_egui::{EguiEditor, EguiEditorState, RepaintNotifier};

use dsp::catch::{Catcher, Errand};
use dsp::chain::Chain;
use dsp::looper::Command;
use dsp::loudness::Matcher;
use dsp::report::Reporter;
use dsp::tempo::TempoFinder;
use dsp::timing::{Clicker, Song, Timer};
use dsp::tuner::Tuner;
use editor::{Meters, SuiteEditor};
use guard::Guard;
use params::SuiteParams;
use pedal::{Press, Presses};
use takes::MercyNotes;
use takes::tabber::Tabber;

const DEFAULT_TEMPO: f64 = 120.0;
/// The tempo of the playing is worked out a little with every so many samples.
const TEMPO_BLOCK: usize = 64;
/// How loud the count-in and the click are while recording for tab.
const TAB_CLICK: f32 = 0.2;
/// How long the sound takes to go and come back when the tuner mutes it.
const MUTE_SECONDS: f32 = 0.02;
/// Longer than the modulation and the pitch shifter hold on to sound, with the feedback all the
/// way up.
const SHORT_TAIL_SECONDS: f32 = 1.0;
const SIDECHAIN_NAMES: PortNames =
    PortNames { aux_inputs: &["Sidechain"], ..PortNames::const_default() };

struct MercySuite {
    params: Arc<SuiteParams>,
    meters: Arc<Meters>,
    editor_state: Arc<EguiEditorState>,
    repaint: RepaintNotifier,
    chain: Chain,
    tuner: Tuner,
    timer: Timer,
    clicker: Clicker,
    tabber: Tabber,
    tempo: TempoFinder,
    matcher: Matcher,
    /// A render has to sound as the project will, not as two sounds compare.
    is_live: bool,
    guard: Guard,
    is_following: bool,
    presses: Presses,
    catcher: Catcher,
    reporter: Reporter,
    /// How much is heard while the tuner mutes the plugin or lets go, so neither clicks.
    heard: f32,
    mono_input: bool,
    /// The latency the host was last told, in samples.
    latency: usize,
}

impl Default for MercySuite {
    fn default() -> Self {
        let params: Arc<SuiteParams> = Arc::default();
        Self {
            catcher: Catcher::new(48_000.0, &params.catch),
            reporter: Reporter::new(48_000.0),
            params,
            meters: Arc::default(),
            editor_state: EguiEditorState::from_size(editor::WINDOW_SIZE, 1.0),
            repaint: RepaintNotifier::new(),
            // The host's sample rate replaces this one in `activate`.
            chain: Chain::new(48_000.0),
            tuner: Tuner::new(48_000.0),
            timer: Timer::new(48_000.0),
            clicker: Clicker::new(48_000.0),
            tabber: Tabber::default(),
            tempo: TempoFinder::new(48_000.0),
            matcher: Matcher::new(48_000.0),
            is_live: true,
            guard: Guard::new(ProcessMode::Realtime),
            is_following: false,
            presses: Presses::default(),
            heard: 1.0,
            mono_input: false,
            latency: 0,
        }
    }
}

/// What the audio thread can't do itself, as it takes memory or files.
enum Task {
    /// The looper sets its memory aside with the first order.
    Loop(Command),
    Catch(Errand),
    AskCatch,
    /// Compares a take that ended with the other tracks.
    Settle,
    /// Finds the notes of what was recorded for tab.
    Tab,
}

impl Plugin for MercySuite {
    const NAME: &'static str = "Mercy Suite";
    const VENDOR: &'static str = "Mercy";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // Mono in, stereo out suits guitar tracks in hosts that keep them mono, and the stereo effects
    // still spread the sound. The sidechain carries the voice the vocoder talks with, or what the
    // compressor and the tremolo react to.
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            aux_input_ports: &[new_nonzero_u32(2)],
            names: SIDECHAIN_NAMES,
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(2),
            aux_input_ports: &[new_nonzero_u32(2)],
            names: SIDECHAIN_NAMES,
            ..AudioIOLayout::const_default()
        },
    ];

    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type Editor = EguiEditor<SuiteEditor>;
    type SysExMessage = ();
    type BackgroundTask = Task;

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn task_executor(&mut self) -> TaskExecutor<Self> {
        let looper = self.params.looper.control.clone();
        let catch = self.params.catch.clone();
        let (params, meters) = (self.params.clone(), self.meters.clone());
        Box::new(move |task| match task {
            Task::Loop(command) => looper.send(command),
            Task::Catch(errand) => catch.run(errand),
            Task::AskCatch => catch.ask(),
            Task::Settle => params.report.settle(),
            Task::Tab => meters.tab.find(meters.timing.delay_ms.load(Ordering::Relaxed)),
        })
    }

    fn filter_state(state: &mut PluginState) {
        params::add_missing(&mut state.params);
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(
            self.params.clone(),
            self.meters.clone(),
            self.editor_state.clone(),
            self.repaint.clone(),
        )
    }

    fn activate(
        &mut self,
        audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.mono_input = audio_io_layout.main_input_channels == NonZeroU32::new(1);
        self.chain = Chain::new(buffer_config.sample_rate);
        // First, since the loop's file arrives with the others.
        self.chain.attach_looper(self.params.looper.control.clone());
        self.params.attach(self.chain.publisher(buffer_config.sample_rate));
        self.tuner = Tuner::new(buffer_config.sample_rate);
        self.timer = Timer::new(buffer_config.sample_rate);
        self.clicker = Clicker::new(buffer_config.sample_rate);
        self.tempo = TempoFinder::new(buffer_config.sample_rate);
        self.matcher = Matcher::new(buffer_config.sample_rate);
        self.meters.tab.use_rate(buffer_config.sample_rate);
        self.catcher = Catcher::new(buffer_config.sample_rate, &self.params.catch);
        self.reporter = Reporter::new(buffer_config.sample_rate);
        self.is_live = buffer_config.process_mode == ProcessMode::Realtime;
        self.guard = Guard::new(buffer_config.process_mode);
        self.latency = self.chain.latency();
        context.set_latency_samples(self.latency as u32);
        true
    }

    fn deactivate(&mut self) {
        self.params.catch.rest();
        self.meters.tab.rest();
    }

    fn reset(&mut self) {
        self.chain.reset();
        self.tuner.reset();
        self.tempo.reset();
        self.matcher.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let started = Instant::now();
        for press in self.presses.look(&self.params.pedal) {
            match press {
                Press::Loop(command) => {
                    if !self.params.looper.control.send_at_once(command) {
                        context.execute_background(Task::Loop(command));
                    }
                }
                // Loading a sound takes files and more, so the window does it, if it is open.
                Press::Sound { forward } if self.editor_state.is_open() => {
                    self.meters.step_sound(forward);
                }
                Press::Favourite(place) if self.editor_state.is_open() => {
                    self.meters.ask_favourite(place);
                }
                Press::Catch => context.execute_background(Task::AskCatch),
                Press::Sound { .. } | Press::Favourite(_) => {}
            }
        }
        let transport = context.transport();
        // Some hosts report a tempo of zero while stopped.
        let tempo = transport.tempo.filter(|tempo| *tempo > 0.0).unwrap_or(DEFAULT_TEMPO);
        let song = transport.pos_beats().filter(|_| transport.playing);
        let played = self.listen_for_tempo(buffer, tempo as f32);
        let tempo = played.map_or(tempo, f64::from);
        let mut settings = self.params.settings(tempo as f32);
        for layer in self.meters.changing() {
            self.chain.change_sound(layer);
        }
        settings.watched = self.meters.watched().filter(|_| self.editor_state.is_open());
        // A render has to come out the same every time.
        if let Some(auto) = &mut settings.auto_level {
            auto.is_held |= !self.is_live;
        }
        // While the song plays, synced effects follow its beats instead of only their speed, unless
        // it isn't what is played to.
        if let (Some(beats), None) = (song, played) {
            self.chain.align(&self.params.cycles(tempo as f32), tempo as f32, beats);
        }

        let [left, right] = buffer.as_slice() else {
            return ProcessStatus::Error("Mercy Suite needs a stereo output");
        };
        // The host only fills the first channel.
        if self.mono_input {
            right.copy_from_slice(left);
        }
        if self.is_live {
            let project = context.transport().tempo.filter(|tempo| *tempo > 0.0);
            if self.editor_state.is_open() && self.meters.timing.is_wanted() {
                let tempo = project.unwrap_or(DEFAULT_TEMPO) as f32;
                self.timer.hear(&self.meters.timing, song, tempo, left, right);
            }
            let transport = context.transport();
            let (count, unit) = (transport.time_sig_numerator, transport.time_sig_denominator);
            self.meters.tab.show_tempo(project);
            self.params.catch.count_in(count, unit);
            if let Some(errand) = self.catcher.hear(&self.params.catch, left, right, project) {
                context.execute_background(Task::Catch(errand));
            }
            let transport = context.transport();
            let is_recording = transport.playing && transport.recording;
            let recording = transport.pos_seconds().filter(|_| is_recording);
            // The tuner tells better itself, and tuning isn't playing out of tune.
            let is_watched = self.editor_state.is_open() && !self.meters.is_tuning();
            self.reporter.gain_db = dsp::gain_to_db(self.input_gain());
            if self.reporter.hear(&self.params.report, recording, is_watched, left, right) {
                context.execute_background(Task::Settle);
            }
        }
        let leading = song_place(context.transport());
        let tab = self.tabber.hear(&self.meters.tab, leading, left, right);
        if tab.has_ended {
            context.execute_background(Task::Tab);
        }
        let sidechain = aux.inputs.first().and_then(|voice| match voice.as_slice_immutable() {
            [left, right] => Some([&**left, &**right]),
            [mono] => Some([&**mono, &**mono]),
            _ => None,
        });
        // Only while someone can see it, and even with everything bypassed.
        let editor_open = self.editor_state.is_open();
        // After everything that listens to the guitar.
        let is_playing = editor_open && self.is_live && self.meters.tab.place().is_some();
        if editor_open && self.meters.shows_pitch() {
            self.meters.show_pitch(self.tuner.listen(left, right));
        }
        if editor_open && self.meters.shows_input() {
            self.meters.raise_input(left, right, self.input_gain());
        }
        if editor_open && self.meters.is_listening() {
            self.meters.hear(left, right);
        }
        if is_playing {
            self.meters.tab.play_into(context.transport().sample_rate, left, right);
        }
        let compared = self.meters.compared();
        let compared = compared.filter(|_| editor_open && self.is_live && !settings.bypass);
        self.matcher.before(compared, left, right);
        let levels = self.chain.process(&settings, left, right, sidechain);
        self.meters.show_matched(self.matcher.after(left, right));
        if self.is_live {
            self.catcher.hear_effects(&self.params.catch, left, right, self.chain.latency());
        }
        let silenced = editor_open && self.is_live && self.meters.is_silenced();
        if silenced || self.heard < 1.0 {
            let step = 1.0 / (MUTE_SECONDS * context.transport().sample_rate);
            for (left, right) in left.iter_mut().zip(right.iter_mut()) {
                self.heard = (self.heard + if silenced { -step } else { step }).clamp(0.0, 1.0);
                *left *= self.heard;
                *right *= self.heard;
            }
        }
        // After everything else, and never in what the host records or renders.
        let click = self.meters.timing.click.load(Ordering::Relaxed);
        let is_clicking = editor_open && self.is_live && click > 0.0;
        let place = clicked_song(context.transport()).filter(|_| is_clicking);
        match tab.click {
            // Its clock is its own, so nothing is played early.
            Some(at) => self.clicker.play(Some(at.into()), TAB_CLICK, 0, left, right),
            None => self.clicker.play(place, click, self.chain.latency(), left, right),
        }
        if editor_open && self.meters.scope.is_wanted() {
            self.meters.scope.hear(left, right, context.transport().sample_rate);
        }
        // Switching the pitch shifter to Poly delays the sound by its frame.
        if self.chain.latency() != self.latency {
            self.latency = self.chain.latency();
            context.set_latency_samples(self.latency as u32);
        }

        let taken = started.elapsed().as_secs_f32();
        let sound = left.len() as f32 / context.transport().sample_rate;
        self.guard.measure(taken, sound, &self.meters.strained);
        if editor_open {
            if sound > 0.0 {
                self.meters.measure_load(taken, sound);
            }
            self.meters.raise(&levels);
            if let Some(sidechain) = sidechain {
                self.meters.hear_sidechain(sidechain);
            }
            self.repaint.request_repaint();
        }

        if self.chain.rings(&settings) || place.is_some() || tab.click.is_some() || is_playing {
            ProcessStatus::KeepAlive
        } else {
            let tail = (SHORT_TAIL_SECONDS * context.transport().sample_rate) as usize;
            ProcessStatus::Tail((tail + self.chain.latency()) as u32)
        }
    }
}

/// Where the song is for the click, while it plays without being recorded.
fn clicked_song(transport: &Transport) -> Option<Song> {
    song_place(transport).filter(|_| !transport.recording)
}

fn song_place(transport: &Transport) -> Option<Song> {
    let at = transport.pos_beats().filter(|_| transport.playing)?;
    let tempo = transport.tempo.filter(|tempo| *tempo > 0.0).unwrap_or(DEFAULT_TEMPO) as f32;
    let beats = i64::from(transport.time_sig_numerator.unwrap_or(4).max(1));
    let beat = 4.0 / f64::from(transport.time_sig_denominator.unwrap_or(4).max(1));
    let bar = transport.bar_start_pos_beats.unwrap_or(0.0);
    Some(Song { at, bar, beat, beats, tempo })
}

impl MercySuite {
    /// What brings the instrument to the level that notes are judged by.
    fn input_gain(&self) -> f32 {
        let trim = &self.params.trim;
        dsp::db_to_gain(trim.input.value() + trim.gain.value() + self.params.auto_level.input_db())
    }

    /// The tempo of the playing, if it is to be followed and there is one yet.
    fn listen_for_tempo(&mut self, buffer: &mut Buffer, hint: f32) -> Option<f32> {
        if !self.params.tempo.follow.value() {
            if self.is_following {
                self.tempo.reset();
                self.is_following = false;
            }
            return None;
        }
        self.is_following = true;
        let [left, right] = buffer.as_slice() else { return None };
        let gain = self.input_gain();
        let mut found = None;
        for (left, right) in left.chunks(TEMPO_BLOCK).zip(right.chunks(TEMPO_BLOCK)) {
            // The host only fills the first channel for a mono track.
            let mono = left.iter().zip(right).map(|(left, right)| match self.mono_input {
                true => gain * left,
                false => 0.5 * gain * (left + right),
            });
            found = self.tempo.listen(mono, hint);
        }
        self.meters.show_tempo(found);
        found
    }
}

impl ClapPlugin for MercySuite {
    const CLAP_ID: &'static str = "eightfold.multi-effect";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A full effects chain in one window");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::MultiEffects,
        ClapFeature::Distortion,
        ClapFeature::Chorus,
        ClapFeature::Flanger,
        ClapFeature::Phaser,
        ClapFeature::Tremolo,
        ClapFeature::PitchShifter,
        ClapFeature::Delay,
        ClapFeature::Reverb,
    ];
}

impl Vst3Plugin for MercySuite {
    // Projects find the plugin by this id, so it must never change. It is from when the plugin was
    // called MercySuite.
    const VST3_CLASS_ID: [u8; 16] = *b"EightfoldMultiFx";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[
        Vst3SubCategory::Fx,
        Vst3SubCategory::Distortion,
        Vst3SubCategory::Modulation,
        Vst3SubCategory::Delay,
        Vst3SubCategory::Reverb,
    ];
}

nice_export_clap!(MercySuite, MercyNotes);
nice_export_vst3!(MercySuite, MercyNotes);

#[cfg(test)]
mod tests {
    use super::*;

    /// Hosts may load plugins on a thread with a megabyte of stack that is partly used, and
    /// nothing but a crash tells when that isn't enough. Builds without optimizations need most.
    #[test]
    fn loading_needs_little_stack() {
        let thread = std::thread::Builder::new().stack_size(512 * 1024);
        thread
            .spawn(|| {
                let plugin = Box::new(MercySuite::default());
                plugin.params().param_map().len()
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
