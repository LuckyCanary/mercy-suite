# Eightfold

A VST3 (and CLAP) multi-effect: filter, EQ, compressor, saturation, chorus, delay, reverb and
limiter, always in that order.

- Test: `cargo test`. The tests measure the sound and run the window without a display.
- Build for Windows from Linux: `cargo xwin build --release --target x86_64-pc-windows-msvc`
  (on Windows itself, `cargo build --release`). Then copy `eightfold.dll` from
  `target/x86_64-pc-windows-msvc/release` (`target/release` on Windows) to
  `Eightfold.vst3/Contents/x86_64-win/Eightfold.vst3`. Hosts only find the plugin under exactly
  those names.
- Before sharing a build, prefix that command with
  `RUSTFLAGS="-C target-feature=+crt-static --remap-path-prefix=$HOME=."`, or the plugin file
  contains your user name in its build paths. The first flag repeats `.cargo/config.toml`, which
  `RUSTFLAGS` replaces.
- After changing audio code, build with `--features check-allocs` and run
  [pluginval](https://github.com/Tracktion/pluginval) on it: the plugin aborts if the audio thread
  allocates memory, which otherwise only shows as rare dropouts.
