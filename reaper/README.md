# Reaper scripts

Copy the `.lua` files to `%APPDATA%\REAPER\Scripts` and load them once in the Actions list.

| Script | What it does |
| --- | --- |
| `Jam.lua` | A project with drums, bass and guitar, ready to record |
| `Choose Sound.lua` | A menu with every Mercy Suite sound for the selected track, and the effects in `Reaper Effects.lua` |
| `Drum Beats.lua` | Beats and song sections as ordinary items, from `Drum Beats Library.lua` |
| `Make Tab.lua` | Tab or MIDI from the selected recordings |
| `Play Along.lua` | Play along to a tab, with a score for practice, and keep recordings with a tab that matches them |
| `Tab on Video.lua` | Puts the tab of a Guitar Pro file over a guitar video, in time with the playing |
| `Guitar Focus.lua` | Zooms a video in on the guitar and blurs what is around it |
| `Lesson.lua` | The four scripts below in one menu, in the order in which they are used |
| `New Lesson.lua` | A project for a short lesson from a section of a Guitar Pro file, ready to record |
| `Lesson Video.lua` | Opens Mercy Studio, and records in Reaper along with its video |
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
- `-Only "Lesson Video: saves"` runs a single test. To run several at once, give each its own `-Folder`
  and `-Processors`, a mask such as 3, 12 or 48.
- `harness.lua` has what the tests share. Each test starts with an empty project; menus and message
  boxes are answered by the test. A new file has to be added to its list.
- Tests are coroutines, and Reaper gives those no samples from `GetAudioAccessorSamples`, so the
  harness calls it from outside. A plugin's saved state and formatted values follow a moment after a
  parameter is set, hence the short waits.
- Reaper's synthesizer stands in for the drum kit, so the kit itself isn't tested, nor are the windows
  of Drum Beats and Play Along. Without an input, a track records its own output (`I_RECMODE` 1).
- `test\Lesson Material.lua` makes the Guitar Pro file and the video for the lesson scripts, and reads
  the picture of a render through a video processor (`look`). The test is Mercy Studio for
  `Lesson Video.lua`; the program itself, OBS and the menus' file dialogs aren't tested.
- `New Lesson.lua` and `Tab on Video.lua` need a plugin that has `read_tab`.

## Play Along

1. Pick a song, a part, bars and a speed, then "Set up". The bars go to the cursor, or after
   everything in the project if something is in the way, as a loop with a click, a guitar track and
   the song's other parts, bass included, as quiet MIDI. Drums are left out. Your own part is there too, muted. A selected track with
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

- "Add tabs" opens a Guitar Pro file (.gp, .gpx, .gp5, .gp4, .gp3), or adds the folder of a file you
  choose, with the folders in it. Files and folders can be dropped on the window as well, several at
  once. All of them stay in the list; "Add tabs" also takes them out.
- `Play Along Songs.lua` has the list. The plugin's `read_tab` (`src/guitar_pro`) reads a file when it
  is chosen, and what it found stays in `Data\Mercy Play Along` in Reaper's folder until the file
  changes. `VERSION` there has to go up when `read_tab` writes something else.
- Repeats and endings aren't played out: the bars are numbered as in the tab. Swing is played
  straight, and a gradual change of tempo comes as a step. Grace notes are shown small and played beside you, but not scored.
- `Play Along Library.lua` reads the tabs and compares; its `load` is the only place that knows the
  file formats. `Mercy Listen.lua` runs the plugin, for `Make Tab.lua` too.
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
- For tests, set `play_along_test = { places = { ... }, clips = ..., history = ... }` and `tab_test_plugin` before running
  it; `play_along_test.api` then has its functions. Set the project's `RECORD_PATH` as well, or
  recordings go to Reaper's default folder.

## Tab on Video

1. Drag the video into a project and run the script. Choose the Guitar Pro file, and its part under
   "Part".
2. "Find what I play" listens to the video, or to the selected items if there are any, such as the
   guitar's own recording, and puts the tab wherever it is played, slower and in any order too. For
   what it doesn't find, select the time in the ruler and choose "Put bars here".
3. Each piece of tab is an item on the track "Tab on video". Move, cut or delete it. "Look" changes all
   of them, and the knobs of one are in the video processor on its item, where they can be automated.
4. "Save as MP4" writes the video beside the original, or only the time selection if there is one.

- `Tab on Video Places.lua` finds the places: it lays two bars at a time over the notes that were
  heard, at 35% to 130% of the speed, and joins places that go on with each other.
- `Tab on Video Drawing.lua` writes the video processor's code, with the notes in it as text, so a
  project needs nothing else to show its tab.
- Saving uses Windows' encoder (` FMW` in Reaper's settings). An old `FFmpeg.dll` in Reaper's
  `Plugins` folder is found first by its FFmpeg format and can't write H.264.
- For tests, set `tab_on_video_test = { folder = ... }` and `tab_test_plugin` before running it;
  `tab_on_video_test.api` then has its functions, and messages go to `tab_on_video_test.said`.

## Guitar Focus

Select the video's item and run it. "Show the area" makes the sharp area bright while the knobs
"Middle", "Lean", "Length" and "Thickness" are set. "Zoom in on it" goes up to where the area fills the
picture. All of them can be automated, for a guitar that moves. Tabs from `Tab on Video.lua` are drawn
over it and stay sharp.

## New Lesson

1. Choose a Guitar Pro file. Its sections are the lessons; a name that comes again and again, such as
   "Arpeggios" in every key, becomes the second line of the title. Chords and other words over the tab
   are shown in the video. Sections and words are read from .gp and .gpx files only.
2. It makes `Lessons\<name>\<name>.rpp` in Reaper's project folder, with two bars of click before the
   first note and the last bar counted down in the picture. A lesson that is there already is opened
   again. The "Guide" plays the tab's notes straight to the speakers, never into the video.
3. Mercy Studio opens. It records the lesson from the start until it is over, once or take after take.
   Click a take to watch it without the guide and the click; the one that is left on is the one that
   is saved. The others wait on the muted track "Other takes", their videos are muted.
4. "Finish take N" writes `<name> lesson.mp4` beside the camera's video: up to the last note, or some
   seconds before or after it, faded out, at -14 LUFS. Then it checks the file for a cut-off guitar,
   loudness, silence, black pictures and black bars, and shows stills of it.
5. "Copy title" and "Copy description" give the texts under "Title and description" with the lesson
   filled in. "Next lesson" goes on with the next section of the tab, by itself if that is ticked and
   nothing was wrong.

- The zoom of the last video is kept for the next. Set it with "Guitar Focus".
- Words over the tab that are only a number, such as the degrees of a scale, are left out, as they
  look like frets.
- A lesson is saved with each video that is added, and before the next one is opened.
- The items of a take carry its number and the track they belong to (`P_EXT:mercy_take`, `mercy_home`).
- Reaper can let go of the files while another program is in front, and renders silence then.
  `Save Video.lua` brings them back first; anything else that renders has to do the same.
- `Check Video.lua` looks at the saved file in a project tab of its own, which it closes again. That
  takes some seconds for a tall video of half a minute.
- The size of the video and the zoom are in the project's `MercyLesson` settings, as scripts can't read
  the project's video size.
- For tests, set `new_lesson_test = {}` before running it; `new_lesson_test.api` then has its functions.
