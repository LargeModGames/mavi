# Changelog

All notable changes to this project are documented in this file. The format is based
on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.3] - 2026-12-01

### Changed

- mavi uses tidewarp 0.4.3 with wgslift 0.2. Shader presets that use shifts,
  `0xFFFFFFFF`, `?:` on vectors, named constants in array sizes, `case` blocks in
  braces, sampler arrays, `refract`, `faceforward`, `ldexp`, `frexp`, `rcp` or `mad` now
  translate. The presets of the Cream of the Crop pack look the same as before.

## [0.2.2] - 2026-12-01

### Changed

- In a Kitty terminal, mavi renders up to 400,000 pixels instead of 100,000 (tidewarp
  0.4.2), so a large window is about twice as sharp in each direction.
- When the Kitty terminal runs on the same machine, the frames go to it as temporary
  files in `/dev/shm` instead of base64 text through the terminal stream, so 60 frames
  per second hold at the larger size. Over ssh, mavi sends them through the stream as
  before.

## [0.2.1] - 2026-11-30

### Fixed

- kitty on Linux showed color blocks instead of Kitty images. kitty ends its device
  attributes reply with an empty parameter (`ESC[?62;52;c`), which mavi did not
  accept, so it waited out the query and took the terminal for one without graphics.
- When the terminal does not answer the cell size query, as kitty does after the Kitty
  query, mavi takes the cell size from the window size, so the picture has the right
  shape from the start.

## [0.2.0] - 2026-11-30

### Added

- `--cell WxH` and the `cell=9x19` line in `settings.txt` give the real cell size in
  screen pixels. With it, circles show round in Windows Terminal, which reports 10x20
  for every font.

### Fixed

- On Windows, the audio capture no longer opens again every 2 seconds after a buffer
  overrun, and the check of the default output runs on its own thread, so the picture
  no longer stops for a moment every 2 seconds.
- Frames keep the 60 Hz beat of the engine, so fewer frames run two steps of motion.
- Each start gets a new random seed, so presets that use `rand()` or random textures
  look different on each run.

## [0.1.1] - 2026-11-29

### Added

- A plain `mavi` plays the presets in `~/.config/mavi/presets`, a folder mavi creates at
  its first start. Without presets there, the built-in ones play as before.

### Changed

- mavi keeps its files in `~/.config/mavi` on every system, or in the `mavi` folder of
  `XDG_CONFIG_HOME` when that is an absolute path. The settings, the favourites and the
  hidden list of 0.1.0 are copied there from the system's config directory when the
  folder does not have them.

## [0.1.0] - 2026-11-29

The first release.

### Added

- The player: MilkDrop presets from a folder (searched recursively, shuffled) or
  tidewarp's built-in presets, drawn as truecolor half blocks that redraw only the
  cells that change, with a status line.
- MilkDrop 3 `.milk2` double presets play beside the `.milk` presets.
- System audio capture: WASAPI loopback on Windows, the default output through
  PipeWire (or an ALSA monitor) on Linux, and the default input on macOS.
- Keys for the next and the previous preset, hold, the photosensitive mode and quit;
  a new preset blends in every 30 seconds.
- A photosensitivity warning on first start and a photosensitive mode, remembered in
  a settings file in the config folder.
- On the GPU through tidewarp 0.4.0, with a fall back to the CPU when no GPU opens, the
  GPU fails or the GPU stops answering.
- Disk textures: presets that sample images by name get them from the preset folder and
  from `--textures` folders (`.jpg`, `.jpeg`, `.jfif`, `.png`, `.tga`). Folders whose
  name starts with `_` are skipped.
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
- The status line keeps the keys visible. A long preset name first takes the room of
  the key descriptions, and is cut after that.
- When only the built-in presets play, the status line says how to play a folder of
  `.milk` and `.milk2` files.
- Release archives for Linux (x86_64), Windows (x86_64) and macOS (Apple Silicon and
  Intel), with a `SHA256SUMS` file.
