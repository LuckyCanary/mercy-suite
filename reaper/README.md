# Reaper scripts

Copy the `.lua` files to `%APPDATA%\REAPER\Scripts` and load them once in the Actions list.

| Script | What it does |
| --- | --- |
| `Jam.lua` | A project with drums, bass and guitar, ready to record |
| `Choose Sound.lua` | A menu with every Mercy Suite sound for the selected track, and the effects in `Reaper Effects.lua` |
| `Drum Beats.lua` | Beats and song sections as ordinary items, from `Drum Beats Library.lua` |
| `Balance Tracks.lua` | Sets Reaper's faders by role and loudness |

- In `reaper-kb.ini` they have the flag 516, so that running one again starts a new instance
  without asking. `Drum Beats.lua` and `Balance Tracks.lua` rely on it.
- The sounds are FX chains in `%APPDATA%\REAPER\FXChains\Mercy Suite`. To make them again, set
  `MERCY_SOUNDS` to an empty folder, run the ignored test `export_sounds`, then
  `python make_sounds.py <that folder> <FXChains folder>`.
- `Reaper Effects.lua` lists Reaper's own effects with settings for guitar. A new one is one more entry
  there. The synthesizer follows ReaTune's MIDI output, which only its saved state can switch on.
- The drums need MT Power Drum Kit 2 and a track template named `MT Drums` with it.
- To test, run a second Reaper with `-newinst -cfgfile <folder>\reaper.ini` and
  `[audioconfig] mode=4`, its dummy audio device.
