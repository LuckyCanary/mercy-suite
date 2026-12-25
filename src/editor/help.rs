//! What the window says about each effect and control, in short and at length.

use crate::dsp::Stage;

pub struct Help {
    pub about: &'static str,
    /// By the labels on the card.
    controls: &'static [(&'static str, &'static str)],
}

impl Help {
    /// Empty for a control without a text, which the tests don't let pass.
    pub fn control(&self, label: &str) -> &'static str {
        let mut texts = self.controls.iter().chain([&MIX]);
        texts.find(|(of, _)| *of == label).map_or("", |(_, text)| text)
    }

    /// Those with a text of their own, by their labels.
    pub fn controls(&self) -> &'static [(&'static str, &'static str)] {
        self.controls
    }
}

/// For most effects that have one.
pub const MIX: (&str, &str) =
    ("Mix", "How much of the effect is blended with the sound before it.");

/// What turning a control does to the sound: by the card it is on, or empty for any, and its label.
/// Those for one card come first.
const MORE: &[(&str, &str, &str)] = &[
    (
        "Modulation",
        "Low cut",
        "Around 200 Hz stops a deep chorus from making low strings sound out of tune.",
    ),
    (
        "Modulation",
        "Tone",
        "Around 4 kHz sits behind a bright clean guitar instead of shimmering on top of it.",
    ),
    (
        "Modulation",
        "Stages",
        "4 is gentle and vocal, 6 fuller, 8 and 12 thick and synthetic, most of all with Feedback.",
    ),
    (
        "Modulation",
        "Centre",
        "Low growls along with the bass strings, high shimmers over the chords.",
    ),
    (
        "Modulation",
        "Feedback",
        "None is soft and natural. From 70% on it whistles along like a jet.",
    ),
    (
        "Modulation",
        "Fast",
        "Switch it in the middle of a held chord: the speeding up is the best part of the sound.",
    ),
    (
        "Modulation",
        "Brake",
        "The sound stands still wherever the horn stops. Let go for a slow start into a chorus.",
    ),
    (
        "Modulation",
        "Drive",
        "Around 15 dB gives the growl of an organ through a cabinet turned up too far.",
    ),
    (
        "Modulation",
        "Ramp",
        "Short snaps between the speeds, long takes a whole phrase to get there.",
    ),
    ("Modulation", "Distance", "Close is dramatic and sways a lot, far sits more easily in a mix."),
    (
        "Modulation",
        "Spread",
        "Wide throws the sound from side to side. Narrow keeps only the throb.",
    ),
    ("Modulation", "Rate", "Below 1 Hz is a slow drift, 5 Hz and more a warble."),
    (
        "Auto level",
        "Lock",
        "Play your hardest and softest for half a minute first, then lock it and record. Renders to a file never change the gains either.",
    ),
    (
        "Auto level",
        "Lowest",
        "Raise it if your drives need to be hit harder. Between the two nothing moves, so soft notes stay soft.",
    ),
    (
        "Auto level",
        "Highest",
        "Keep it a few dB above Lowest. The limiter is on as well, for what comes too suddenly.",
    ),
    (
        "Limiter",
        "Gain",
        "Quiet parts come up while the peaks stay where they are. Too much sounds flat and pumps.",
    ),
    (
        "Gate",
        "Release",
        "Short cuts the tail of the note off sharply, good for tight riffs. Long follows the natural fade.",
    ),
    (
        "Gate",
        "Close",
        "Set the threshold high enough for the noise first, then raise this until notes ring out without the gate fluttering.",
    ),
    ("Gate", "Hold", "Longer bridges the gaps in fast playing. Short stops riffs dead."),
    (
        "Gate",
        "Key",
        "Behind an amp or drive, noise is nearly as loud as notes. Choose Guitar there, so the gate can still tell them apart.",
    ),
    (
        "Width",
        "Type",
        "Double sounds like a riff recorded three times, once in the middle and once on each side. Spread sends different frequencies to each side, adds no echo, and vanishes in mono.",
    ),
    (
        "Width",
        "Time",
        "Short is a thicker guitar. From 20 ms on you start to hear separate players.",
    ),
    (
        "Synth Voice",
        "Release",
        "Short stops the synth with your string. Long lets it ring on into the next note.",
    ),
    (
        "Tremolo",
        "Release",
        "Short gives a quick duck and long full level. All the way up it swells for the whole beat.",
    ),
    ("Tremolo", "Length", "Short makes staccato stabs, 100% joins neighbouring steps into one."),
    (
        "Swell",
        "Attack",
        "Short takes only the pick away, like a bow. Long makes pads out of single notes.",
    ),
    ("Synth Voice", "Attack", "Short is plucked, long is bowed or blown."),
    (
        "Synth Voice",
        "Body",
        "Some notes come out fuller than others, as on the real instrument, and vibrato shimmers. \
         Violin goes with the saw. None is the bare synthesizer.",
    ),
    (
        "Synth Voice",
        "Dynamics",
        "At 0 only the loudness follows you. Turned up, soft notes are dark and hard ones bright, \
         even behind a compressor. Set gain by playing first, so that hard is where it should be.",
    ),
    (
        "Compressor",
        "Threshold",
        "Lower catches more of your playing and evens it out further. At the top it does nothing.",
    ),
    (
        "Compressor",
        "Type",
        "All three use the same knobs. Optical lets go in two stages, first quickly, then slowly after long notes. Squash adds more overtones the harder it holds back.",
    ),
    (
        "Compressor",
        "Auto makeup",
        "Turn the threshold down with this on and you hear what compression does, instead of the sound getting quieter. Makeup still adds to it.",
    ),
    (
        "Compressor",
        "Auto release",
        "Release then sets how it lets go of short peaks. After loud passages it takes about six times as long, so the level doesn't pump between chords.",
    ),
    (
        "Pitch",
        "Pan",
        "Your own guitar stays in the middle. Two voices, one on each side, sound like three players.",
    ),
    ("Pitch", "Pan 2", "Put it opposite the first voice to hear both apart."),
    ("Pitch", "Pan 3", "Often best in the middle, for an octave that carries the others."),
    (
        "Pitch",
        "Loose",
        "At 0 the voices move exactly with you and melt into one thick note. A third of the way sounds like a tight band, all the way up like a loose choir.",
    ),
    (
        "Vocoder",
        "Clarity",
        "Clips the guitar inside the vocoder, so there is sound for the words to shape even with a dark pickup, and plays s, t and k as noise. Start halfway.",
    ),
    (
        "Vocoder",
        "Formant",
        "Two or three semitones already change who seems to be talking. All the way up is a cartoon.",
    ),
    (
        "Vocoder",
        "32 bands",
        "Off sounds more like the machines of the seventies. On also needs more processor.",
    ),
    (
        "Ring Mod",
        "Follow note",
        "Without it each note clashes with the tone in another way. Play single notes; over a chord the last note stays.",
    ),
    (
        "Ring Mod",
        "Interval",
        "Whole octaves sound clean, a fifth is a hollow bell, and a semitone off is harsh on every note alike.",
    ),
    (
        "Ring Mod",
        "Feedback",
        "Shift Up by half a hertz to two, with this at 70% and Mix at 50%, is the endlessly rising flanger.",
    ),
    (
        "Layer ranges",
        "1 lowest",
        "Give this the same value as the highest of another layer, and the two together sound like the original.",
    ),
    (
        "Layer ranges",
        "1 highest",
        "For a bass, keep layer 1 clean below 200 Hz and drive layer 2 above it. The lows stay firm however hard the highs are driven.",
    ),
    ("Layer ranges", "2 lowest", "The counterpart of the first layer's highest."),
    ("Layer ranges", "2 highest", "Set it when a third layer takes over the highs."),
    (
        "Layer ranges",
        "3 lowest",
        "Only the highs into a long reverb make a shimmer that never gets muddy.",
    ),
    ("Layer ranges", "3 highest", "Usually left open, so nothing is missing at the top."),
    (
        "Compressor",
        "HPF freq",
        "Around 100 Hz keeps palm mutes from ducking the chords. Higher, it reacts to pick attack more than to body.",
    ),
    (
        "Compressor",
        "Sidechain",
        "Send the drums to channels 3 and 4 of this track, as for the vocoder. A low threshold with a release of 100 to 200 ms makes room for every kick.",
    ),
    (
        "Tremolo",
        "Starts",
        "With Each note, patterns and waves begin when you pick, in time with you instead of the song. Pump then dips just once for each note or hit.",
    ),
    (
        "Sequencer",
        "Steps",
        "Three, five or seven run against the beat and come around differently each bar.",
    ),
    (
        "Amp",
        "Bright",
        "Like the bright switch of old amps, it keeps soft playing clear at low gain, and the sound doesn't get fizzy when you turn the gain up.",
    ),
    (
        "Trigger",
        "Level",
        "Set it between your soft and your hard playing. The bar on the right shows where you are now.",
    ),
    (
        "Acoustic",
        "Body",
        "The neck pickup with its tone up gives the most to work with. Turn this down if low notes boom.",
    ),
    (
        "Acoustic",
        "Pairs",
        "Only for the 12-string: its low strings are doubled an octave up, its high ones in unison. Down for solos, up for strumming.",
    ),
    (
        "Autotune",
        "Speed",
        "Fast flattens every slide and wobble into steps, which is the known effect. Slow only corrects where a note settles.",
    ),
    (
        "Delay",
        "Time",
        "Under 50 ms thickens, around 100 ms is slapback, above 300 ms you hear separate echoes.",
    ),
    (
        "Drive",
        "Low cut",
        "Lows clip into mud first, so cutting them before the clipping keeps riffs tight.",
    ),
    (
        "Amp",
        "Low cut",
        "Lows clip into mud first, so cutting them before the preamp keeps riffs tight.",
    ),
    (
        "EQ",
        "Low slope",
        "12 dB sounds natural. Steeper ones take out rumble and leave the notes right above it alone.",
    ),
    (
        "EQ",
        "High slope",
        "12 dB sounds natural. Steeper ones take out fizz and leave the bite right below it alone.",
    ),
    (
        "EQ",
        "Mid 2",
        "One band can clear the mud around 350 Hz while the other adds bite around 2.5 kHz.",
    ),
    ("EQ", "Mid 2 freq", "Lift the band, sweep this until it sounds worst, then cut there."),
    ("EQ", "Mid 2 Q", "Below 1 for shaping the tone, above 3 for taking out one ringing note."),
    (
        "Wah",
        "Manual",
        "For moving the wah yourself: automate Position, or connect a macro or another source to it.",
    ),
    (
        "Wah",
        "Position",
        "Halfway, held still, gives the nasal tone of a pedal left standing there.",
    ),
    (
        "Wah",
        "Type",
        "Pedal is full at the heel and sharp at the toe, and keeps some of the lows, so notes don't get thin. Low-pass keeps all of them. Synth ladder clips inside the filter: turn up Resonance and Drive for a squelch that bites.",
    ),
    ("Wah", "Down", "Every pick starts dark and opens up as the note fades."),
    ("Wah", "Attack", "Short quacks on every pick. Longer opens after it, more like a foot would."),
    ("Wah", "Release", "Short is ready for the next note. Long closes with the ringing chord."),
    ("Wah", "Low", "Lower starts darker and gives a deeper, longer sweep."),
    ("Wah", "High", "Higher opens brighter and gives a wider sweep."),
    (
        "Wah",
        "Wave",
        "On top of your playing or Position, so notes can open with the pick and wobble in time.",
    ),
    ("Wah", "Drive", "With high Resonance it makes the filter growl instead of whistle."),
    (
        "Pitch",
        "Type",
        "Octaves is clean, like an organ under your chords, and comes a moment after the pick. Analog octaves buzzes like an old pedal and stumbles on chords.",
    ),
    (
        "Amp",
        "Type",
        "Clean stays clear longest. Crunch follows your picking. High gain is dirty throughout. Bass keeps the deep notes whole. Chime rings and breaks up early, for jangle and ambient. Modern is tight and dry, for low tunings.",
    ),
    (
        "Cabinet",
        "Type",
        "One speaker is open and light, four are tight and punchy, the American is scooped, the bass cabinet deep and dark.",
    ),
    (
        "Reverb",
        "Type",
        "Natural stays out of the way, plate is bright and dense, spring splashes, hall is wide and long.",
    ),
    (
        "Drive",
        "Type",
        "Overdrive and Screamer keep your picking, Distortion and Hard clip flatten it, the fuzzes bury it, Octave and Folder change the note itself. Warm, Tape and Tube keep all the lows and only thicken the sound.",
    ),
    (
        "Trim",
        "Follow my tempo",
        "It needs about two bars of steady playing, then keeps the tempo through pauses. For delays and tremolos when you play without a click. Leave it off when you record to one.",
    ),
    (
        "Cabinet",
        "Mic type",
        "For a thick lead or heavy rhythm, take a Dynamic near the middle and add a Ribbon as Mic 2. A Condenser suits clean sounds.",
    ),
    (
        "Cabinet",
        "Distance",
        "Above half it starts to sound like a speaker in a room rather than one at your ear. Room is all the way back already.",
    ),
    (
        "Cabinet",
        "Place 2",
        "One microphone in the middle and one at the edge, blended to taste, does more than an EQ after it.",
    ),
    (
        "Cabinet",
        "Mic 2",
        "Room gives a dry sound some air without any reverb. How much of it you hear is up to Blend 1-2.",
    ),
    (
        "Cabinet",
        "Level 2",
        "Only a balance between the two files. Alone, neither gets louder by it.",
    ),
    (
        "Delay",
        "Type",
        "Tape and Analog thicken and darken with every repeat, more the louder you play, so long feedback blends in instead of piling up.",
    ),
    (
        "Delay",
        "Place 2",
        "75% makes dotted rhythms, 67% triplets and 50% falls right in the middle. Turn Head 2 up to hear it.",
    ),
    (
        "Delay",
        "Head 2",
        "Like the extra playback head of a tape echo. It is heard once for every echo, but not repeated itself.",
    ),
    ("Delay", "Ducking", "Lets you use loud, long echoes without them covering fast playing."),
    (
        "Delay",
        "Low cut",
        "60 Hz only takes out rumble. Around 300 Hz the echoes sit behind the guitar.",
    ),
    (
        "Delay",
        "Feedback",
        "0% is a single echo. High settings go on and build up under your playing.",
    ),
    (
        "",
        "Input gain",
        "Everything that reacts to loudness depends on this: drives clip sooner, gates open earlier and compressors work harder when it is up.",
    ),
    (
        "",
        "Input",
        "Like the volume knob on your guitar: up is dirtier and more compressed, down is cleaner.",
    ),
    ("", "Output", "Only the loudness changes, not the tone, as nothing comes after it."),
    (
        "",
        "True peak",
        "The wave between two samples can be higher than both. Converters and MP3s bring that out as crackle, and this prevents it for a little more CPU.",
    ),
    (
        "",
        "Gain",
        "Up adds distortion, sustain and noise, and evens out your picking. Down cleans up and lets your picking speak.",
    ),
    (
        "",
        "Ceiling",
        "Nothing after the limiter gets louder than this. Leave a little below 0 dB for safety.",
    ),
    (
        "",
        "Release",
        "Short lets go at once and can sound restless. Long is smooth, but may still hold the next note down.",
    ),
    ("", "Sync", "The time is then set in note lengths and stays right when the tempo changes."),
    (
        "",
        "Shape",
        "Smooth shapes glide, hard ones jump. The more sudden, the more rhythmic it feels.",
    ),
    ("", "Length", "Longer lengths last more beats, shorter ones are busier."),
    ("", "Rate", "Slow gives gentle movement, fast becomes a warble or a rhythm of its own."),
    (
        "",
        "Sensitivity",
        "Up reacts to soft picking, but may stay fully open. Down needs a firm hand and leaves more range.",
    ),
    (
        "",
        "Attack",
        "Short catches the very start of the note. Longer leaves the pick alone and works on what follows.",
    ),
    (
        "",
        "Threshold",
        "It sets which part of your playing is touched at all. Everything on the other side of it passes.",
    ),
    (
        "",
        "Decay",
        "Short stays out of the way, long fills the gaps between notes and can blur fast playing.",
    ),
    (
        "",
        "When",
        "Loudness, pitch, speed, held notes, silence or a part of the song: each shows only the knobs it needs.",
    ),
    (
        "",
        "Level",
        "It only changes loudness here, so you can match the sound to how it was before.",
    ),
    ("", "Gap", "Without one, playing right at the limit would switch back and forth."),
    ("", "Harder by", "Low answers to every accent, high only to the strongest."),
    (
        "",
        "Lowest",
        "Together with Highest it makes a zone on the neck, so one part of it can sound different.",
    ),
    (
        "",
        "Highest",
        "Together with Lowest it makes a zone on the neck, so one part of it can sound different.",
    ),
    ("", "Speed", "Slow playing and fast runs can switch different effects."),
    ("", "After", "Longer avoids switching by accident, but comes later."),
    ("", "Last", "A short part at the end is good for fills, a long one for a change of sound."),
    ("", "Of every", "Set it to the length of your phrase, so it lands at its end."),
    (
        "",
        "Stays on",
        "For as long as it is true suits accents. A set time suits throws of echo. Until again works like a footswitch.",
    ),
    ("", "Time", "Short is a flash, long gives a phrase."),
    (
        "",
        "Starts",
        "In time with the song the change lands on the beat, a little after you play it.",
    ),
    ("", "Shortest", "Raise it when an effect chatters on and off."),
    ("", "Fade", "0 cuts back at once. Longer lets knobs glide home."),
    ("", "Layer", "A whole layer can come in with a hard pick, or step back while you play fast."),
    ("", "Ratio", "At 1:1 nothing happens. The higher, the less of your dynamics is left."),
    (
        "",
        "Range",
        "At a few dB the noise only steps back, which sounds natural. All the way is silence.",
    ),
    ("", "Low cut", "Cleans up boom and leaves room for the bass. Too high sounds thin."),
    ("", "High cut", "Takes away fizz, hiss and pick noise. Too low sounds dull and far away."),
    (
        "",
        "Resonance",
        "A peak at the cutoff that whistles and speaks as it moves. High settings also get louder there.",
    ),
    ("", "Low", "Up is fuller and warmer, down is leaner and clearer."),
    (
        "",
        "Low freq",
        "Low settings only touch the deepest bass, high ones also the body of the guitar.",
    ),
    (
        "",
        "Mid",
        "Up moves you forward in a mix, down is scooped: big alone, but easily lost in a band.",
    ),
    ("", "Mid freq", "Around 500 Hz is body and boxiness, 1 to 3 kHz is bite and presence."),
    ("", "Mid Q", "Low is a broad change of tone. High picks out one ring or honk to cut."),
    ("", "High", "Up brings air and pick attack, down is smoother and less noisy."),
    ("", "High freq", "Low settings also change the bite, high ones only the air."),
    ("", "HPF", "Without it a low string pushes the whole sound down, which you hear as pumping."),
    (
        "",
        "Makeup",
        "Compression makes loud parts quieter. This brings the whole back, so you can compare fairly.",
    ),
    (
        "",
        "Mix",
        "At 0% you hear only what came in, at 100% only the effect. In between, both play side by side.",
    ),
    (
        "",
        "Freeze",
        "The held sound no longer changes, so you can solo over it. Switch it off to let it go.",
    ),
    (
        "",
        "Sustain",
        "Higher keeps notes singing at one level. It also brings noise up as notes fade.",
    ),
    ("", "Bloom", "The note slowly turns into its overtone, as in front of a loud amp."),
    (
        "",
        "Harmonic",
        "An octave sounds natural, the fifth above it eerie, two octaves like a whistle.",
    ),
    ("", "Bloom time", "Short takes off at once, long only on notes you hold."),
    ("", "Freeze level", "Set it below your playing for a bed of sound."),
    ("", "1 down", "Adds weight like a bass playing along."),
    ("", "2 down", "Very deep, more felt than heard on small speakers."),
    ("", "Dry", "At 0% only the octaves are left, which makes a bass out of a guitar."),
    ("", "Tone", "Lower takes the edge off and sits further back. Higher is brighter and rougher."),
    ("", "Envelope", "Every note then has its own sweep, stronger the harder you pick."),
    (
        "",
        "Type",
        "Each has its own character. Try them at the same settings, then set the other knobs again.",
    ),
    (
        "",
        "Drive",
        "More is dirtier, longer and more even. Less keeps the attack and the notes of a chord apart.",
    ),
    (
        "",
        "Bias",
        "Even clipping sounds hollow and hard. Lopsided clipping adds the octave above, which ears take for warmth.",
    ),
    (
        "",
        "Quiet boost",
        "Go from clean to driven by how hard you pick, without the clean notes getting lost.",
    ),
    ("", "Lows", "Up thickens the bass with overtones, down keeps it clean under a dirty top."),
    ("", "Bits", "Around 12 is old-sampler grit, under 6 breaks up into noise."),
    (
        "",
        "Downsample",
        "Adds tones that have nothing to do with the note, from a metallic sheen to ringing.",
    ),
    (
        "",
        "Follow",
        "With it up, notes break up the same however quiet they get. Down, they crumble away as they fade.",
    ),
    ("", "Bass", "It works after the distortion, so it adds weight without mud."),
    ("", "Treble", "It works after the distortion: up cuts through, down hides fizz."),
    (
        "",
        "Presence",
        "Lifts the bite around the pick without touching the body. Down puts the sound further back.",
    ),
    (
        "",
        "Master",
        "Up adds the thick, squashed feel of an amp turned loud. Down keeps the sound open.",
    ),
    (
        "",
        "Sag",
        "More makes loud chords dip and bloom back, which feels spongy. 0% is stiff and tight.",
    ),
    (
        "",
        "Capture",
        "A capture brings the exact tone of one real amp at one setting, and costs more CPU than the built-in ones.",
    ),
    (
        "",
        "Mic",
        "The middle has all the bite and fizz. A little off it is what most records use, and the edge is round and dark.",
    ),
    ("", "Blend 1-2", "Two microphones or speakers together fill in what each one lacks."),
    ("", "Level 2", "A quiet second voice thickens, an equal one makes a real part of its own."),
    (
        "",
        "Align 2",
        "Even a fraction of a millisecond makes the sum fuller or hollow. Turn it until the lows are strongest.",
    ),
    (
        "",
        "Speaker 1",
        "A speaker decides more of an electric guitar's tone than the amp. Many files are free to find online.",
    ),
    ("", "Speaker 2", "A darker and a brighter file together often work better than either."),
    (
        "",
        "Poly",
        "Without it chords warble, as it follows a single note. With it you feel the delay when playing live, unless Fast is on too.",
    ),
    (
        "Pitch",
        "Fast",
        "Made for playing live in a lower tuning. Low, close chords and bass notes come out a little rougher, so switch it off for the final mix.",
    ),
    (
        "",
        "Semitones",
        "12 is an octave, 7 a fifth. Small shifts sound natural, large ones like a toy or a giant.",
    ),
    ("", "Fine", "A few hundredths beside your own note thicken it like a second guitar."),
    (
        "",
        "Voice 2",
        "3 or 4 is a third, 5 a fourth, 7 a fifth. With a Scale chosen it adapts to each note.",
    ),
    ("", "Voice 3", "Add it to two others for whole chords from single notes."),
    ("", "Level 3", "A quiet third voice fills a chord, an equal one makes it a choir."),
    (
        "",
        "Key",
        "Set it to the key of the song. Wrong keys give wrong notes, so check it first when it sounds off.",
    ),
    ("", "Scale", "Major is bright, minor dark, pentatonics skip the notes that clash most."),
    ("", "Pattern", "Each has its own rhythm or melody. Changing it keeps the time."),
    ("", "Glide", "None is a clean step, more slides like a finger on the string."),
    ("", "Wave", "Bright waves cut through and filter well. Round ones sit under the guitar."),
    ("", "Octave", "Down makes a bass line, up a lead above your playing."),
    ("", "Sub", "Adds weight below without changing the tune."),
    ("", "Detune", "A little is chorus-like warmth, a lot is sour and wide."),
    ("", "Vibrato", "Small amounts sound alive, large ones like a siren."),
    ("", "Vib Rate", "5 to 6 Hz is how singers and violinists do it."),
    ("", "Scoop", "A quarter tone makes notes slide into place. More sounds lazy or drunk."),
    ("", "Breath", "Air around the tone makes it less electronic."),
    ("", "Chiff", "It gives each note a clear start, which synths often lack."),
    ("", "Response", "Fast follows every consonant, slow blurs words into vowels."),
    ("", "Hiss", "Words are far easier to understand with it, as guitars have no such sound."),
    ("", "Gate", "Too high swallows quiet words, too low lets the room talk."),
    ("", "24 dB", "Steeper cuts sound more like classic synthesizers, 12 dB is more open."),
    (
        "",
        "Cutoff",
        "For lows it closes from bright to muffled as you turn it down. The envelope and LFO move from here.",
    ),
    ("", "LFO", "Small amounts breathe, large ones wobble in time with the song."),
    (
        "",
        "Mode",
        "The modes are different effects that share these knobs. Try each before turning them.",
    ),
    ("", "Frequency", "High tones ring like bells. Below 20 Hz it becomes a tremolo."),
    ("", "Depth", "Low is a hint of movement, full is the whole effect."),
    ("", "Feedback", "More makes the sound ring and stand out. Near the end it can take over."),
    ("", "Centre", "Low works on the body of the sound, high on its shimmer."),
    ("", "Pan", "The loudness stays even while the sound travels. Best heard on headphones."),
    (
        "",
        "Fast",
        "The horn and the drum take their time to change speed, which is half the charm. Switch it while you hold a chord.",
    ),
    ("", "Smooth", "Low clicks into place, high rounds the steps into a pulse."),
    ("", "Hold", "Nothing happens until it is on. Use a trigger or automation for it."),
    ("", "Slice", "Short buzzes, long repeats whole phrases."),
    ("", "Stop time", "Short is a sudden brake, long a slow sink."),
    ("", "Ping-pong", "Widens the sound, and leaves the middle free for your playing."),
    (
        "",
        "Modulation",
        "Pitch wavers a little, as with old tape. It keeps long sounds from going stale.",
    ),
    ("", "Pre-delay", "20 to 60 ms keep your notes in front of a large room."),
    ("", "Size", "Small is a box or a room, large is a hall. The echoes sit further apart."),
    ("", "Damping", "High is a room with curtains, low one with bare tiles."),
    ("", "Ducking", "Keeps fast playing clear with a large reverb, which then fills the pauses."),
    (
        "",
        "Shimmer",
        "Each pass goes up an octave, which grows into a glow like strings or an organ.",
    ),
    (
        "",
        "Curve",
        "To the right it stays down longer, as in dance music. To the left it breathes evenly.",
    ),
    ("", "Amount", "Less leaves some of the human wobble in, for a tuned but honest voice."),
    ("", "Spread", "Wide sounds big on headphones. In mono, both simply add up again."),
    (
        "",
        "Last only",
        "With several paths you can bring one back early, treat the sum, and bring the rest back later.",
    ),
    (
        "",
        "Width",
        "Above 100% what differs between the sides gets louder. A mono sound stays mono.",
    ),
    ("", "Mono below", "Bass from one side is weak on many speakers. Keep this around 100 Hz."),
];

/// More about a control on the card with this title, or empty.
pub fn more(title: &str, label: &str) -> &'static str {
    let label = if label.starts_with("Macro ") { "Macro" } else { label };
    if label == "Macro" {
        return "It has no sound by itself. One macro can open a filter, raise a drive and add echo \
                at the same time, each by its own amount.";
    }
    let found = MORE.iter().find(|(of, name, _)| *name == label && (of.is_empty() || *of == title));
    found.map_or("", |(.., text)| text)
}

pub const TRIM: Help = Help {
    about: "The level going into and coming out of the whole plugin. All layers share it.",
    controls: &[
        (
            "Follow my tempo",
            "Synced effects follow how fast you play instead of the project. Its tempo is still the hint, so set it roughly.",
        ),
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

pub const RANGES: Help = Help {
    about: "Splits the guitar or bass between layers by frequency. Where two layers meet nothing is lost.",
    controls: &[
        ("1 lowest", "Layer 1 hears only what is above this. All the way down it hears all lows."),
        ("1 highest", "Layer 1 hears only what is below this. All the way up it hears all highs."),
        ("2 lowest", "Layer 2 hears only what is above this. All the way down it hears all lows."),
        ("2 highest", "Layer 2 hears only what is below this. All the way up it hears all highs."),
        ("3 lowest", "Layer 3 hears only what is above this. All the way down it hears all lows."),
        ("3 highest", "Layer 3 hears only what is below this. All the way up it hears all highs."),
    ],
};

pub const LOOP_RECORD: &str =
    "Records what you hear, up to two minutes, and then plays it over and over.";
pub const LOOP_ADD: &str =
    "Records on top of the loop while it plays, for as many rounds as you like.";
pub const LOOP_STOP: &str = "Stops the loop, or plays it from the start.";
pub const LOOP_UNDO: &str = "Takes out what you added last, or puts it back.";
pub const LOOP_CLEAR: &str =
    "Forgets the loop, to make room for another. A file it was saved as stays.";
pub const CATCH: &str = "Saves the last two minutes you played, even though nothing was recording. Rec at the top has how it is saved. For a pedal, right-click here.";
pub const LOOP_SAVE: &str =
    "Saves a WAV file in Music, under Mercy Suite. The loop then comes back with the project.";
pub const LOOP_OPEN: &str =
    "Plays a WAV file as the loop, up to two minutes long, which also comes back with the project.";
pub const LOOP_LENGTH: &str =
    "Ends the recording by itself after so many bars at the project's tempo, or lets you end it.";
pub const LOOP_WAITS: &str =
    "Recording starts with the first note, so both hands can be on the guitar.";
pub const LOOP_LEVEL: &str = "How loud the loop is beside what you play now.";

pub const LIMITER: Help = Help {
    about: "Keeps peaks under a ceiling, last in the chain and shared by all layers.",
    controls: &[
        ("True peak", "Also catches peaks between samples, which can clip once converted."),
        ("Gain", "Pushes the sound into the limiter. More gain is louder and denser."),
        ("Ceiling", "The highest peak that gets through."),
        ("Release", "How fast the level recovers after a peak. Short is louder, long is smoother."),
    ],
};

pub const AUTO_LEVEL: Help = Help {
    about: "Finds the input gain and evens out sounds.",
    controls: &[
        ("Lock", "Keeps the gains it found, so that a take doesn't change halfway."),
        ("Lowest", "Your hardest picking is raised to at least this."),
        ("Highest", "Your hardest picking is turned down to at most this."),
    ],
};

pub const LFO: Help = Help {
    about: "A wave that moves knobs up and down.",
    controls: &[
        ("Sync", "Follows the song's tempo."),
        (
            "Shape",
            "The shape of the wave. Random jumps to a new place each time, Drift glides there. Draw your own beside it.",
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
    about: "Switches effects by how you play. Click Connect, then the effects it should switch.",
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
                ("Close", "How far below the threshold a note may fall before the gate closes."),
                ("Hold", "How long it stays open once a note has fallen that far."),
                (
                    "Key",
                    "What it listens to: the sound that reaches it, or the guitar as you play it.",
                ),
            ],
        },
        Stage::Eq => &Help {
            about: "Shapes the tone: cuts at both ends, and lifts or lowers what is between them.",
            controls: &[
                ("Low cut", "Removes everything below, such as rumble and boom."),
                ("Low slope", "How steeply the low cut falls, per octave."),
                ("High cut", "Removes everything above, such as fizz and hiss."),
                ("High slope", "How steeply the high cut falls, per octave."),
                ("Resonance", "Lifts the edge of both cuts for a more vocal sound."),
                ("Mid 2", "Lifts or cuts around a second frequency."),
                ("Mid 2 freq", "The centre of the second middle band."),
                ("Mid 2 Q", "How narrow the second middle band is."),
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
                ("HPF freq", "With HPF on, sound below this doesn't count for the level."),
                (
                    "Sidechain",
                    "Goes by the sound on the plugin's sidechain, such as a kick drum, and ducks under it.",
                ),
                (
                    "Auto makeup",
                    "Brings hard playing back to the level it came in at, whatever the threshold and ratio.",
                ),
                (
                    "Auto release",
                    "Lets go quickly after a single pick and slowly after long loud playing.",
                ),
                (
                    "Type",
                    "Clean only holds back. Optical sets in gently and lets go slowly, for ambient cleans. Squash grabs hard and adds some bite, for funk and country.",
                ),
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
        Stage::Wah => &Help {
            about: "Wah pedals and synthesizer filters that sweep, follow your playing or move by hand.",
            controls: &[
                ("Envelope", "Follows how hard you play instead of sweeping by itself."),
                ("Sensitivity", "How softly you can play and still open the filter."),
                ("Manual", "Stays where Position puts it, like a foot on the pedal."),
                ("Position", "Where the pedal is, from heel to toe."),
                (
                    "Type",
                    "What gets through: a band, the changing peak of a wah pedal, lows or highs. Synth ladder also lets lows through, and growls.",
                ),
                ("24 dB", "Cuts twice as steeply."),
                ("Sync", "Times the sweep or the wave to the song."),
                ("Wave", "How far a wave moves the filter on top."),
                (
                    "Drive",
                    "Clips before the filter, which rounds off the peaks the resonance raises.",
                ),
                ("Down", "Closes when you play harder instead of opening."),
                ("Attack", "How fast it follows a new note."),
                ("Release", "How slowly it goes back as the note fades."),
                ("Rate", "How fast it sweeps, or how fast the wave is."),
                ("Low", "Where the sweep starts, closed."),
                ("High", "Where the sweep ends, wide open."),
                ("Resonance", "How sharp and vocal the filter is."),
            ],
        },
        Stage::Drive => &Help {
            about: "Overdrive, distortion and fuzz pedals, and the gentler warmth of tape and tubes.",
            controls: &[
                (
                    "Type",
                    "The kind of clipping, from the warmth of tape and tubes to fuzz and folding.",
                ),
                ("Drive", "How hard the sound is pushed into clipping."),
                (
                    "Low cut",
                    "Moves the bass cut before the clipping. Higher is tighter, lower is fuller.",
                ),
                ("Lows", "Drives the lows harder or softer than the rest. Their level stays."),
                (
                    "Quiet boost",
                    "Makes softly played notes louder, but no dirtier. Hard ones stay.",
                ),
                (
                    "Bias",
                    "How lopsided the clipping is: even to the left, warmer and more broken to the right.",
                ),
                (
                    "Mid",
                    "Lifts or scoops the mids after the clipping, where each type has its own.",
                ),
                ("Tone", "Rounds off the highs after the clipping."),
                ("Level", "How loud the effect is."),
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
                    "Bright",
                    "Lets highs past the gain, for sparkle. It does less the higher Gain is.",
                ),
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
                (
                    "Mic type",
                    "Dynamic bites, Ribbon is soft and full, Condenser clear, Room stands well back.",
                ),
                (
                    "Distance",
                    "Moves the microphone back: fewer lows, more even, and some of the floor in it.",
                ),
                ("Presence", "Lifts or cuts the bite of the pick."),
                ("Low cut", "Takes out rumble and boom below it."),
                ("High cut", "Takes out fizz above it."),
                ("Mic 2", "Puts a second microphone in front of the same speaker."),
                (
                    "Place 2",
                    "Where the second microphone stands, from the speaker's middle to its edge.",
                ),
                ("Blend 1-2", "From only the first microphone or speaker file to only the second."),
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
            about: "Shifts the pitch, with up to two harmony voices, or adds the octaves below.",
            controls: &[
                (
                    "Type",
                    "Shift moves by any interval. Octaves takes chords too, Analog octaves only single notes.",
                ),
                ("1 down", "The level of the note one octave below."),
                ("2 down", "The level of the note two octaves below."),
                ("Dry", "The level of your own note."),
                ("Tone", "Rounds off the octaves below. Lower is smoother."),
                (
                    "Poly",
                    "Shifts chords too, but delays the sound by 85 ms. Leave it off for single notes.",
                ),
                ("Fast", "Brings the delay of Poly down to 21 ms."),
                ("Semitones", "How far the first voice is shifted."),
                ("Fine", "Fine tuning of the first voice, in hundredths of a semitone."),
                ("Pan", "Where the first voice sits, from left to right."),
                ("Pan 2", "Where the second voice sits."),
                ("Pan 3", "Where the third voice sits."),
                (
                    "Loose",
                    "Lets each voice come a little late and drift out of tune, like other players.",
                ),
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
                (
                    "Pattern",
                    "The notes it steps through, from the one you play. Drag the bars to draw your own.",
                ),
                ("Steps", "How many of the drawn steps play before it starts again."),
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
                ("Body", "The instrument the tone resonates in, which stays put as notes change."),
                ("Dynamics", "How much brighter and breathier it gets when you play harder."),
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
                (
                    "Clarity",
                    "Makes words easier to understand, with a brighter, more synthetic guitar.",
                ),
                ("Formant", "Moves the vowels: up sounds small, down sounds big. The notes stay."),
                ("32 bands", "Splits the sound twice as finely, for clearer vowels."),
                ("Gate", "Shuts out breathing and room noise quieter than this."),
            ],
        },
        Stage::RingMod => &Help {
            about: "Bells and robots from a tone multiplied with the guitar, or a shift in hertz.",
            controls: &[
                ("Mode", "Ring multiplies by a tone. Shift moves all frequencies up or down."),
                ("Follow note", "The tone follows the note you play, so every note rings in tune."),
                ("Interval", "How far the tone is above or below the note you play."),
                (
                    "Feedback",
                    "Sends the result through again. With a slow shift it rises without end.",
                ),
                (
                    "Frequency",
                    "The tone, or how far to shift. A few hertz half mixed in make an endless phaser.",
                ),
            ],
        },
        Stage::Modulator => &Help {
            about: "Chorus, flanger, phaser and rotary speaker: a copy of the guitar that keeps moving against it.",
            controls: &[
                (
                    "Type",
                    "Chorus doubles, Flanger sweeps like a jet, Phaser swirls, Vibe throbs, Rotary spins a speaker.",
                ),
                ("Sync", "Follows the song's tempo."),
                ("Rate", "How fast it moves, or how long one cycle takes with Sync."),
                ("Depth", "How far it moves."),
                ("Low cut", "Keeps the lows out of the copies, so the bass stays firm."),
                ("Tone", "Takes highs off the copies, for a darker, softer chorus."),
                ("Stages", "More stages cut more notches. 4 is the classic guitar phaser."),
                ("Centre", "The frequency it sweeps around."),
                ("Feedback", "How sharp the sweep is. To the left it sounds hollow."),
                ("Fast", "Spins up to tremolo speed. Off slows down to chorale."),
                ("Brake", "Stops the horn and the drum. Off spins them up again."),
                ("Drive", "Pushes the tube amplifier inside the rotary cabinet."),
                (
                    "Ramp",
                    "How long the horn takes to change speed. The drum takes five times as long.",
                ),
                ("Distance", "Moves the microphones away: less throb, more of the cabinet."),
                ("Spread", "How far apart the microphones are. 0% is mono."),
            ],
        },
        Stage::Tremolo => &Help {
            about: "Moves the volume up and down with a wave, a rhythm or the beat.",
            controls: &[
                ("Pan", "Moves the sound between left and right instead."),
                (
                    "Starts",
                    "What starts the wave over: nothing, each note you play, or each hit on the sidechain.",
                ),
                ("Sync", "Follows the song's tempo."),
                (
                    "Type",
                    "Wave is even. Harmonic sways lows against highs, Optical dips fast and recovers slowly, Pattern chops a rhythm, Pump ducks on every beat.",
                ),
                ("Rate", "How fast it pulses, or steps. T is triplet, D is dotted."),
                ("Depth", "How far the volume drops."),
                ("Pattern", "Which steps let the sound through."),
                ("Length", "How much of each open step is heard."),
                ("Smooth", "Softens the edges of the steps."),
                ("Release", "How much of each beat it takes to come back up."),
                (
                    "Shape",
                    "From a smooth wave to hard on and off. Pump comes back later and quicker.",
                ),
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
                ("Type", "Clean digital echoes, warm tape, or the dark ones of analog pedals."),
                ("Low cut", "Thins out the lows of each echo further, so they don't get muddy."),
                ("Head 2", "The level of a second echo in between, for rhythms."),
                ("Place 2", "Where the second echo falls, as a share of the time to the first."),
                ("Ducking", "The echoes step back while you play and rise in the gaps."),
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
        Stage::Autotune => &Help {
            about: "Pulls single notes to the nearest one in a scale. For voice, leads and bass.",
            controls: &[
                ("Key", "The key note of the scale."),
                ("Scale", "The notes it moves to. Off takes all twelve, whatever the key."),
                (
                    "Speed",
                    "How fast notes snap: 0 ms is the robot voice, slower keeps vibrato and slides.",
                ),
                ("Vibrato", "How much of your vibrato stays, even when notes snap fast."),
                ("Amount", "How far notes are pulled. 100% is all the way."),
            ],
        },
        Stage::Acoustic => &Help {
            about: "Makes an electric guitar sound like an acoustic one. Best with a clean sound, without an amp.",
            controls: &[
                ("Type", "Steel strings, a 12-string, or nylon strings on a classical guitar."),
                (
                    "Body",
                    "How much of the wooden body is heard. Less is thin and close, more is big and woody.",
                ),
                ("Tone", "Lifts or softens the highs."),
                ("Attack", "How far each pick stands out."),
                (
                    "Pairs",
                    "How loud the second strings of the 12-string are. The other types have none.",
                ),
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
                (
                    "Type",
                    "Stereo widens what already differs. Double and Spread make a mono guitar wide.",
                ),
                ("Width", "0% is mono, 100% leaves it as it is, 200% is widest."),
                ("Time", "Only for Double: how much later the second players come in."),
                ("Mono below", "Keeps the lows below this in the middle."),
            ],
        },
    }
}
