# mavi

**M**ilkdrop **A**udio **VI**sualizer: MilkDrop presets for any music, drawn in your
terminal.

mavi listens to the sound your computer plays and renders MilkDrop-format presets
(`.milk`, and MilkDrop 3 `.milk2` double presets), including MilkDrop 2 presets with
pixel shaders, in your terminal: as real pixels where the terminal has the Kitty or
Sixel image protocol, and as color blocks in any other truecolor terminal. It runs on
the GPU through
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
mavi path/to/presets      # every .milk and .milk2 file in a folder, in a shuffled order
mavi --photosensitive     # start in the photosensitive mode
mavi presets --textures path/to/textures   # also read texture images from a folder
mavi --graphics blocks    # draw with color blocks, also where an image protocol works
```

At start, mavi asks the terminal which image protocol it has and takes the best one:

- Kitty (kitty, Ghostty, WezTerm): the terminal scales the image to the window.
- Sixel (Windows Terminal 1.22 and later, foot, xterm with Sixel, Konsole): up to 256
  colors, chosen again for each frame.
- Color blocks (`▀`): two pixels per character, in any truecolor terminal.

`--graphics kitty`, `--graphics sixel` or `--graphics blocks` chooses one yourself.

Presets that sample images by name (`sampler_clouds`, `sampler_rand00`) get them from
the `.jpg`, `.png` and `.tga` files in the preset folder and in every `--textures`
folder. Folders whose name starts with `_` are skipped, as packs keep broken presets
there.

| Key | Action |
|---|---|
| `n`, `→` | next preset |
| `p`, `←` | previous preset |
| `space` | hold the preset (no change every 30 seconds) |
| `/` | search the preset names: type a part of a name, `Enter` blends to the next match, `Esc` closes the search |
| `*` | mark the preset as a favourite, or remove the mark |
| `F` | all presets or the favourites only |
| `x` | hide the preset: it never plays again |
| `f` | photosensitive mode on or off |
| `q`, `Esc` | quit |

The favourite and the hidden presets are kept in `favourites.txt` and `hidden.txt`, in
the mavi folder in your config directory beside `settings.txt`. Each line is one preset:
its path below the preset folder, or `builtin:` and the name for a built-in preset. To
play a hidden preset again, remove its line.

mavi plays what your computer plays:

- Windows: a loopback of the default output device.
- Linux: the default output through PipeWire, or a monitor device through ALSA.
- macOS: the default input device. To capture the music, route it to a loopback
  device such as BlackHole and make that the default input.

Without a GPU, mavi plays the presets that need no shaders on the CPU.

## Where to find presets

mavi ships only tidewarp's few built-in presets, because almost no preset pack has a
licence that permits redistribution. Download a pack and point mavi at its folder:

- [Ryan Geiss's favorites](https://www.geisswerks.com/milkdrop/): the favorite presets
  of MilkDrop's author, about 1,300 of them, with the textures they need. Start here:
  extract the zip and run `mavi` on its folder.
- [Cream of the Crop](https://github.com/projectM-visualizer/presets-cream-of-the-crop):
  Jason Fletcher's selection of the best released MilkDrop presets, about 9,800 of them,
  sorted into folders by style.
- [projectM classic](https://github.com/projectM-visualizer/presets-projectm-classic)
  (about 4,200 presets), the
  [original MilkDrop pack](https://github.com/projectM-visualizer/presets-milkdrop-original)
  and [En D's presets](https://github.com/projectM-visualizer/presets-en-d).
- [The MilkDrop texture pack](https://github.com/projectM-visualizer/presets-milkdrop-texture-pack):
  textures that many presets sample. Give its folder with `--textures`; a texture that
  no folder has shows as a grey surface.

## Status

Early development. Planned next: MilkDrop 3 double presets (`.milk2`).

## License

Licensed under the [MIT license](LICENSE). Contributions are licensed the same way.

mavi is not affiliated with Nullsoft, Winamp or the authors of MilkDrop.
