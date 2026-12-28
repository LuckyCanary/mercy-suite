# Working on Mercy Suite

A VST3 (and CLAP) multi-effect: input trim, gate, EQ, compressor, sustainer, wah,
drive, amp, cabinet, pitch shifter with harmony voices and octaves, swell,
vocoder, autotune, acoustic, modulation (chorus, flanger, phaser and
rotary speaker), tremolo, delay, reverb, width, limiter and output trim. That is the default order.
The tremolo also chops patterns and pumps with the beat: before the delay echoes fill the gaps,
moved behind the reverb the tail ducks too. Everything between the trims except the limiter can be
moved on the Chain
page. The chain can also hold any number of copies of each effect, anywhere in it. The vocoder
talks with the voice on the sidechain input, which the compressor and the tremolo can react to as well. The pitch shifter's Poly mode delays the whole plugin
by its 85 ms frame, or by a quarter of it with Fast, and the swell by its 5 ms lookahead, and tells the host; the bypass path is
delayed to match, and the swell and the vocoder listen as late as the sound that reaches them (`run_effects` in `layer.rs`).
Copies that delay the sound add to that without a limit. The ids hosts know the
plugin by (`CLAP_ID`, `VST3_CLASS_ID`) have its first name, Eightfold. They must never change, or
projects lose the plugin.

- Adding an effect: a `dsp` module implementing `Effect`, its settings in `layer.rs`, its line in
  `stages.rs` (which sets its default place), a params struct with new ids, its `EffectKnobs`, a
  line in `effects!` and an entry in `PLACES` in `params.rs`, its knobs in `editor/faces.rs`, what
  they do in `editor/help.rs`, its group in `Group::stages` in `editor/mod.rs`, and a test in
  `dsp/tests.rs` that measures what its knobs promise. New settings must default to the sound
  without them, so existing projects keep sounding the same.

- Help: every control needs a text in `editor/help.rs`, short and long, which tooltips, the manual
  (`editor/manual.rs`) and Explain (`editor/guide.rs`) share.

- Presets: `PRESETS` in `presets.rs` are whole sounds, by the parameter ids of the first layer, and
  `EFFECT_PRESETS` settings of a single effect, which are all that the menu on its card offers:
  the uses people look for by name, under a heading where there are more than a few (`heading`). Whole sounds are
  few, each for a use of its own, and named and grouped by that use, not by players or songs. What
  users save are text files in `%APPDATA%\Mercy Suite\Presets`, single effects in a folder of the
  effect's name (`library.rs`). They hold only what differs from the defaults, one more reason not
  to change a default. The name of the sound each layer plays is saved with the project.
  Their `ly_lv` brings each to about the loudness of the input where the playing is loud, by
  `preset_report`, or as close as keeps its peaks below -1 dB there.
  Stacking one on a layer (`Sound::add_chain`) leaves what plays there: an effect that is already on
  joins as a copy behind it, unless it is there with the same settings. Only the amp and the cabinet
  are replaced. The order stays the layer's, and its level becomes the lower of the two.

- The order is one parameter per effect, its place. When it changes, only the effects that have to
  move fade out and in again; the others play on (`find_moves` in `run.rs`).

- Copies: the first of each effect in a layer has host parameters, whose list can't grow after
  loading. Copies (`EffectParams` in `params.rs`) keep the same knobs in the saved state instead,
  under `l1_copies` and so on, and in presets as lines starting with `c0`, which older versions
  skip. Each names the first effect it comes after and moves along with it. `Publisher` in
  `dsp/copies.rs` builds them off the audio thread and hands over a plan for all layers with room
  for everything; the audio thread swaps it in, lets what leaves fade out, and hands the old one
  back to be freed at the next change.

- Subchains: any effect of a layer, the first or a copy, can hold copies that work on nothing but its
  sound (`dsp/subchain.rs`, `Subchain` in `params.rs`). They follow it in the order and are saved
  as `c3 dr_ in dl_ 1`, with the holder and the blend, which older versions take for a copy beside
  the first of its kind. An effect in a subchain has none itself.
  - Blending is the holder's own Mix, which then goes around the whole subchain, so its knob,
    automation and assignments still work. Holders without one use the blend of the subchain, which
    the host doesn't know. Effects with a `mix` must say so in `Effect::mix`, and leave only the
    effect at 1.
  - What goes around waits for the latency of the holder and its subchain. While the holder is off,
    neither its subchain nor that latency counts.
  - A `Group` stays with a holder whose subchain was emptied, so the mix goes back without a click.

- One chain is one layer in the code (`LAYERS` in `params.rs`). What several tracks need, such as
  balance and doubled parts, is Reaper's, through the scripts in `reaper/`. An effect Reaper already
  has as good is set up there too (`Reaper Effects.lua`) rather than built here.

- Splits: a split is a holder like any other, but its subchain works beside the effects that follow
  it instead of inside it (`Path` in `dsp/split.rs`, `run_path` and `rejoin` in `layer.rs`). Its
  sound comes back at the next return, or at the end of the layer. `route` finds the return of each
  path for every block; where that changes, the path falls silent first. The earlier of the two
  waits for the other, so side by side only the slower counts towards the latency.
  An effect on a path holds none itself, so more paths take more splits in the chain.

- Modulation: each layer has two LFOs, an envelope and a note envelope that follow the input as
  played, and the pitch of the note (`dsp/modulation.rs`); the plugin has eight macros for the
  host's automation, which also reach the knobs of copies. Any of them can move any knob of the
  layer's effects by an amount either way, in shares of the knob's range (`modulation.rs`, the
  Motion page, its Connect buttons and the right-click menu of every effect's knob or switch).
  - A knob is addressed by its layer, the copy it is on or none for the first of an effect, and its
    parameter id in the first layer. Copies have a number for that, the one in `c0`, which they keep
    when saved, moved, or when others go (`Copies::set` in `params.rs`). Older versions numbered
    them by their place, so their copies keep that as their number.
  - An assignment is saved like a setting: `env>dr_dr 0.5` or `lfo1>c2_dr_dr -0.3`, in the state
    under `l1_moves` and so on, and as such lines in presets, where older versions skip them as
    unknown. Those to knobs that aren't there do nothing.
  - The parameters stay where they were set. An effect with assignments plays with a second set of
    its knobs that follows the first, moved, for every block of 32 frames (`MovedEffect`), so a new
    knob or effect needs nothing extra. Without assignments none of this runs.
  - The sources hear the input without the delay of slower effects before the one they move: behind
    a Poly pitch shifter they come its delay early. Moving a switch that changes the latency (the
    pitch shifter's Poly, Fast and On, the swell's On) makes the host adjust every time, so it isn't for
    LFOs.

- Triggers: each layer has three (`dsp/triggers.rs`, `triggers.rs`, the Triggers page). Each waits
  for one condition: the level, a pick harder than those before, the pitch, the speed, a held note,
  silence or a part of the song. It is a source like the others, at 0 or 1 with a fade when it lets
  go, so it moves switches and knobs through the same assignments (`t1>dr_on 1`, or -1 to switch
  off what is on).
  - `ta_ly` lets a trigger decide when the sound is heard. That turns down what comes out, while
    the effects play on. No assignment is needed.
  - Notes count from the Note source's Threshold. Bars have four beats, as for the LFOs, and
    changes wait for the beat only while the host's song plays.
  - The window tells the audio thread which layer's triggers it shows (`Meters::watch`), so that
    those not in use yet can be set by playing. They cost nothing otherwise.
  - Their parameters follow the macros, because hosts may know the older ones by their number.

- The tempo of the playing (`dsp/tempo.rs`) replaces the project's in `lib.rs` before anything uses
  it, so every synced effect follows it at once, but then nothing lines up with the song's beats.
  It compares the distances between notes with tempos up to 0.6 octaves from the project's, which
  is all that tells a tempo from its double. Without a steady beat it says nothing and the project's
  tempo stays. `tempo_report` (run like `drive_report`) prints what it finds in takes.

- Mercy Notes (`takes/`, its window in `editor/takes.rs`) is a second plugin in the same file, with an
  id of its own. It records what the track plays, finds the notes and plays the take with the changed
  ones in place of the track, at the same place in the song. Hosts give plugins no recorded sound
  without ARA, which the framework doesn't have, so the take has to be played through once.
  - The sound is saved as a WAV file in `Music\Mercy Suite\Takes`. Projects keep its path, where in the
    song it starts, and the notes themselves rather than only the changes, so a better detector never
    moves the changes of an old project to other notes.
  - It knows the whole take, so it shifts without delay (`takes/shift.rs`), unlike the effects that
    play live. Only stretches with changes are worked out (`Patch`); the rest is the recording itself.
  - Exports (`takes/tab.rs`) put the notes on a grid of sixteenths or eighth triplets, beat by beat,
    by the tempo and time signature the host gave when the recording started. Frets come from the
    cheapest way to move the hand over the whole take. Takes edited here have no techniques.
  - Tabs from recordings have bends, slides and vibrato (`takes/technique.rs`), of single notes only.
    Guitar Pro reads vibrato from an instruction of its own (`<?GP ...?>`), as its import doesn't know
    `wavy-line`. `technique_accuracy` counts how many are right. Labelled tabs rendered through MIDI
    are no test for it: they play every note plain, so all that is found there is wrong.
  - `takes_report` (run like `drive_report`, with `MERCY_RENDER` for a folder) tunes takes with it,
    and `draw_takes` draws its window like `draw_pages`.

- Drive's Quiet boost (`dsp/lift.rs`) goes by how hard each note was picked, not by the level of the
  moment, which would hold up every fading note like a compressor. A note cut off by the hand is
  forgotten at once, or a soft one right after a hard one would be taken for its end.

- Auto level (`dsp/auto_level.rs`) adds a gain in front of the layers and one behind them. The first
  goes by the hardest picking of the last while, never by the average, or it would even out the
  playing that Dig In, the sources and the triggers live from. Only picks count as playing, so noise
  isn't raised. The second compares what comes out with what goes in, so it doesn't depend on how
  hard is played, and undoes a layer level set on purpose too. The gains found are saved with the
  project. Renders and Lock hold them, so a file comes out the same every time.

- Pedals (`pedal.rs`): hosts can only teach a pedal what is a parameter, so the looper's buttons and
  the arrows between sounds are parameters too, which act as they go on. A right click on one of
  those buttons moves its parameter to where it is, so that the host takes it for the last touched.
  The window loads the sounds, so those two need it open. They go through what the browser lists;
  its favourites are kept by name in a file beside the presets' folder.

- The take report (`dsp/report.rs`) listens to the input only while the host records, and speaks only if
  something is wrong. Tuning goes by the median of the last held notes, noise by stretches whose level
  holds still, which no string does. `report_report` (run like `drive_report`) prints what it says
  about takes. Doubled takes are compared through a list that the plugins of a process share
  (`dsp/double.rs`), which works only while the host runs them in one. The same listening (`dsp/tuning.rs`) goes on while the window is open and the tuner is off,
  for the sign in the tuner's place.
- The timing view (`dsp/timing.rs`, `editor/timing.rs`) can't know the delay of the interface, and no host
  tells it, so the player measures it with Set zero. Until then picks are only measured by each other.
  Its click is added last, late by the plugin's own latency, since the host plays the plugin early by it.

- Catch (`dsp/catch.rs`) remembers the input in a ring. Saving swaps the ring for an empty one instead
  of copying it, so the audio thread never waits. The 46 MB at 48 kHz, and as much again
  for the sound with effects, are set aside once something is played, not for every track that has the
  plugin. Renders aren't remembered. Pauses are left out by whole
  beats, so that its tab (`takes/jam.rs`) stays in time. Where the beats are isn't known: the first note
  starts a bar, and the grid goes where most notes are. `jam_report` (run like `drive_report`) writes
  tabs of takes.

- What becomes tab is heard by `takes/guitar.rs`, a network for guitar whose weights, 41 MB, aren't in
  the repository: they ship as `Mercy Suite guitar.bin` in the bundle's `Contents/Resources`, or next to
  the plugin. Without that file, `takes/ear.rs` does it with a smaller network, which finds fewer notes.
  - `MERCY_GUITAR=<file>` gives the tests the weights.
  - `tab.rs` picks a tuplet for each beat by how close its notes are to it, and strings and frets by costs
    learned from tabs and GuitarSet. Told which part of the neck, it goes by what is hard for a hand there
    (`hand.rs`), which only works with that: `MERCY_NEAR=2` has `tab_accuracy` count both.
- The Tab page (`takes/tabber.rs`, `takes/phrase.rs`, `editor/tab_sheet.rs`) keeps the recording with its
  notes. A correction makes a new `Phrase` in place of the old one, which is all that undo needs, and
  every file is written from it. It also holds all notes on the strings they are shown on
  (`Note::open`), so that none moves because of another.
  - Another part of the neck (`Phrase::moved_to`) frees all strings again: they were held where the last part
    had them.
  - `Note::sure` is a chance, so whatever finds the notes has to give one: `ear.rs` learned its own
    from right and wrong notes. The page shows those below `DOUBT` in red.
  - Test clips are written as they were played: a jam's tab moves phrases together, and `Phrase::moves`
    takes that back. `MERCY_TABS="...\Music\Mercy Suite\Test Clips" cargo test --release tab_accuracy
    -- --ignored --nocapture` measures the finder with them. That keeps what the network heard in a
    `.guitar` or `.heard` file beside each clip, to be deleted when the network changes.
    `clips_report` (with `MERCY_AUDIO`) shows how takes are cut.

- The looper (`dsp/looper.rs`) sits behind the layers and before the limiter. The window sets its
  memory aside on the first command and reads the loop back through `LoopControl`: the audio thread
  fills a copy a little at a time, and gives up on it if the loop changes meanwhile. Only the last
  addition is kept apart. The one before is mixed in as the loop goes around, or while it is stopped.
  Projects keep only the path of the WAV file a loop was saved to or opened from, never the loop
  itself. A file is read into a whole new tape, which the looper swaps for its own once that is quiet.

- The window: each effect's knobs are listed once, in `editor/faces.rs`, for the first of its kind
  and its copies alike, and `Hand` in `editor/controls.rs` changes either. The host doesn't know what
  copies are set to, so every change to them or to the chain also moves the parameter `Chain Edits`,
  which does nothing else: the framework can't tell the host that the state changed, but hosts such
  as Reaper should save the whole state for their undo when a parameter moves. Loading a state puts it
  into the copies already playing where it can, so an undo doesn't interrupt the sound. The first
  effects a layer's chain shows while they are switched off are saved as `l1_shown` and so on. A knob's
  outer ring shows how far sources can move it, and the dot on it where it is now. That comes from
  `SuiteParams::moves`, once per effect and frame. Removing an effect from the chain also removes
  what moves its knobs, and a duplicate gets the same.
  The window's size is kept for all projects in `%APPDATA%\Mercy Suite\zoom`.
  `cargo test draw_pages -- --ignored` draws every page into `target/window`,
  and `draw_cards` the card of every effect.

- The Play page (`editor/play.rs`) has no list of knobs for each sound: `MAIN` ranks the knobs of all
  effects, and the first of those that play are shown, so sounds that users save get theirs too.
  Macros with assignments come before them. Its tuner and input level are only worked out while the
  page is in sight (`Meters::show_play`).

- Files: an effect can play what is in a file: the cabinet recorded speaker responses (WAV), and the
  amp captures of real amps made with Neural Amp Modeler (`.nam`). A `FileSlot` (`files.rs`) beside
  the effect's knobs keeps the path, which goes into the saved state (`l1_files`) and into presets
  as a line older versions skip, and says why a file can't be used; the effect then plays its
  built-in sound. Files are read, prepared and built off the audio thread, on a thread of their own
  when chosen in the window, and handed over by `dsp/handover.rs` with a fade. An effect that plays
  files lists its slots in `EffectKnobs::files`, shows them through `Face::files`, and shares them
  with the second set of knobs it plays from while a source moves it (`EffectKnobs::follower`), so
  assignments never load anything again. Choosing a file marks an edit like a change to a copy.
  The list (`editor/files.rs`) searches a folder with all in it, a few milliseconds in each frame
  (`editor/hunt.rs`). Its favourites are paths in a file beside the presets' folder.
  Never commit recordings made by others; the tests make their own.
- Overload: `guard.rs` times every buffer. Once the effects have needed over 90% of the time there is
  for half a second, or buffers in a row were late, the window warns and names the heaviest. Nothing is
  ever switched off for it, as a sound that changes by itself is worse than one that crackles.
- `cost.rs` has rough costs of the effects, from `copy_cost` and `capture_cost`. With the load
  measured they tell what most likely still fits, and which effects are the heaviest. Update them
  when an effect gets much slower or faster.
- 32 copies play, and 8 captures are loaded at once (`params.rs`). What a
  project or sound has beyond that stays in it and in sight, but silent.
- Speaker responses play without latency. The long part of a response is worked on in blocks whose
  work is spread over the time they last (`dsp/convolver.rs`); `speaker_spikes` (run like
  `cpu_cost`) prints the worst 32 samples beside the average.
- The acoustic guitars (`dsp/acoustic.rs`) aren't measured instruments. Their bodies are responses
  worked out from hundreds of resonances (`dsp/wood.rs`), tuned by `acoustic_report` (run like
  `drive_report`) until the octaves fall off about as those of a guitar in front of microphones:
  steel 5 dB from 1 kHz up, nylon 10. Notes fade faster than the electric guitar's, highs first.
  The low four pairs of a 12-string are an octave apart, the B and high E pairs in unison. It can't
  know which string plays, so it goes by the lowest note: from the open B up all pairs are in unison,
  and with anything lower, low sound gets more octave and high sound more unison. Its octaves (`dsp/doubler.rs`) come from narrow bands
  (`dsp/bands.rs`), each turned twice as fast, because shifting by splicing warbles on chords. Sound above the reach of the pickup has to be made up, since the takes hold almost none.
- Pitch's Fast looks at as long a frame as Poly but plays only the newest quarter of it, through
  windows that rise slowly and fall quickly (`PhaseVocoder::fast`). `pitch_report` (run like
  `drive_report`) compares shifted takes with the same takes slowed down, which have the right pitch
  without any shifting: Fast is as close as Poly, 21 to 26 dB, where Mono gets 11 to 14 on chords.
  On steady close low chords Poly is 2 to 40 dB cleaner, and on bass notes moved up too. Both move
  steady partials as the whole shape a wave has in the spectrum (`dsp/pitch/skirts.rs`), which takes
  10 to 20 dB off what rings between the harmonics; the rest moves by whole bins. A shorter frame
  blurs those completely, and the bands of the octaves, turned by any other ratio, get only 6 to 9
  dB on the takes.
- Pitch's Octaves (`dsp/pitch/octaves.rs`) use the same bands, turned half and a quarter as
  fast. How wide the low bands are is a trade: at 10 Hz the octaves come 12 to 15 ms after the pick,
  and what isn't an octave of a note is 24 dB below them on an open E chord; at 15 Hz 7 to 10 ms and
  19 dB. Poly comes 90 ms late at 34 dB. Half an angle can be either of two opposite ones. Each band
  goes on from its last; making neighbours agree instead sounds worse, as bands between two notes
  then keep changing sides. There is no octave up, as doubling also doubles how far the bands'
  filters turn it, so wide bands cancel each other and narrow ones come 50 ms late or more.
- Captures run in the `nam-rs` crate, one for each side, but only one while both sides are the same.
  `dsp/capture.rs` measures how loud a capture gets at each gain when it is loaded, so Gain drives
  it without changing the loudness; at the knob's default it plays as it was made. If the project
  has another sample rate than the capture, the amp resamples and reports the delay (about 1 ms).
  `INTERFACE_DBU` there stands in for the level of the player's interface, which the input gain says
  nothing about. `capture_cost` (run like `cpu_cost`) prints the load and loudness of the captures
  listed in `MERCY_CAPTURES`. The example models of
  [NeuralAmpModelerCore](https://github.com/sdatkinson/NeuralAmpModelerCore) are free to try.
- The trims, the limiter, the macros and the bypass are `SuiteParams`, the chain is `LayerParams`. A
  preset sets only the chain, so its loudness belongs in `ly_lv` rather than the output trim. The
  input gain (`tm_gn`) belongs to the instrument, so no preset sets or keeps it. The one found last is in
  `%APPDATA%\Mercy Suite\gain`, where new plugins and the Reaper scripts take it from. Set gain by
  playing (`editor/level.rs`) picks it so that the hardest picking peaks at -12 dB.

- Modulation (`dsp/modulator/`) was four effects and keeps the parameter ids of the chorus. Its name
  in the code is Modulator, as `modulation.rs` is about what moves knobs. A change of type fades the
  old one out before the new one starts from silence. The tape flanger delays its dry sound by 1 ms,
  so that the moving copy can overtake it, and tells the host; what goes around it in a subchain is
  late by the same, so the sweep passes zero there too. What an effect was called before it became a
  type of another still finds it in the search (`also_called` in `editor/chain.rs`).

- The reverb types (`dsp/reverb/`) all work in the same delay lines, whose lengths come from the
  natural type, so a new one costs no memory and no time while another plays. Changing the type
  drops the old tail with a short fade. Without Modulation, cuts and Ducking the natural type must
  sound exactly as it did before there were others.

- The cabinets are voiced for the dynamic microphone. The other kinds and the distance are filters and
  a few reflections on top (`Microphone` in `cabinet.rs`), and leave a dynamic one at the grille
  exactly as it was. `response.rs` tests that all are about as loud. Two microphones share the
  cabinet's filters and are lined up in time, so blending them makes no holes.

- An effect fades out with the settings it had (`Voice::last` in `slot.rs`), since a new sound sets it
  anew at the same moment. `change_report` in `presets.rs` measures how far changes between the
  sounds stand out. What is left there are notes starting, and sounds that come at another delay.

- Switched off, the delay and the reverb ring out (`RINGS_OUT` in `slot.rs`): they take no new sound
  and keep the settings they had, then cost nothing again. They stop within 20 ms as every other
  effect does when they move in the order, when they hold a subchain, and when the reverb is frozen.
  A layer's own delay and reverb have a spare each for a new sound (`Slot::with_spare`): the window
  announces it (`Meters::change_sound`), and once other settings arrive the old voice rings out as it
  was while the spare starts from silence. Copies have none, since a new sound takes them away.
  A sound that has them on with other settings changes what still rings.

- Patterns: the tremolo plays built-in patterns or 16 steps drawn as bars
  (`editor/steps.rs`). The steps are parameters, so automation, presets and undo know them. Drawing on
  a built-in pattern copies it into the steps first and changes the pattern to Drawn.

- Test: `cargo test`. The tests measure the sound, run the window without a display, and fail if
  processing allocates memory. `cargo test --release -- --ignored --nocapture cpu_cost` prints
  the processor load. `tail_cost` (same way) compares it while playing, in the silence after and
  with input too small to be sound. `preset_report` (same flags, with `MERCY_AUDIO` listing WAV takes,
  `;`-separated) runs every preset over real playing and prints level, noise between phrases,
  hiss, peaks, clicks and load, for evening out the presets; `MERCY_PRESETS` limits it to
  names containing one of its `;`-separated parts and adds single effects (`Compressor Light`), or names
  `.txt` files written like saved sounds, for trying out new ones, and `MERCY_RENDER` names a folder it writes
  what it played to, for listening. It takes every file for 48 kHz, whatever the file says.
  `reference_report` (same way) compares the presets in `MERCY_PRESETS` with `MERCY_REFERENCE`, the
  same take played through something else, at any rate and up to a second early or late. At equal
  loudness it prints the tone in third octaves, how much that moves over time, dynamics, noise and
  width, and writes a page for each into `MERCY_RENDER` for finding out by ear, blind, whether they
  differ (`src/reference`). `drive_report` (same way) prints how
  loud and how bright each drive and acoustic guitar makes the takes; after changing one, set its `trim_db` so its
  loudness stays, or every preset with it shifts. `tracker_report` (same way) counts
  how often the pitch tracker briefly loses a ringing note or flips an octave over those takes.
  `voice_report` (same way, with 44.1 kHz takes of a voice) prints how late and how often wrong the
  tracker is on them, and how far from a note autotune leaves them. `vocoder_report` (same way,
  with the voices in `MERCY_VOICE`) prints how closely the vocoder's words follow them. Autotune
  has the tracker's prompt mode, which asks twice as often, because a voice never stands still.
- `.github/workflows/ci.yml` runs for pull requests and pushes to `main`: formatting, clippy with
  warnings as errors, the tests, pluginval (VST3) and clap-validator (CLAP) on a `check-allocs`
  build, and Mercy Studio's own checks. It ends with a zip of everything to install, under
  "Artifacts" on the run's page.
- To release, raise `version` in both `Cargo.toml` files, then push a tag such as `v0.2.0`. The same
  workflow then publishes the zip as a release, once every check has passed.
- The weights of the guitar network are the file of the release `guitar-network-2`. For new ones, make
  a release with the next number and change its name and the checksum in `ci.yml`. A released file
  is never replaced, so that older versions can still be built.
- Build for Windows from Linux: `cargo xwin build --release --target x86_64-pc-windows-msvc`
  (on Windows itself, `cargo build --release`). Then copy `mercy_suite.dll` from
  `target/x86_64-pc-windows-msvc/release` (`target/release` on Windows) to
  `Mercy Suite.vst3/Contents/x86_64-win/Mercy Suite.vst3`. Hosts only find the plugin under exactly
  those names.
- Before sharing a build, prefix that command with
  `RUSTFLAGS="-C target-feature=+crt-static --remap-path-prefix=$HOME=."`, or the plugin file
  contains your user name in its build paths. The first flag repeats `.cargo/config.toml`, which
  `RUSTFLAGS` replaces.
- `vendor/nice-plug` is the plugin framework, version 0.4.2, with fixes marked "Mercy Suite" in it: a
  plugin removed with a task still waiting no longer stops the background thread that all copies of the
  plugin share, a plugin waits for its own tasks before it goes, and CLAP hosts hear of a new latency at the right moment. Drop the folder and the patch
  in `Cargo.toml` once a release has them.
- After changing audio code, build with `--features check-allocs` and run
  [pluginval](https://github.com/Tracktion/pluginval) on it: the plugin aborts if the audio thread
  allocates memory, which otherwise only shows as rare dropouts.
