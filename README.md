# mavi

**M**ilkdrop **A**udio **VI**sualizer: MilkDrop presets for any music, drawn in your
terminal.

mavi listens to the sound your computer plays and renders MilkDrop-format (`.milk`)
presets, including MilkDrop 2 presets with pixel shaders, as color blocks in a
truecolor terminal. It runs on the GPU through
[tidewarp](https://github.com/LargeModGames/tidewarp).

> **Photosensitivity warning.** MilkDrop presets can contain flashing lights and fast
> patterns. mavi will offer a photosensitive mode that slows brightness changes down;
> it cannot promise that no image triggers a reaction.

## Status

Early development: mavi is not playable yet. The plan for the first version:

- capture of the system audio, so mavi reacts to any player;
- presets from a folder, with keys for the next and the previous preset;
- a photosensitive mode and a warning on first start;
- Windows, Linux and macOS.

## License

Licensed under the [MIT license](LICENSE). Contributions are licensed the same way.

mavi is not affiliated with Nullsoft, Winamp or the authors of MilkDrop.
