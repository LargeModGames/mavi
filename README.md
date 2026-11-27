# mavi

**M**ilkdrop **A**udio **VI**sualizer: MilkDrop presets for any music, drawn in your
terminal.

mavi listens to the sound your computer plays and renders MilkDrop-format (`.milk`)
presets, including MilkDrop 2 presets with pixel shaders, as color blocks in a
truecolor terminal. It runs on the GPU through
[tidewarp](https://github.com/LargeModGames/tidewarp).

> **Photosensitivity warning.** MilkDrop presets may contain flashing lights and fast
> patterns. mavi shows a warning on first start and has a photosensitive mode (`f`, or
> `--photosensitive`) that slows down brightness changes and dims bright peaks. It
> lowers the risk, but it cannot promise that no image triggers a reaction.

## Install

```bash
cargo install --git https://github.com/LargeModGames/mavi
```

On Linux, the build needs the ALSA and PipeWire headers and clang, for example
`sudo apt install libasound2-dev libpipewire-0.3-dev clang` on Debian and Ubuntu.

## Use

```bash
mavi                      # tidewarp's built-in presets
mavi path/to/presets      # every .milk file in a folder, in a shuffled order
mavi --photosensitive     # start in the photosensitive mode
```

| Key | Action |
|---|---|
| `n`, `→` | next preset |
| `p`, `←` | previous preset |
| `space` | hold the preset (no change every 30 seconds) |
| `f` | photosensitive mode on or off |
| `q`, `Esc` | quit |

mavi plays what your computer plays:

- Windows: a loopback of the default output device.
- Linux: the default output through PipeWire, or a monitor device through ALSA.
- macOS: the default input device. To capture the music, route it to a loopback
  device such as BlackHole and make that the default input.

Without a GPU, mavi plays the presets that need no shaders on the CPU.

## Status

Early development. Planned next: favourite presets, MilkDrop 3 double presets
(`.milk2`), and full-resolution output in terminals with an image protocol.

## License

Licensed under the [MIT license](LICENSE). Contributions are licensed the same way.

mavi is not affiliated with Nullsoft, Winamp or the authors of MilkDrop.
