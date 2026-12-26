# Reaper scripts

Copy the `.lua` files to `%APPDATA%\REAPER\Scripts` and load them once in the Actions list.

| Script | What it does |
| --- | --- |
| `Jam.lua` | A project with drums, bass and guitar, ready to record |
| `Choose Sound.lua` | A menu with every Mercy Suite sound for the selected track, and the effects in `Reaper Effects.lua` |
| `Drum Beats.lua` | Beats and song sections as ordinary items, from `Drum Beats Library.lua` |
| `Make Tab.lua` | Tab or MIDI from the selected recordings |
| `Play Along.lua` | Play along to a tab, and keep recordings with a tab that matches them |
| `Balance Tracks.lua` | Sets Reaper's faders by role and loudness |

- In `reaper-kb.ini` they have the flag 516, so that running one again starts a new instance
  without asking. `Drum Beats.lua`, `Play Along.lua` and `Balance Tracks.lua` rely on it.
- The sounds are FX chains in `%APPDATA%\REAPER\FXChains\Mercy Suite`. To make them again, set
  `MERCY_SOUNDS` to an empty folder, run the ignored test `export_sounds`, then
  `python make_sounds.py <that folder> <FXChains folder>`.
- `Reaper Effects.lua` lists Reaper's own effects with settings for guitar. A new one is one more entry
  there. The synthesizer follows ReaTune's MIDI output, which only its saved state can switch on.
- The drums need MT Power Drum Kit 2 and a track template named `MT Drums` with it.
- To test, run a second Reaper with `-newinst -cfgfile <folder>\reaper.ini` and
  `[audioconfig] mode=4`, its dummy audio device.

## Play Along

1. Pick a song, a guitar part, bars and a speed, then "Set up". The bars go to the cursor, or after
   everything in the project if something is in the way, as a loop with a click, a guitar track and
   the song's other guitars as quiet MIDI. Your own part is there too, muted. A selected track with
   an audio input is used for the guitar; otherwise there is a new one.
2. "Record" and play. A free bar comes before each time round. Stop when some of it went well.
3. Mercy Suite hears each pass, and the best one is used for each bar. Where it differs from the tab,
   say whether you played the tab or what was heard, or leave the bar out. Notes that hide in another
   note's overtones are answered with the tab already; change them if that is wrong.
4. "Keep as test clip" writes to `Music\Mercy Suite\Test Clips`: a WAV of the guitar before the
   track's effects, and a text with the strings from the lowest, then
   `seconds pitch string(0 = lowest) fret end` for each note as it was played. Bars next to each other
   from the same pass make one clip. Nothing is spliced, and bars with open questions are left out.

- `Play Along Library.lua` reads the tabs and compares; its `load` is the only place that knows the
  file format. `Mercy Listen.lua` runs the plugin, for `Make Tab.lua` too.
- A note counts as the tab's within 80 ms at full speed, after moving the whole pass by up to 200 ms.
- What was set up is stored with the track. Answers last as long as the window is open.
- For tests, set `play_along_test = { data = ..., clips = ... }` and `tab_test_plugin` before running
  it; `play_along_test.api` then has its functions. Set the project's `RECORD_PATH` as well, or
  recordings go to Reaper's default folder.
