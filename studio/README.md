# Mercy Studio

One button that records a guitar video: OBS for the picture, Reaper for the guitar.

- Build with `cargo build --release` in this folder and copy `mercy-studio.exe` to
  `%APPDATA%\Mercy Suite\Studio`. `Lesson Video.lua` in `reaper` opens it from there.
- OBS has to let it in once: Tools > WebSocket Server Settings > Enable WebSocket server. The port and
  password are read from OBS's own settings.
- It makes a scene collection of its own, "Mercy Studio", with the cameras and the guitar's sound of
  the collection that was open. After each recording the old collection, video size and audio tracks
  come back. `obs-before.json` remembers them if the program doesn't get that far; the next recording
  puts them back.
- Audio tracks in the video: 1 everything, 2 the guitar, 3 the voice.
- Beside each video goes a `.json` with the layout and where Reaper's recording starts, in its project
  and in the video. The latter is only as exact as the messages are fast, some hundredths of a second.
- After Stop the video goes into the Reaper project, on a silent track "Video", in time with the
  recording. `Tab on Video.lua` can put the tab over it.
- The live picture is asked from OBS ten times a second as a small bitmap, only while OBS is open.
- A recording also ends when Reaper stops by itself, or when it is stopped in OBS. OBS doesn't say then
  which file it wrote, so the newest video in its folder is taken.
- `Lesson Video.lua` and the program talk through two files. `wish.txt` has a number and a word:
  `record`, `takes` (take after take), `stop`, `video` with seconds and a path, `take` with a number,
  `save` with the seconds that the video goes on after the last note, `next` or `close`. `reaper.txt` has, a line each: the last number seen; `recording`,
  `stopped` or `saving`; the start in seconds; the project; what went wrong; how many takes there are
  and which is shown; the lesson's video that was saved last; the lesson's name, what is played in it,
  its number and its tempo, with tabs between them; a bitmap with stills of that video; a line about
  it; and a line for each thing that is wrong with it. To test the script, set
  `lesson_video_test = { folder = ... }`.
