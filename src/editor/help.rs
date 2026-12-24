//! What the window says about each effect and control while the pointer rests on it.

use crate::dsp::Stage;

pub struct Help {
    pub about: &'static str,
    /// By the labels on the card.
    controls: &'static [(&'static str, &'static str)],
}

impl Help {
    /// Empty for a control without a text, which the tests don't let pass.
    pub fn control(&self, label: &str) -> &'static str {
        let shared: &[_] =
            &[("Mix", "How much of the effect is blended with the sound before it.")];
        let mut texts = self.controls.iter().chain(shared);
        texts.find(|(of, _)| *of == label).map_or("", |(_, text)| text)
    }
}

pub const TRIM: Help = Help {
    about: "The level going into and coming out of the whole plugin. All layers share it.",
    controls: &[
        (
            "Input gain",
            "Brings your instrument to the level the effects expect. Presets leave it alone.",
        ),
        (
            "Input",
            "Turns the guitar up or down before every effect. It changes how hard drives and dynamics react.",
        ),
        (
            "Output",
            "The level after everything else. Above 0 dB the sound can pass the limiter's ceiling.",
        ),
    ],
};

pub const LIMITER: Help = Help {
    about: "Keeps peaks under a ceiling, last in the chain and shared by all layers.",
    controls: &[
        ("True peak", "Also catches peaks between samples, which can clip once converted."),
        ("Gain", "Pushes the sound into the limiter. More gain is louder and denser."),
        ("Ceiling", "The highest peak that gets through."),
        ("Release", "How fast the level recovers after a peak. Short is louder, long is smoother."),
    ],
};

pub const LFO: Help = Help {
    about: "A wave that moves knobs up and down.",
    controls: &[
        ("Sync", "Follows the song's tempo."),
        (
            "Shape",
            "The shape of the wave. Random jumps to a new place each time, Drift glides there.",
        ),
        ("Length", "How long one wave lasts in the song."),
        ("Rate", "How fast the wave is."),
    ],
};

pub const ENVELOPE: Help = Help {
    about: "Follows how loud you play.",
    controls: &[
        ("Sensitivity", "How softly you can play and still move the knobs."),
        ("Attack", "How fast it rises when you dig in."),
        ("Release", "How slowly it falls back."),
    ],
};

pub const NOTE: Help = Help {
    about: "Rises and falls once for every note you pick.",
    controls: &[
        ("Threshold", "How loud a note must be to start it."),
        ("Attack", "How long it takes to rise."),
        ("Decay", "How long it takes to fall back."),
    ],
};

const MACRO: &str = "A knob without a job of its own. Automate it in your DAW, and let it move as many knobs as you like.";
pub const MACROS: Help = Help {
    about: "Knobs that move others: one turn, or one line of automation, for many at once.",
    controls: &[
        ("Macro 1", MACRO),
        ("Macro 2", MACRO),
        ("Macro 3", MACRO),
        ("Macro 4", MACRO),
        ("Macro 5", MACRO),
        ("Macro 6", MACRO),
        ("Macro 7", MACRO),
        ("Macro 8", MACRO),
    ],
};

pub const TRIGGER: Help = Help {
    about: "Switches effects by how you play. Right-click any effect's name or knob and pick the trigger.",
    controls: &[
        ("When", "What it waits for in your playing or in the song."),
        ("Level", "How loud that is. Play it, then use the button on the right."),
        ("Gap", "How far the level has to come back before it lets go. More is calmer."),
        ("Harder by", "How much louder a pick must be than those before it."),
        ("Lowest", "The lowest note that counts. The last note counts until the next."),
        ("Highest", "The highest note that counts. The last note counts until the next."),
        ("Speed", "Notes per second."),
        ("After", "How long the note is held, or the silence lasts, before it switches."),
        ("Last", "How long the part at the end is, such as the last bar of every four."),
        ("Of every", "How often that part comes round in the song."),
        ("Stays on", "As long as it lasts, for a set time, or until it happens again."),
        ("Time", "How long it stays on. Happening again starts the time anew."),
        ("Length", "How long it stays on, in the song's tempo."),
        ("Starts", "At once, or in time with the song while it plays."),
        ("Shortest", "How long it stays on or off at least, against nervous switching."),
        ("Fade", "How long it takes to let go of knobs and layers. Effects switch off on the way."),
        (
            "Layer",
            "Plays: this layer is only heard while the trigger is on. Rests: only while it is off.",
        ),
    ],
};

pub const LEVEL: &str = "How loud the layer is beside the others.";
pub const PAN: &str = "Where the layer sits between left and right.";
pub const MUTE: &str = "Mute: silences the layer without switching it off.";
pub const SOLO: &str = "Solo: only layers with this on are heard.";

pub fn of(stage: Stage) -> &'static Help {
    match stage {
        Stage::Gate => &Help {
            about: "Turns down hum and noise between notes.",
            controls: &[
                (
                    "Threshold",
                    "Sound quieter than this is turned down. Raise it until the noise goes, but notes don't.",
                ),
                (
                    "Ratio",
                    "How firmly quiet sound is turned down: low is gentle, high shuts it off.",
                ),
                ("Range", "The most it turns down. Less keeps some room sound between notes."),
                ("Attack", "How fast it opens for a new note. Short keeps the pick."),
                ("Release", "How slowly it closes after a note. Longer lets notes ring out."),
            ],
        },
        Stage::Filter => &Help {
            about: "Cuts away the lowest lows and highest highs.",
            controls: &[
                ("Low cut", "Removes everything below, such as rumble and boom."),
                ("High cut", "Removes everything above, such as fizz and hiss."),
                ("Resonance", "Lifts the edge of both cuts for a more vocal sound."),
            ],
        },
        Stage::Eq => &Help {
            about: "Shapes the tone in three bands.",
            controls: &[
                ("Low", "Lifts or cuts the lows."),
                ("Low freq", "Lows reach up to about here."),
                ("Mid", "Lifts or cuts around the middle frequency."),
                ("Mid freq", "The centre of the middle band."),
                ("Mid Q", "How narrow the middle band is. High picks out a single tone."),
                ("High", "Lifts or cuts the highs."),
                ("High freq", "Highs start at about here."),
            ],
        },
        Stage::Compressor => &Help {
            about: "Evens out loud and quiet playing.",
            controls: &[
                ("HPF", "Stops low notes from pulling everything else down."),
                ("Threshold", "Sound louder than this is turned down."),
                ("Ratio", "How much louder sound is held back. 2:1 is gentle, 10:1 squashes."),
                ("Attack", "How fast it reacts. Longer lets the pick through first."),
                ("Release", "How fast it lets go afterwards."),
                ("Makeup", "Brings the level back up."),
                ("Mix", "Below 100% the untouched sound plays along, which keeps the pick alive."),
            ],
        },
        Stage::Sustainer => &Help {
            about: "Holds notes at the level you picked them, up to feedback.",
            controls: &[
                ("Freeze", "Captures what you play now and holds it as a pad to play over."),
                ("Sustain", "How much of a note's fading is held back."),
                ("Bloom", "How far a held note turns into feedback."),
                ("Harmonic", "The overtone the feedback goes to."),
                ("Bloom time", "How long the feedback takes to come up."),
                ("Freeze level", "How loud the frozen pad is."),
            ],
        },
        Stage::Octaver => &Help {
            about: "Adds the octaves below, as analog pedals do. Play single notes.",
            controls: &[
                ("1 down", "The level of the note one octave below."),
                ("2 down", "The level of the note two octaves below."),
                ("Dry", "The level of your own note."),
                ("Tone", "Rounds off the added octaves. Lower is smoother."),
            ],
        },
        Stage::Wah => &Help {
            about: "A resonant filter that sweeps by itself or follows how hard you play.",
            controls: &[
                ("Envelope", "Follows how hard you play instead of sweeping by itself."),
                ("Sensitivity", "How softly you can play and still open the filter."),
                ("Rate", "How fast it sweeps."),
                ("Low", "Where the sweep starts, closed."),
                ("High", "Where the sweep ends, wide open."),
                ("Resonance", "How sharp and vocal the wah is."),
            ],
        },
        Stage::Drive => &Help {
            about: "Overdrive, distortion and fuzz pedals.",
            controls: &[
                ("Type", "The kind of pedal, from smooth overdrive to fuzz and folding."),
                ("Drive", "How hard the sound is pushed into clipping."),
                (
                    "Low cut",
                    "Moves the bass cut before the clipping. Higher is tighter, lower is fuller.",
                ),
                (
                    "Bias",
                    "How lopsided the clipping is: even to the left, warmer and more broken to the right.",
                ),
                ("Mid", "Lifts or scoops the mids after the clipping."),
                ("Tone", "Rounds off the highs after the clipping."),
                ("Level", "How loud the effect is."),
            ],
        },
        Stage::Saturation => &Help {
            about: "Warmth and density, like tape or a console pushed a little.",
            controls: &[
                ("Drive", "How much warmth and density is added."),
                ("Lows", "Drives the lows harder or softer than the rest. Their level stays."),
                ("Even", "Adds even harmonics, as tubes do."),
                ("Tone", "Rounds off the highs."),
            ],
        },
        Stage::Crusher => &Help {
            about: "Digital grit from fewer bits and a lower sample rate.",
            controls: &[
                ("Bits", "Fewer bits are coarser and noisier."),
                ("Downsample", "Holds each sample longer, for metallic, old-sampler tones."),
                ("Follow", "Shrinks the steps with your playing, so quiet notes aren't swallowed."),
                ("Tone", "Rounds off the harsh top."),
            ],
        },
        Stage::Amp => &Help {
            about: "A tube amp's preamp, tone stack and power stage. Put a cabinet after it.",
            controls: &[
                ("Type", "The kind of amp."),
                ("Gain", "Drives the preamp: the amount of distortion."),
                (
                    "Low cut",
                    "Moves the bass cut before the preamp. Higher is tighter, lower is fuller.",
                ),
                ("Bias", "How lopsided the tubes clip: even to the left, warmer to the right."),
                ("Bass", "Lifts or cuts the lows after the preamp."),
                ("Mid", "Lifts or cuts the mids after the preamp."),
                ("Treble", "Lifts or cuts the highs after the preamp."),
                ("Presence", "Lifts or cuts the top of the power stage, after all distortion."),
                ("Master", "Drives the power stage, for thickness and squash."),
                (
                    "Sag",
                    "How far the power stage gives way under loud chords. 100% is as the amp does.",
                ),
                ("Level", "How loud the amp is, without changing its tone."),
                (
                    "Capture",
                    "Plays a capture of a real amp, a .nam file, instead of the built-in ones. Gain at 18 dB plays it as it was made.",
                ),
            ],
        },
        Stage::Cabinet => &Help {
            about: "The speaker cabinet and microphone after an amp or drive.",
            controls: &[
                ("Type", "The speakers in the cabinet."),
                (
                    "Mic",
                    "Where the microphone stands: the bright middle of the speaker to the left, its dark edge to the right.",
                ),
                ("Presence", "Lifts or cuts the bite of the pick."),
                ("Low cut", "Takes out rumble and boom below it."),
                ("High cut", "Takes out fizz above it."),
                ("Blend 1-2", "From only the first speaker file to only the second."),
                ("Level 2", "How loud the second speaker file is beside the first."),
                (
                    "Align 2",
                    "Moves the second speaker file later, or earlier to the left, which changes how the two add up.",
                ),
                (
                    "Speaker 1",
                    "Plays the recorded response of a real speaker, a WAV file, instead of the built-in cabinets.",
                ),
                ("Speaker 2", "Plays the recorded response of another speaker beside the first."),
            ],
        },
        Stage::Pitch => &Help {
            about: "Shifts the pitch and adds up to two harmony voices.",
            controls: &[
                (
                    "Poly",
                    "Shifts chords too, but delays the sound by 85 ms. Leave it off for single notes.",
                ),
                ("Semitones", "How far the first voice is shifted."),
                ("Fine", "Fine tuning of the first voice, in hundredths of a semitone."),
                ("Voice 2", "The interval of the second voice."),
                ("Level 2", "How loud the second voice is. 0% leaves it out."),
                ("Voice 3", "The interval of the third voice."),
                ("Level 3", "How loud the third voice is. 0% leaves it out."),
                ("Key", "The key the harmonies keep to, together with Scale."),
                (
                    "Scale",
                    "Moves harmonies that would leave the scale by a semitone. Off keeps fixed intervals.",
                ),
            ],
        },
        Stage::Sequencer => &Help {
            about: "Steps a held note through a pattern in time with the song. Play single notes.",
            controls: &[
                ("Pattern", "The notes it steps through, from the one you play."),
                ("Rate", "The length of each step."),
                ("Glide", "How much of each step slides to the next note."),
            ],
        },
        Stage::SynthVoice => &Help {
            about: "A synthesizer that plays the note you play. Single notes only.",
            controls: &[
                (
                    "Wave",
                    "The raw tone: saw for strings and brass, square for clarinet, sine for flute.",
                ),
                ("Octave", "Plays octaves above or below your note."),
                ("Sub", "Adds a square wave an octave below."),
                ("Detune", "Adds a second, slightly sharp voice for a thicker sound."),
                ("Glide", "How long it slides from note to note."),
                ("Vibrato", "How far the pitch wavers once a note has settled."),
                ("Vib Rate", "How fast the vibrato is."),
                ("Scoop", "How far below the note each new one starts, as singers and brass do."),
                ("Breath", "Adds breath or bow noise along with the tone."),
                ("Chiff", "A burst of noise at the start of each note, like a bow or flute."),
                ("Attack", "How slowly each note comes in."),
                ("Decay", "How long a note takes to fade. Held follows your string."),
                ("Release", "How slowly a note ends once yours has."),
            ],
        },
        Stage::Swell => &Help {
            about: "Fades every note in, like a volume pedal.",
            controls: &[
                (
                    "Threshold",
                    "How loud a note must be to start a swell. Raise it if noise starts them.",
                ),
                ("Attack", "How long the fade takes."),
            ],
        },
        Stage::Vocoder => &Help {
            about: "Makes the guitar talk with a voice on the plugin's sidechain. Silent without one.",
            controls: &[
                ("Response", "How fast it follows the voice. Short is clearer, long is smoother."),
                ("Hiss", "Adds the s and t sounds of the voice."),
                ("Gate", "Shuts out breathing and room noise quieter than this."),
            ],
        },
        Stage::SynthFilter => &Help {
            about: "A synthesizer's resonant filter, moved by your playing and in time with the song.",
            controls: &[
                ("24 dB", "Cuts twice as steeply."),
                ("Type", "What gets through: lows, a band or highs."),
                ("Cutoff", "Where the filter cuts."),
                ("Resonance", "How strongly the edge of the cut rings."),
                ("Envelope", "How far playing harder opens the filter. To the left it closes it."),
                ("LFO", "How far a wave moves the cutoff."),
                ("Rate", "How long one wave of the LFO lasts."),
                ("Drive", "Rounds off the peaks the resonance raises."),
            ],
        },
        Stage::RingMod => &Help {
            about: "Bells and robots from a tone multiplied with the guitar, or a shift in hertz.",
            controls: &[
                ("Mode", "Ring multiplies by a tone. Shift moves all frequencies up or down."),
                (
                    "Frequency",
                    "The tone, or how far to shift. A few hertz half mixed in make an endless phaser.",
                ),
            ],
        },
        Stage::Chorus => &Help {
            about: "Doubles the guitar with copies that drift in pitch.",
            controls: &[("Rate", "How fast the copies drift."), ("Depth", "How far they drift.")],
        },
        Stage::Flanger => &Help {
            about: "A jet-like sweep from a very short, moving delay.",
            controls: &[
                ("Rate", "How fast it sweeps."),
                ("Depth", "How far it sweeps."),
                ("Feedback", "How sharp the sweep is. To the left it sounds hollow."),
            ],
        },
        Stage::Phaser => &Help {
            about: "A soft, swirling sweep of notches.",
            controls: &[
                ("Rate", "How fast it swirls."),
                ("Depth", "How far it sweeps."),
                ("Centre", "The frequency it sweeps around."),
                ("Feedback", "How pronounced the swirl is."),
            ],
        },
        Stage::Tremolo => &Help {
            about: "Moves the volume up and down, or from side to side.",
            controls: &[
                ("Pan", "Moves the sound between left and right instead."),
                ("Sync", "Follows the song's tempo."),
                ("Rate", "How fast it pulses. T is triplet, D is dotted."),
                ("Depth", "How far the volume drops."),
                ("Shape", "From a smooth wave to hard on and off."),
            ],
        },
        Stage::Rotary => &Help {
            about: "A cabinet with a spinning horn and drum.",
            controls: &[
                ("Fast", "Spins up to tremolo speed. Off slows down to chorale."),
                ("Depth", "How strongly the spinning is heard."),
            ],
        },
        Stage::TranceGate => &Help {
            about: "Chops the sound in a rhythm, in time with the song.",
            controls: &[
                ("Pattern", "Which steps let the sound through."),
                ("Rate", "The length of each step. T is triplet, D is dotted."),
                ("Depth", "How quiet the closed steps are."),
                ("Length", "How much of each open step is heard."),
                ("Smooth", "Softens the edges of the steps."),
            ],
        },
        Stage::Glitch => &Help {
            about: "Stutters, reverses or stops the sound while Hold is on.",
            controls: &[
                ("Hold", "Plays the glitch for as long as it is on. Made to be automated."),
                ("Mode", "Repeat the last slice, play it backwards, or stop like a tape."),
                ("Slice", "How long the repeated piece is."),
                ("Stop time", "How long the tape takes to stop."),
            ],
        },
        Stage::Delay => &Help {
            about: "Echoes, in milliseconds or in time with the song.",
            controls: &[
                ("Ping-pong", "Echoes jump between left and right."),
                ("Sync", "Follows the song's tempo."),
                ("Time", "The time between echoes. T is triplet, D is dotted."),
                ("Feedback", "How many echoes there are."),
                ("Tone", "Darkens each echo further."),
                ("Modulation", "A tape-like wobble in the echoes."),
            ],
        },
        Stage::Reverb => &Help {
            about: "The sound of a room, from small to endless.",
            controls: &[
                ("Freeze", "Holds the tail forever and lets no new sound in, to play over it."),
                ("Type", "Natural rooms, a bright plate, splashing springs or a large hall."),
                ("Pre-delay", "The gap before the room answers. Longer keeps the notes clear."),
                ("Size", "How large the room is."),
                ("Decay", "How long the tail lasts."),
                ("Damping", "How fast the highs die away."),
                ("Low cut", "Takes the lows out of the tail, so it doesn't get muddy."),
                ("High cut", "Takes the highs out of the tail."),
                ("Modulation", "Makes the tail move, for a richer sound."),
                ("Ducking", "The tail steps back while you play and rises in the gaps."),
                ("Shimmer", "Feeds the tail back an octave up, so it rises as it fades."),
            ],
        },
        Stage::Pump => &Help {
            about: "Ducks the sound on every beat, as if a kick drum pushed it down.",
            controls: &[
                ("Rate", "How often it ducks. T is triplet, D is dotted."),
                ("Depth", "How far the sound ducks."),
                ("Release", "How much of each beat it takes to come back up."),
                ("Curve", "Comes back evenly to the left, late and quickly to the right."),
            ],
        },
        Stage::Autotune => &Help {
            about: "Pulls single notes to the nearest one in a scale. For voice, leads and bass.",
            controls: &[
                ("Key", "The key note of the scale."),
                ("Scale", "The notes it moves to. Off takes all twelve, whatever the key."),
                (
                    "Speed",
                    "How fast notes snap: 0 ms is the robot voice, slower keeps vibrato and slides.",
                ),
                ("Amount", "How far notes are pulled. 100% is all the way."),
            ],
        },
        Stage::Split => &Help {
            about: "Splits the sound in two: one goes on along the chain, the other down a path of its own until a Return.",
            controls: &[
                (
                    "Mix",
                    "How much of each comes back: only the chain to the left, only the path to the right.",
                ),
                ("Spread", "Moves the two apart: the chain to one side, the path to the other."),
            ],
        },
        Stage::Return => &Help {
            about: "Adds the paths of the splits before it to the chain again. Without one, that happens at the end.",
            controls: &[
                ("Level", "How loud everything is once it is added up."),
                (
                    "Last only",
                    "Brings back only the path split off last. The others go on to a later Return.",
                ),
            ],
        },
        Stage::Width => &Help {
            about: "Widens or narrows the stereo sound.",
            controls: &[
                ("Width", "0% is mono, 100% leaves it as it is, 200% is widest."),
                ("Mono below", "Keeps the lows below this in the middle."),
            ],
        },
    }
}
