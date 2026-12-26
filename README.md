# Mercy Suite

A free guitar rig, tab maker and lesson video studio for Windows and [Reaper](https://www.reaper.fm).

![The chain of effects, with an EQ open](docs/chain.png)

**[Download the latest version](https://github.com/LuckyCanary/mercy-suite/releases/latest)**, unzip
it and follow `INSTALL.txt`, which also explains every effect.

## What is in it

**Mercy Suite**, the plugin (VST3 and CLAP): a whole effects chain in one window.

- Gate, EQ, compressor, sustainer, wah, drive, amp, cabinet, pitch shifter and harmonies, autotune,
  vocoder, acoustic guitars, swell, chorus, flanger, phaser, rotary speaker, tremolo, delay, reverb,
  width and limiter, in any order and as often as you like, side by side too.
- Loads [Neural Amp Modeler](https://www.neuralampmodeler.com) captures and speaker impulse responses.
- LFOs, envelopes, macros and triggers move any knob. Everything can be automated from Reaper.
- Presets sorted by use, a comparison at equal loudness, a looper, a tuner, a timing check, and
  Catch, which saves what you just played even though nothing was recording.
- Turns what you play into tab for Guitar Pro.

**Mercy Notes**, a second plugin in the same file, moves and tunes single notes of a recorded part.

**Reaper scripts**

- *Make Tab* turns recordings of a guitar into tab or MIDI, anywhere on the neck you want it.
- *Play Along* plays your Guitar Pro files with you and scores you.
- *Lesson* makes guitar videos: the project from a section of a tab, the recording, the tab over
  the picture and the finished MP4.
- *Jam*, *Drum Beats*, *Choose Sound*, *Balance Tracks* and *Master* for the rest of a song.

**Mercy Studio** records OBS and Reaper together with one button, for those videos.

![A riff turned into tab](docs/tab.png)

## Good to know

- It needs 64-bit Windows. The plugin runs in any DAW with VST3 or CLAP, the scripts only in Reaper.
- The files aren't signed, so Windows may warn about them. `INSTALL.txt` tells what to do.
- Something is wrong or missing? [Open an issue](https://github.com/LuckyCanary/mercy-suite/issues).

## Build it yourself

`cargo build --release` makes the plugin, the same in `studio/` makes Mercy Studio.
[DEVELOPMENT.md](DEVELOPMENT.md) has the rest, and how it all works; [reaper/README.md](reaper/README.md)
is about the scripts.

## License

[GPL-3.0](LICENSE). The two networks that find notes come from others and have their own licences, in
[licenses](licenses). The guitar network isn't part of the source; it comes with the download, and
[its licence file](licenses/guitar-ear.txt) says what it was trained on.
