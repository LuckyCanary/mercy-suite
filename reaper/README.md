# Reaper scripts

Copy the `.lua` files to `%APPDATA%\REAPER\Scripts` and load them once in the Actions list.

| Script | What it does |
| --- | --- |
| `Jam.lua` | A project with drums, bass and guitar, ready to record |
| `Choose Sound.lua` | A menu with every Mercy Suite sound for the selected track, and the effects in `Reaper Effects.lua` |
| `Drum Beats.lua` | Beats and song sections as ordinary items, from `Drum Beats Library.lua` |
| `Make Tab.lua` | Tab or MIDI from the selected recordings |
| `Play Along.lua` | Play along to a tab, with a score for practice, and keep recordings with a tab that matches them |
| `Balance Tracks.lua` | Sets Reaper's faders by role and loudness |
| `Master.lua` | Finishes the mix with Reaper's own effects on the master, at a chosen loudness |

- In `reaper-kb.ini` they have the flag 516, so that running one again starts a new instance
  without asking. `Drum Beats.lua`, `Play Along.lua` and `Balance Tracks.lua` rely on it.
- The sounds are FX chains in `%APPDATA%\REAPER\FXChains\Mercy Suite`. To make them again, set
  `MERCY_SOUNDS` to an empty folder, run the ignored test `export_sounds`, then
  `python make_sounds.py <that folder> <FXChains folder>`.
- `Reaper Effects.lua` lists Reaper's own effects with settings for guitar. A new one is one more entry
  there. The synthesizer follows ReaTune's MIDI output, which only its saved state can switch on.
- `Make Tab.lua` runs the plugin's `make_tab` in a process of its own through `rundll32`, with a
  request file described in `src/takes/service.rs`. To test it, set `tab_test` before `dofile`, which
  then returns its functions, and `tab_test_plugin` to another build.
- The drums need MT Power Drum Kit 2 and a track template named `MT Drums` with it.
- `Master.lua` finds its three effects by their names, "Mercy Master: ...". The limiter's gain is its
  ceiling minus its threshold, which can also be negative. It measures with Reaper's dry run render, which
  is offline: MT Power Drum Kit stays silent in it until its window was open for about 16 seconds. So
  it renders the tracks with instruments first and stops if one with items is silent.
- The dry run tells no true peak. The ceiling of -1.5 dB leaves room for it: a real mix stayed below -1 dB,
  but plain noise went up to 0.1 dB.

## Tests

    powershell -ExecutionPolicy Bypass -File reaper\test\run.ps1

- It starts a Reaper of its own with fresh settings, the dummy audio device and only Mercy Suite as a
  plugin, runs the tests in `test`, and prints what failed. Reaper, its windows and its helpers are on a
  desktop that is never shown; `-Show` brings them onto the screen. Everything it writes goes to
  `target\reaper-test`, also what belongs in the user's music and presets folders.
- `-Only Balance,Jam` runs some of the tests, `-Plugin <Mercy Suite.vst3>` takes another build than the
  installed one, and `-Seconds` sets the limit, after which it lists the windows that are open.
- `harness.lua` has what the tests share. Each test starts with an empty project; menus and message
  boxes are answered by the test. A new file has to be added to its list.
- Tests are coroutines, and Reaper gives those no samples from `GetAudioAccessorSamples`, so the
  harness calls it from outside. A plugin's saved state and formatted values follow a moment after a
  parameter is set, hence the short waits.
- Reaper's synthesizer stands in for the drum kit, so the kit itself isn't tested, nor are the windows
  of Drum Beats and Play Along. Without an input, a track records its own output (`I_RECMODE` 1).

## Play Along

1. Pick a song, a guitar part, bars and a speed, then "Set up". The bars go to the cursor, or after
   everything in the project if something is in the way, as a loop with a click, a guitar track and
   the song's other guitars as quiet MIDI. Your own part is there too, muted. A selected track with
   an audio input is used for the guitar; otherwise there is a new one.
2. "Record" and play. A free bar comes before each time round. Stop when some of it went well.
3. Each pass gets a score: how many of the tab's notes were hit, and how early or late. Click a bar to
   hear it. "Practice the worst bars" makes a loop of the weakest one to four, and "Speed up" makes
   the next recording faster once a pass is good enough.
4. "Check and keep as test clip" uses the best pass for each bar. Where it differs from the tab, say whether you played the tab or what was heard, or leave the bar out. Notes that hide in another
   note's overtones are answered with the tab already; change them if that is wrong.
5. "Keep as test clip" writes to `Music\Mercy Suite\Test Clips`: a WAV of the guitar before the
   track's effects, and a text with the strings from the lowest, then
   `seconds pitch string(0 = lowest) fret end` for each note as it was played. Bars next to each other
   from the same pass make one clip. Nothing is spliced, and bars with open questions are left out.

- `Play Along Library.lua` reads the tabs and compares; its `load` is the only place that knows the
  file format. `Mercy Listen.lua` runs the plugin, for `Make Tab.lua` too.
- A note counts as the tab's within 80 ms at full speed, after moving the whole pass by up to 200 ms.
- The score is kinder than the comparison: where the plugin missed a note, `M.judge` looks for its
  overtones in the sound. Notes it can't tell, such as octaves in power chords and low fast palm mutes,
  don't count, nor do bars that are mostly such notes. Extra notes don't count either. The limits come
  from rendered tabs, where the sound of the tab itself has to score close to 100%.
- Timing leaves out how late the whole pass is, which is mostly the sound card.
- Complete passes go to `Music\Mercy Suite\Practice history.txt`, one line each. It is beside the
  clips' folder, not in it, as every text in there belongs to a clip.
- Other bars or another speed go after everything else in the project, so recordings stay in time.
- What was set up is stored with the track. Answers last as long as the window is open.
- For tests, set `play_along_test = { data = ..., clips = ..., history = ... }` and `tab_test_plugin` before running
  it; `play_along_test.api` then has its functions. Set the project's `RECORD_PATH` as well, or
  recordings go to Reaper's default folder.
