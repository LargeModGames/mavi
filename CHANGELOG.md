# Changelog

All notable changes to this project are documented in this file. The format is based
on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- The player: MilkDrop presets from a folder (searched recursively, shuffled) or
  tidewarp's built-in presets, drawn as truecolor half blocks that redraw only the
  cells that change, with a status line.
- System audio capture: WASAPI loopback on Windows, the default output through
  PipeWire (or an ALSA monitor) on Linux, and the default input on macOS.
- Keys for the next and the previous preset, hold, the photosensitive mode and quit;
  a new preset blends in every 30 seconds.
- A photosensitivity warning on first start and a photosensitive mode, remembered in
  a settings file in the config folder.
- On the GPU through tidewarp, with a fall back to the CPU when no GPU opens or the
  GPU fails.
- Disk textures: presets that sample images by name get them from the preset folder and
  from `--textures` folders (`.jpg`, `.png`, `.tga`). Folders whose name starts with `_`
  are skipped.
- The audio capture opens again when it fails or the default output changes.
- Real pixels through the Kitty and Sixel image protocols. mavi asks the terminal at
  start and takes the best protocol; `--graphics kitty|sixel|blocks` chooses one.
- Preset search: `/` opens a search line on the status row. It shows how many preset
  names have the text and which preset is next; `Enter` blends to it.
- Favourite presets: `*` marks the current preset and `F` plays the favourites only.
  `x` hides a preset, so that it never plays again. Both lists are text files in the
  config folder.
- The status line shows how many lines of the preset's code tidewarp skipped because
  they do not compile, for example `[3 lines skipped]` after the preset name.

### Changed

- The status line keeps the keys visible. A long preset name first takes the room of
  the key descriptions, and is cut after that.
- tidewarp 0.3.1: a GPU that stops answering makes mavi fall back to the CPU instead of
  hanging, and more presets look as in MilkDrop (shapes, motion vectors, `rand`, decay).
