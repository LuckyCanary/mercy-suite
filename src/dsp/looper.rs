//! Records a phrase after all layers and plays it over and over, with more played on top.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use nice_plug::prelude::AtomicF32;

use super::onsets::Onsets;
use super::slot::Fader;
use super::smooth::Smooth;
use super::{Frame, db_to_gain};

pub const LONGEST_SECONDS: f32 = 120.0;
/// How many pieces the window shows the longest loop in.
pub const PIECES: usize = 1024;
/// The loop starts this long before the note or the click it was started by, so the pick is whole.
const BEFORE_SECONDS: f32 = 0.01;
/// The very start fades in over this, so it doesn't click.
const START_SECONDS: f32 = 0.002;
/// What sounds on past the end fades out over the start of the loop for this long.
const SEAM_SECONDS: f32 = 0.03;
const SHORTEST_SECONDS: f32 = 0.2;
/// How many frames are settled per sample while nothing plays, and copied per sample.
const SETTLED_AT_ONCE: usize = 256;
const COPIED_AT_ONCE: usize = 32;
/// Quieter than this (-45 dB), a note doesn't start the recording.
const START_LEVEL: f32 = 0.0056;

#[derive(Clone)]
pub struct LooperSettings {
    /// How long the loop gets, in beats. Without it, until it is ended by hand.
    pub beats: Option<f32>,
    /// Whether recording waits for the first note.
    pub waits: bool,
    pub level_db: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Empty,
    /// Waits for a note.
    Armed,
    Recording,
    Playing,
    /// Plays and records on top.
    Adding,
    Stopped,
}

impl State {
    const ALL: [Self; 6] =
        [Self::Empty, Self::Armed, Self::Recording, Self::Playing, Self::Adding, Self::Stopped];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// Goes from recording to playing to adding and back.
    Record,
    /// Stops, or plays from the start.
    Stop,
    /// Takes the last addition out, or puts it back.
    Undo,
    Clear,
}

impl Command {
    const ALL: [Self; 4] = [Self::Record, Self::Stop, Self::Undo, Self::Clear];
}

fn longest(sample_rate: f32) -> usize {
    (LONGEST_SECONDS * sample_rate) as usize
}

/// Room for the longest loop. The last addition is kept apart, so that it can be undone.
struct Tape {
    base: Vec<Frame>,
    added: Vec<Frame>,
}

impl Tape {
    fn new(sample_rate: f32) -> Self {
        let length = longest(sample_rate);
        let room = || {
            let mut room = vec![[0.0; 2]; length];
            // The system only hands memory over once it is written to, which would otherwise be on
            // the audio thread.
            room.iter_mut().step_by(256).for_each(|frame| *std::hint::black_box(frame) = [0.0; 2]);
            room
        };
        Self { base: room(), added: room() }
    }
}

/// The loop on its way to the window, into room that the window set aside.
struct LoopCopy {
    frames: Vec<Frame>,
    done: usize,
    /// Whether the last addition was out when it began.
    undone: bool,
    is_whole: bool,
}

/// A loop from a file on its way to the looper, which leaves the tape it had before in here.
struct Opened {
    tape: Option<Box<Tape>>,
    length: usize,
    peaks: Vec<f32>,
}

/// What the window and the looper on the audio thread tell each other.
pub struct LoopControl {
    /// One more than the command's place in the list, or 0.
    command: AtomicU8,
    tape: Mutex<Option<Box<Tape>>>,
    has_tape: AtomicBool,
    /// An empty copy for the looper to fill, and one it is done with.
    wanted: Mutex<Option<Box<LoopCopy>>>,
    is_wanted: AtomicBool,
    copied: Mutex<Option<Box<LoopCopy>>>,
    opened: Mutex<Option<Opened>>,
    is_opened: AtomicBool,
    /// Whether the next one opened is to play right away.
    plays_opened: AtomicBool,
    /// Whether the loop was cleared since anyone asked.
    is_cleared: AtomicBool,
    /// Whether the loop is another than when it was saved or opened.
    is_changed: AtomicBool,
    sample_rate: AtomicF32,
    state: AtomicU8,
    /// In samples.
    position: AtomicU32,
    length: AtomicU32,
    /// Whether there is an addition, and whether it is taken out.
    added: AtomicBool,
    undone: AtomicBool,
    /// The loudest sample of each piece.
    peaks: [AtomicF32; PIECES],
}

impl Default for LoopControl {
    fn default() -> Self {
        Self {
            command: AtomicU8::new(0),
            tape: Mutex::default(),
            has_tape: AtomicBool::new(false),
            wanted: Mutex::default(),
            is_wanted: AtomicBool::new(false),
            copied: Mutex::default(),
            opened: Mutex::default(),
            is_opened: AtomicBool::new(false),
            plays_opened: AtomicBool::new(false),
            is_cleared: AtomicBool::new(false),
            is_changed: AtomicBool::new(false),
            sample_rate: AtomicF32::new(0.0),
            state: AtomicU8::new(0),
            position: AtomicU32::new(0),
            length: AtomicU32::new(0),
            added: AtomicBool::new(false),
            undone: AtomicBool::new(false),
            peaks: std::array::from_fn(|_| AtomicF32::new(0.0)),
        }
    }
}

/// What the window shows.
pub struct Sight {
    pub state: State,
    /// In seconds.
    pub position: f32,
    pub length: f32,
    pub can_undo: bool,
    pub undone: bool,
}

impl LoopControl {
    /// Not for the audio thread: sets the memory aside the first time. Does nothing before the
    /// plugin runs.
    pub fn send(&self, command: Command) {
        let sample_rate = self.sample_rate.load(Ordering::Relaxed);
        if sample_rate <= 0.0 {
            return;
        }
        if !self.has_tape.swap(true, Ordering::AcqRel) {
            let tape = Some(Box::new(Tape::new(sample_rate)));
            *self.tape.lock().unwrap_or_else(PoisonError::into_inner) = tape;
        }
        self.command.store(command as u8 + 1, Ordering::Release);
    }

    /// For the audio thread. Returns whether it worked, which it doesn't before there is memory:
    /// then [`send`](Self::send) has to do it.
    pub fn send_at_once(&self, command: Command) -> bool {
        let has_tape = self.has_tape.load(Ordering::Acquire);
        if has_tape {
            self.command.store(command as u8 + 1, Ordering::Release);
        }
        has_tape
    }

    /// Asks for the loop as it is heard. Not for the audio thread.
    pub fn ask_copy(&self) {
        self.take_copy();
        let length = self.length.load(Ordering::Relaxed) as usize;
        let frames = vec![[0.0; 2]; length];
        let copy = LoopCopy { frames, done: 0, undone: false, is_whole: false };
        *self.wanted.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(copy));
        // What changes from here on isn't in it, or spoils it.
        self.is_changed.store(false, Ordering::Relaxed);
        self.is_wanted.store(true, Ordering::Release);
    }

    /// The loop asked for and its sample rate, once it is there, or why there is none.
    pub fn take_copy(&self) -> Option<Result<(f32, Vec<Frame>), &'static str>> {
        let copy = self.copied.lock().unwrap_or_else(PoisonError::into_inner).take()?;
        let sample_rate = self.sample_rate.load(Ordering::Relaxed);
        let changed = "The loop changed meanwhile. Save it again.";
        Some(if copy.is_whole { Ok((sample_rate, copy.frames)) } else { Err(changed) })
    }

    /// Puts a loop in place of the one there is, in the sample rate the looper runs at. Not for the
    /// audio thread.
    pub fn open(&self, sample_rate: f32, frames: &[Frame]) -> Result<(), String> {
        if (frames.len() as f32) < SHORTEST_SECONDS * sample_rate {
            return Err("too short for a loop".to_owned());
        }
        // Another rate may have made it a sample longer.
        if frames.len() > longest(sample_rate) + 1 {
            return Err("longer than two minutes".to_owned());
        }
        let mut tape = Tape::new(sample_rate);
        let length = frames.len().min(tape.base.len());
        tape.base[..length].copy_from_slice(&frames[..length]);
        let mut peaks = vec![0.0f32; PIECES];
        for (at, frame) in tape.base[..length].iter().enumerate() {
            let peak = &mut peaks[piece(at, sample_rate)];
            *peak = peak.max(frame[0].abs()).max(frame[1].abs());
        }
        // The first order needs to set none aside any more.
        self.has_tape.store(true, Ordering::Release);
        *self.tape.lock().unwrap_or_else(PoisonError::into_inner) = None;
        let mut opened = self.opened.lock().unwrap_or_else(PoisonError::into_inner);
        *opened = Some(Opened { tape: Some(Box::new(tape)), length, peaks });
        self.is_opened.store(true, Ordering::Release);
        Ok(())
    }

    /// Has the next loop that is opened play right away.
    pub fn play_opened(&self) {
        self.plays_opened.store(true, Ordering::Relaxed);
    }

    /// Whether something was added or taken out since the loop was saved or opened.
    pub fn is_changed(&self) -> bool {
        self.is_changed.load(Ordering::Relaxed)
    }

    /// Also for when saving it failed.
    pub fn mark_changed(&self) {
        self.is_changed.store(true, Ordering::Relaxed);
    }

    /// Whether the loop was cleared since this was last asked.
    pub fn take_cleared(&self) -> bool {
        self.is_cleared.swap(false, Ordering::Relaxed)
    }

    /// Frees the memory of a loop that another was opened in place of. Not for the audio thread.
    pub fn tidy(&self) {
        let mut opened = self.opened.lock().unwrap_or_else(PoisonError::into_inner);
        if !self.is_opened.load(Ordering::Acquire) {
            *opened = None;
        }
    }

    /// Whether there is a loop, or one is being recorded.
    pub fn has_loop(&self) -> bool {
        let state = self.state.load(Ordering::Relaxed);
        state != State::Empty as u8 && state != State::Armed as u8
    }

    pub fn sight(&self) -> Sight {
        let sample_rate = self.sample_rate.load(Ordering::Relaxed).max(1.0);
        let seconds = |samples: &AtomicU32| samples.load(Ordering::Relaxed) as f32 / sample_rate;
        Sight {
            state: State::ALL[self.state.load(Ordering::Relaxed) as usize],
            position: seconds(&self.position),
            length: seconds(&self.length),
            can_undo: self.added.load(Ordering::Relaxed),
            undone: self.undone.load(Ordering::Relaxed),
        }
    }

    /// The loudest sample around this time in the loop.
    pub fn peak(&self, seconds: f32) -> f32 {
        let piece = (seconds / LONGEST_SECONDS * PIECES as f32) as usize;
        self.peaks[piece.min(PIECES - 1)].load(Ordering::Relaxed)
    }
}

/// Which piece of the picture a sample is in.
fn piece(at: usize, sample_rate: f32) -> usize {
    let piece = (at as f32 / (LONGEST_SECONDS * sample_rate) * PIECES as f32) as usize;
    piece.min(PIECES - 1)
}

pub struct Looper {
    sample_rate: f32,
    control: Option<Arc<LoopControl>>,
    tape: Option<Box<Tape>>,
    state: State,
    position: usize,
    length: usize,
    /// Where the recording ends by itself.
    end: usize,
    onsets: Onsets,
    /// The latest sound, for the start of a loop.
    before: Vec<Frame>,
    newest: usize,
    playing: Fader,
    adding: Fader,
    level: Smooth,
    /// How much of the end still has to fade out over the start.
    seam: usize,
    /// A new addition moves the one before into the loop as it is played, or drops it if that was
    /// taken out. This is how much of the loop that has been done for, from where it began.
    settled: usize,
    drops: bool,
    has_added: bool,
    undone: bool,
    /// Adding was asked for while the addition before was still being dropped.
    pending: bool,
    clears: bool,
    /// Plays from the start once it has gone quiet and the last addition is settled.
    replays: bool,
    copy: Option<Box<LoopCopy>>,
}

impl Looper {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            control: None,
            tape: None,
            state: State::Empty,
            position: 0,
            length: 0,
            end: 0,
            onsets: Onsets::new(sample_rate),
            before: vec![[0.0; 2]; (BEFORE_SECONDS * sample_rate) as usize],
            newest: 0,
            playing: Fader::new(sample_rate),
            adding: Fader::new(sample_rate),
            level: Smooth::new(sample_rate, 20.0),
            seam: 0,
            settled: 0,
            drops: true,
            has_added: false,
            undone: false,
            pending: false,
            clears: false,
            replays: false,
            copy: None,
        }
    }

    /// Takes orders from there from now on. A loop at another sample rate is gone.
    pub fn attach(&mut self, control: Arc<LoopControl>) {
        *control.tape.lock().unwrap_or_else(PoisonError::into_inner) = None;
        control.has_tape.store(false, Ordering::Release);
        control.command.store(0, Ordering::Relaxed);
        // A copy the looper before was making went with it.
        let none = LoopCopy { frames: Vec::new(), done: 0, undone: false, is_whole: false };
        *control.copied.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(none));
        *control.opened.lock().unwrap_or_else(PoisonError::into_inner) = None;
        control.is_opened.store(false, Ordering::Relaxed);
        control.sample_rate.store(self.sample_rate, Ordering::Relaxed);
        self.control = Some(control);
        self.show();
    }

    /// Whether it plays or waits, without any sound coming in.
    pub fn is_active(&self) -> bool {
        !matches!(self.state, State::Empty | State::Stopped)
    }

    fn obey(&mut self, command: Command, settings: &LooperSettings, tempo: f32) {
        if self.tape.is_none() {
            let tape =
                self.control.as_ref().and_then(|control| control.tape.try_lock().ok()?.take());
            self.tape = tape;
        }
        let Some(tape) = &self.tape else { return };
        let longest = tape.base.len();
        match (command, self.state) {
            (Command::Record, State::Empty) => {
                let beat = 60.0 / tempo * self.sample_rate;
                let end = settings.beats.map(|beats| (beats * beat).round() as usize);
                self.end = end.unwrap_or(longest).min(longest);
                self.onsets.reset();
                if settings.waits { self.state = State::Armed } else { self.start() }
            }
            (Command::Record, State::Armed) => self.start(),
            (Command::Record, State::Recording) => self.finish(State::Playing),
            (Command::Record, State::Playing) => self.add(),
            (Command::Record, State::Adding) => self.state = State::Playing,
            (Command::Record | Command::Stop, State::Stopped) => self.replays = !self.clears,
            (Command::Stop, State::Empty) => {}
            (Command::Stop, State::Armed) => self.state = State::Empty,
            (Command::Stop, State::Recording) => self.finish(State::Stopped),
            (Command::Stop, State::Playing | State::Adding) => self.state = State::Stopped,
            (Command::Undo, _) if self.has_added => {
                self.undone = !self.undone;
                self.note_change();
                self.pending = false;
                if self.state == State::Adding {
                    self.state = State::Playing;
                }
            }
            (Command::Undo, _) => {}
            // What plays fades out first.
            (Command::Clear, State::Playing | State::Adding | State::Stopped) => {
                self.state = State::Stopped;
                self.replays = false;
                self.clears = true;
            }
            (Command::Clear, _) => self.state = State::Empty,
        }
    }

    fn start(&mut self) {
        let Some(tape) = &mut self.tape else { return };
        let count = self.before.len();
        let fade = START_SECONDS * self.sample_rate;
        for index in 0..count {
            let gain = (index as f32 / fade).min(1.0);
            tape.base[index] = self.before[(self.newest + 1 + index) % count].map(|x| x * gain);
        }
        self.position = count;
        self.length = 0;
        self.state = State::Recording;
        // What was added to a loop before this one is still there.
        (self.settled, self.drops, self.has_added) = (0, true, false);
        (self.undone, self.pending, self.clears) = (false, false, false);
        self.adding.reset();
        if let Some(control) = &self.control {
            control.peaks.iter().for_each(|peak| peak.store(0.0, Ordering::Relaxed));
        }
    }

    fn finish(&mut self, next: State) {
        if (self.position as f32) < SHORTEST_SECONDS * self.sample_rate {
            self.state = State::Empty;
            return;
        }
        self.length = self.position;
        self.position = 0;
        self.seam = (SEAM_SECONDS * self.sample_rate) as usize;
        self.state = next;
        // It goes on where the recording ends, so nothing needs to fade in.
        self.playing.reset();
        self.playing.set(next == State::Playing);
    }

    fn note_change(&self) {
        if let Some(control) = &self.control {
            control.mark_changed();
        }
    }

    fn add(&mut self) {
        if self.settled < self.length {
            // Too early for an addition of its own, so it joins the last, unless that is out.
            self.pending = self.undone;
            if self.pending {
                return;
            }
        } else {
            (self.settled, self.drops, self.undone) = (0, self.undone, false);
        }
        self.pending = false;
        self.has_added = true;
        self.state = State::Adding;
        self.note_change();
    }

    /// Takes a loop that was opened, once the one before has gone quiet.
    fn take_opened(&mut self) {
        let Some(control) = &self.control else { return };
        if !control.is_opened.load(Ordering::Acquire) {
            return;
        }
        let has_loop = matches!(self.state, State::Playing | State::Adding | State::Stopped);
        if has_loop && !self.playing.is_off() {
            (self.state, self.replays) = (State::Stopped, false);
            return;
        }
        let Ok(mut opened) = control.opened.try_lock() else { return };
        control.is_opened.store(false, Ordering::Relaxed);
        control.is_cleared.store(false, Ordering::Relaxed);
        control.is_changed.store(false, Ordering::Relaxed);
        let Some(opened) = opened.as_mut() else { return };
        std::mem::swap(&mut self.tape, &mut opened.tape);
        for (peak, new) in control.peaks.iter().zip(&opened.peaks) {
            peak.store(*new, Ordering::Relaxed);
        }
        (self.length, self.position, self.seam) = (opened.length, 0, 0);
        (self.settled, self.drops, self.has_added) = (self.length, true, false);
        (self.undone, self.pending, self.clears) = (false, false, false);
        self.replays = control.plays_opened.swap(false, Ordering::Relaxed);
        self.state = State::Stopped;
        self.playing.reset();
        self.playing.set(false);
        self.adding.reset();
        // A copy that is under way starts over, or is given up if its length is another.
        if let Some(copy) = &mut self.copy {
            (copy.done, copy.undone) = (0, false);
        }
    }

    /// Adds the loop to `frames`. `played` is the guitar as it comes in, for finding its first note.
    pub fn process(
        &mut self,
        settings: &LooperSettings,
        tempo: f32,
        played: impl Iterator<Item = f32>,
        frames: &mut [Frame],
    ) {
        let command = self.control.as_ref().map_or(0, |control| {
            // Nearly always nothing, which costs a read.
            match control.command.load(Ordering::Relaxed) {
                0 => 0,
                _ => control.command.swap(0, Ordering::Acquire),
            }
        });
        if let Some(command) = Command::ALL.get(usize::from(command).wrapping_sub(1)) {
            self.obey(*command, settings, tempo);
        }
        self.take_opened();
        self.copy(COPIED_AT_ONCE * frames.len());
        self.level.set(db_to_gain(settings.level_db));
        for (frame, played) in frames.iter_mut().zip(played) {
            self.newest = (self.newest + 1) % self.before.len();
            self.before[self.newest] = *frame;
            match self.state {
                State::Empty => continue,
                State::Armed => {
                    if self.onsets.hear(played.abs(), START_LEVEL) {
                        self.start();
                    }
                }
                State::Recording => self.record(*frame),
                State::Playing | State::Adding | State::Stopped => self.repeat(frame),
            }
        }
        self.show();
    }

    fn record(&mut self, frame: Frame) {
        let Some(tape) = &mut self.tape else { return };
        tape.base[self.position] = frame;
        self.note_peak(frame, self.position);
        self.position += 1;
        if self.position >= self.end {
            self.finish(State::Playing);
        }
    }

    fn repeat(&mut self, frame: &mut Frame) {
        self.playing.set(self.state != State::Stopped);
        self.adding.set(self.state == State::Adding);
        if self.playing.is_off() {
            if self.clears {
                self.clears = false;
                self.state = State::Empty;
                (self.has_added, self.length) = (false, 0);
                if let Some(control) = &self.control {
                    control.is_cleared.store(true, Ordering::Relaxed);
                }
            } else if self.settled < self.length {
                // It starts over from the start, so this can't wait until then.
                for _ in 0..SETTLED_AT_ONCE.min(self.length - self.settled) {
                    self.settle();
                    self.position = (self.position + 1) % self.length;
                }
            } else if self.replays {
                (self.replays, self.position) = (false, 0);
                self.state = State::Playing;
            }
            return;
        }
        let at = self.position;
        if self.settled < self.length {
            self.settle();
        } else if self.pending {
            self.add();
        }
        let Some(tape) = &mut self.tape else { return };
        let live = *frame;
        let gain = self.level.next() * self.playing.next();
        let kept = if self.undone { 0.0 } else { 1.0 };
        for (side, sample) in frame.iter_mut().enumerate() {
            *sample += gain * (tape.base[at][side] + kept * tape.added[at][side]);
        }

        // What still rings from the end goes into the start for the next time around.
        if self.seam > 0 {
            let share = self.seam as f32 / (SEAM_SECONDS * self.sample_rate);
            for (base, live) in tape.base[at].iter_mut().zip(live) {
                *base += share * live;
            }
            self.seam -= 1;
        }
        let amount = self.adding.next();
        if amount > 0.0 && !self.undone {
            for (added, live) in tape.added[at].iter_mut().zip(live) {
                *added += amount * live;
            }
            self.note_peak(live, at);
        }
        self.position = (at + 1) % self.length;
    }

    /// Does with the addition before what is to be done, at the present position.
    fn settle(&mut self) {
        let Some(tape) = &mut self.tape else { return };
        let before = std::mem::take(&mut tape.added[self.position]);
        if !self.drops {
            for (base, before) in tape.base[self.position].iter_mut().zip(before) {
                *base += before;
            }
        }
        self.settled += 1;
    }

    /// Copies some more of the loop for the window, if it asked for it.
    fn copy(&mut self, count: usize) {
        let Some(control) = &self.control else { return };
        if self.copy.is_none() && control.is_wanted.load(Ordering::Acquire) {
            if let Ok(mut wanted) = control.wanted.try_lock() {
                control.is_wanted.store(false, Ordering::Relaxed);
                self.copy = wanted.take();
            }
            if let Some(copy) = &mut self.copy {
                copy.undone = self.undone;
            }
        }
        let (Some(copy), Some(tape)) = (&mut self.copy, &self.tape) else { return };
        let is_same = matches!(self.state, State::Playing | State::Stopped)
            && !self.clears
            && copy.frames.len() == self.length
            && copy.undone == self.undone;
        if is_same && copy.done < self.length {
            if self.settled < self.length || self.seam > 0 {
                return;
            }
            let to = (copy.done + count).min(self.length);
            let range = copy.done..to;
            let kept = if self.undone { 0.0 } else { 1.0 };
            let tape = tape.base[range.clone()].iter().zip(&tape.added[range.clone()]);
            for (frame, (base, added)) in copy.frames[range].iter_mut().zip(tape) {
                *frame = [base[0] + kept * added[0], base[1] + kept * added[1]];
            }
            copy.done = to;
            if to < self.length {
                return;
            }
        }
        copy.is_whole = is_same;
        // The window frees it, so if it is just looking, this waits for the next time.
        if let Ok(mut copied) = control.copied.try_lock()
            && copied.is_none()
        {
            *copied = self.copy.take();
        }
    }

    fn note_peak(&self, frame: Frame, at: usize) {
        if let Some(control) = &self.control {
            let peak = &control.peaks[piece(at, self.sample_rate)];
            let level = frame[0].abs().max(frame[1].abs());
            if level > peak.load(Ordering::Relaxed) {
                peak.store(level, Ordering::Relaxed);
            }
        }
    }

    fn show(&self) {
        if let Some(control) = &self.control {
            let length = if self.state == State::Recording { self.end } else { self.length };
            control.state.store(self.state as u8, Ordering::Relaxed);
            control.position.store(self.position as u32, Ordering::Relaxed);
            control.length.store(length as u32, Ordering::Relaxed);
            control.added.store(self.has_added, Ordering::Relaxed);
            control.undone.store(self.undone, Ordering::Relaxed);
        }
    }

    /// The host starts over. A loop stays, but a recording that is cut short isn't one.
    pub fn reset(&mut self) {
        if matches!(self.state, State::Armed | State::Recording) {
            self.state = State::Empty;
        }
        self.adding.reset();
        self.level.reset();
        self.onsets.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    struct Rig {
        looper: Looper,
        control: Arc<LoopControl>,
        settings: LooperSettings,
    }

    impl Rig {
        fn new(beats: Option<f32>, waits: bool) -> Self {
            let mut looper = Looper::new(RATE);
            let control = Arc::new(LoopControl::default());
            looper.attach(control.clone());
            Self { looper, control, settings: LooperSettings { beats, waits, level_db: 0.0 } }
        }

        /// What the loop adds while this is played.
        fn play(&mut self, input: &[f32]) -> Vec<f32> {
            let mut output = Vec::new();
            for block in input.chunks(32) {
                let mut frames: Vec<Frame> = block.iter().map(|x| [*x; 2]).collect();
                self.looper.process(&self.settings, 120.0, block.iter().copied(), &mut frames);
                output.extend(frames.iter().zip(block).map(|(frame, x)| frame[0] - x));
            }
            output
        }

        fn state(&self) -> State {
            self.control.sight().state
        }
    }

    fn tone(hz: f32, samples: usize) -> Vec<f32> {
        let phase = |i: usize| (i as f64 * f64::from(hz) / f64::from(RATE)).fract() as f32;
        (0..samples).map(|i| 0.3 * (phase(i) * std::f32::consts::TAU).sin()).collect()
    }

    fn power(sound: &[f32]) -> f32 {
        sound.iter().map(|x| x * x).sum::<f32>() / sound.len() as f32
    }

    #[test]
    fn it_waits_for_a_note_and_repeats_a_whole_number_of_beats() {
        let mut rig = Rig::new(Some(4.0), true);
        rig.control.send(Command::Record);
        rig.play(&vec![0.0; 9_600]);
        assert_eq!(rig.state(), State::Armed);
        // Four beats at 120 are 96000 samples, of which 480 came before the note.
        let note = tone(440.0, 24_000);
        rig.play(&note);
        assert_eq!(rig.state(), State::Recording);
        let first = rig.play(&vec![0.0; 96_000]);
        assert_eq!(rig.state(), State::Playing);
        assert_eq!(rig.control.sight().length, 2.0);
        // The note comes back exactly two seconds after it was played.
        let again = &first[96_000 - 24_000..];
        let apart = again[1_000..20_000].iter().zip(&note[1_000..]).map(|(a, b)| (a - b).abs());
        assert!(apart.fold(0.0, f32::max) < 1e-3, "not the same note at the same time");
        let next = rig.play(&vec![0.0; 96_000]);
        assert!((power(&next[72_000..]) - power(again)).abs() < 1e-4, "and again");
    }

    #[test]
    fn an_addition_can_be_taken_out_and_put_back() {
        let mut rig = Rig::new(None, false);
        rig.control.send(Command::Record);
        rig.play(&tone(300.0, 48_000));
        rig.control.send(Command::Record);
        let silence = vec![0.0; 48_480];
        let plain = power(&rig.play(&silence));
        let add = |rig: &mut Rig, hz: f32| {
            rig.control.send(Command::Record);
            rig.play(&tone(hz, 48_480));
            rig.control.send(Command::Record);
            power(&rig.play(&silence))
        };
        let louder = |power: f32, voices: f32| (power / plain - voices).abs() < 0.15;
        assert!(louder(add(&mut rig, 500.0), 2.0), "one addition");
        assert!(louder(add(&mut rig, 700.0), 3.0), "two");
        let undo = |rig: &mut Rig| {
            rig.control.send(Command::Undo);
            power(&rig.play(&silence))
        };
        assert!(louder(undo(&mut rig), 2.0), "the second is out");
        assert!(louder(undo(&mut rig), 3.0), "and back");
        assert!(louder(undo(&mut rig), 2.0), "and out");
        // What was taken out is gone once something else is added.
        assert!(louder(add(&mut rig, 900.0), 3.0), "another in its place");
        assert!(louder(undo(&mut rig), 2.0), "without that");
    }

    #[test]
    fn stopping_halfway_through_an_addition_loses_none_of_it() {
        let mut rig = Rig::new(None, false);
        let silence = vec![0.0; 48_480];
        rig.control.send(Command::Record);
        rig.play(&tone(300.0, 48_000));
        rig.control.send(Command::Record);
        rig.play(&silence);
        rig.control.send(Command::Record);
        rig.play(&tone(500.0, 48_480));
        rig.control.send(Command::Record);
        rig.play(&silence);
        let two = power(&rig.play(&silence));
        // Into the first half of the loop only, then from the start again.
        rig.control.send(Command::Record);
        rig.play(&tone(700.0, 24_000));
        rig.control.send(Command::Stop);
        rig.play(&vec![0.0; 9_600]);
        rig.control.send(Command::Stop);
        rig.play(&silence);
        let output = rig.play(&silence);
        let (first, second) = output.split_at(output.len() / 2);
        let plain = two / 2.0;
        assert!((power(first) / plain + power(second) / plain - 5.0).abs() < 0.2, "all there");
        rig.control.send(Command::Undo);
        rig.play(&silence);
        let output = rig.play(&silence);
        for half in output.chunks(output.len() / 2) {
            assert!((power(half) / plain - 2.0).abs() < 0.1, "without the last, and only that");
        }
    }

    #[test]
    fn the_audio_thread_can_only_give_orders_once_there_is_memory() {
        let mut rig = Rig::new(None, false);
        assert!(!rig.control.send_at_once(Command::Record));
        rig.play(&[0.0; 64]);
        assert_eq!(rig.state(), State::Empty);
        rig.control.send(Command::Record);
        rig.play(&tone(300.0, 24_000));
        assert!(rig.control.send_at_once(Command::Record));
        rig.play(&[0.0; 64]);
        assert_eq!(rig.state(), State::Playing);
    }

    #[test]
    fn a_copy_is_the_loop_as_it_is_heard() {
        let mut rig = Rig::new(None, false);
        rig.control.send(Command::Record);
        rig.play(&tone(300.0, 48_000));
        rig.control.send(Command::Record);
        let silence = vec![0.0; 48_480];
        rig.play(&silence);
        rig.control.send(Command::Record);
        rig.control.ask_copy();
        rig.play(&tone(500.0, 48_480));
        assert!(matches!(rig.control.take_copy(), Some(Err(_))), "not while it changes");
        rig.control.send(Command::Record);
        rig.play(&silence);
        for command in [Command::Undo, Command::Undo, Command::Stop] {
            rig.control.send(command);
            rig.play(&vec![0.0; 4_800]);
            assert!(rig.control.take_copy().is_none(), "none asked for");
            rig.control.ask_copy();
            rig.play(&vec![0.0; 4_800]);
            let (rate, copy) = rig.control.take_copy().unwrap().unwrap();
            assert_eq!((rate, copy.len()), (RATE, 48_480));
            if command == Command::Stop {
                rig.control.send(Command::Stop);
                rig.play(&[0.0; 32]);
                let heard = rig.play(&silence);
                let copy: Vec<f32> = copy.iter().map(|frame| frame[0]).collect();
                assert_eq!(heard[2_000..40_000], copy[2_000 + 31..40_000 + 31]);
            }
        }
    }

    #[test]
    fn the_seam_and_every_button_are_free_of_clicks() {
        let mut rig = Rig::new(None, false);
        // A tone that doesn't fit the loop.
        let sound = tone(97.0, 400_000);
        let mut output = Vec::new();
        let mut from = 0;
        let mut go = |rig: &mut Rig, command: Option<Command>, samples: usize| {
            if let Some(command) = command {
                rig.control.send(command);
            }
            output.extend(rig.play(&sound[from..from + samples]));
            from += samples;
        };
        go(&mut rig, Some(Command::Record), 30_011);
        go(&mut rig, Some(Command::Record), 70_000);
        go(&mut rig, Some(Command::Record), 45_000);
        go(&mut rig, Some(Command::Record), 45_000);
        go(&mut rig, Some(Command::Stop), 5_000);
        go(&mut rig, Some(Command::Stop), 45_000);
        go(&mut rig, Some(Command::Clear), 5_000);
        assert_eq!(rig.state(), State::Empty);
        let jump = output.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max);
        // Three tones of this pitch and height move by 0.012 a sample.
        assert!(jump < 0.03, "jumps by {jump}");
        assert!(output[output.len() - 1_000..].iter().all(|x| *x == 0.0));
    }

    #[test]
    fn an_opened_loop_takes_the_place_of_the_one_before() {
        let mut rig = Rig::new(None, false);
        let silence = vec![0.0; 24_000];
        let opened: Vec<Frame> = tone(500.0, 24_000).into_iter().map(|x| [x; 2]).collect();
        // Into an empty looper, as when a project is opened.
        rig.control.open(RATE, &opened).unwrap();
        assert!(rig.play(&silence).iter().all(|x| *x == 0.0), "it waits");
        assert_eq!(rig.state(), State::Stopped);
        assert!(rig.control.peak(0.3) > 0.0 && rig.control.peak(0.6) == 0.0);
        rig.control.send(Command::Stop);
        rig.play(&[0.0; 32]);
        let heard = rig.play(&silence);
        assert_eq!(heard[2_000..20_000], tone(500.0, 24_000)[2_000 + 31..20_000 + 31]);

        // Over one with an addition, which fades out first.
        rig.control.send(Command::Record);
        rig.play(&tone(300.0, 24_000));
        let other: Vec<Frame> = tone(700.0, 48_000).into_iter().map(|x| [x; 2]).collect();
        rig.control.play_opened();
        rig.control.ask_copy();
        rig.control.open(RATE, &other).unwrap();
        let heard = rig.play(&vec![0.0; 48_000]);
        let jump = heard.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max);
        assert!(jump < 0.06, "jumps by {jump}");
        assert_eq!(rig.state(), State::Playing);
        // Done before the old one had faded out.
        let copy = rig.control.take_copy().unwrap().unwrap().1;
        assert!(copy.len() == opened.len() && copy[12_000..] != opened[12_000..]);
        assert!(!rig.control.sight().can_undo && !rig.control.take_cleared());
        rig.control.tidy();
        // What is added to it can be undone as ever.
        let plain = power(&rig.play(&vec![0.0; 48_000]));
        rig.control.send(Command::Record);
        rig.play(&tone(300.0, 48_000));
        rig.control.send(Command::Record);
        assert!(power(&rig.play(&vec![0.0; 48_000])) > 1.8 * plain);
        rig.control.send(Command::Undo);
        assert!((power(&rig.play(&vec![0.0; 48_000])) / plain - 1.0).abs() < 0.05);
        rig.control.send(Command::Clear);
        rig.play(&silence);
        assert!(rig.control.take_cleared() && !rig.control.take_cleared());

        assert!(rig.control.open(RATE, &opened[..100]).is_err(), "too short");
        assert!(rig.control.open(RATE, &vec![[0.0; 2]; 5_800_000]).is_err(), "too long");
    }

    #[test]
    fn a_new_loop_has_nothing_of_the_one_before() {
        let mut rig = Rig::new(None, false);
        for command in [Command::Record, Command::Record, Command::Record] {
            rig.control.send(command);
            rig.play(&tone(300.0, 48_000));
        }
        rig.control.send(Command::Clear);
        rig.play(&vec![0.0; 4_800]);
        rig.control.send(Command::Record);
        rig.play(&vec![0.0; 48_000]);
        rig.control.send(Command::Record);
        assert!(power(&rig.play(&vec![0.0; 100_000])) < 1e-9);
        assert!(!rig.control.sight().can_undo);
    }
}
