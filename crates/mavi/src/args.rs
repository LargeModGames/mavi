//! The command line.

use std::path::{Path, PathBuf};

use crate::graphics::Graphics;

/// What the user asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    /// Play presets.
    Run(Args),
    /// Print [`HELP`] and exit.
    Help,
    /// Print the version and exit.
    Version,
}

/// Settings for a run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Args {
    /// A folder of `.milk` and `.milk2` presets, searched recursively. Without one, mavi plays its
    /// built-in presets.
    pub folder: Option<PathBuf>,
    /// Start in the photosensitive mode.
    pub photosensitive: bool,
    /// More folders with the images that presets sample, besides the preset folder.
    pub textures: Vec<PathBuf>,
    /// The image protocol; without one, mavi asks the terminal.
    pub graphics: Option<Graphics>,
    /// The cell size in screen pixels, for a terminal that reports another one.
    pub cell: Option<(u32, u32)>,
}

/// The `--help` text.
pub const HELP: &str = "\
usage: mavi [--photosensitive] [--textures FOLDER]... [--graphics KIND] [--cell WxH]
            [preset folder]

mavi plays MilkDrop presets to the music on your computer, in the terminal.

Without a preset folder, mavi plays the presets in ~/.config/mavi/presets (below
XDG_CONFIG_HOME when that is set), and its built-in presets when that folder
has none. A folder is searched for .milk
and .milk2 files, also in its subfolders; folders whose name starts with _ are
skipped. The images that presets sample (.jpg, .png, .tga) are found
in the preset folder and in every --textures folder.

options:
  --photosensitive   start in the photosensitive mode
  --textures FOLDER  also read texture images from this folder
  --graphics KIND    draw with kitty, sixel or blocks; by default mavi asks the
                     terminal and takes the best one it supports
  --cell WxH         the size of a character cell in screen pixels, for example
                     9x19; give it when circles show as ovals. Windows Terminal
                     reports 10x20 for every font. The cell key in settings.txt
                     (cell=9x19) does the same for every run
  -h, --help         print this help
  -V, --version      print the version

keys:
  n, Right           next preset
  p, Left            previous preset
  space              hold the preset
  /                  search the preset names: Enter goes to the next match,
                     Esc closes the search
  *                  mark the preset as a favourite, or remove the mark
  F                  all presets or the favourites only
  x                  hide the preset: it never plays again
  f                  photosensitive mode on or off
  q, Esc             quit

The settings file is settings.txt in ~/.config/mavi (or in the mavi folder of
XDG_CONFIG_HOME). The favourite and the hidden presets are in favourites.txt
and hidden.txt in the same folder, one preset per line.

MilkDrop presets may contain flashing lights, fast motion and patterns. The
photosensitive mode lowers the risk of a seizure, but it does not remove it.
";

/// Parses the arguments after the program name. An error is a message for the user.
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Parsed, String> {
    let mut run = Args::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Parsed::Help),
            "-V" | "--version" => return Ok(Parsed::Version),
            "--photosensitive" => run.photosensitive = true,
            "--textures" => {
                let folder = args.next().ok_or("--textures needs a folder")?;
                if !Path::new(&folder).is_dir() {
                    return Err(format!("no such folder: {folder}"));
                }
                run.textures.push(PathBuf::from(folder));
            }
            "--graphics" => {
                let kind = args
                    .next()
                    .ok_or("--graphics needs kitty, sixel or blocks")?;
                run.graphics = Some(kind.parse()?);
            }
            "--cell" => {
                let size = args.next().ok_or("--cell needs a size, for example 9x19")?;
                let cell = crate::graphics::parse_cell(&size);
                run.cell = Some(cell.ok_or_else(|| {
                    format!("--cell takes a size in pixels, for example 9x19, not: {size}")
                })?);
            }
            option if option.starts_with('-') => return Err(format!("unknown option: {arg}")),
            _ if run.folder.is_some() => {
                return Err(format!("only one preset folder, but also got: {arg}"));
            }
            _ => {
                let folder = PathBuf::from(&arg);
                if !folder.is_dir() {
                    return Err(format!("no such folder: {arg}"));
                }
                run.folder = Some(folder);
            }
        }
    }
    Ok(Parsed::Run(run))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_strs(args: &[&str]) -> Result<Parsed, String> {
        parse(args.iter().map(|arg| arg.to_string()))
    }

    fn existing_folder() -> String {
        std::env::temp_dir().to_string_lossy().into_owned()
    }

    #[test]
    fn no_arguments_play_the_built_in_presets() {
        assert_eq!(parse_strs(&[]), Ok(Parsed::Run(Args::default())));
    }

    #[test]
    fn a_folder_and_the_photosensitive_flag_are_kept() {
        let folder = existing_folder();
        assert_eq!(
            parse_strs(&["--photosensitive", &folder]),
            Ok(Parsed::Run(Args {
                folder: Some(PathBuf::from(&folder)),
                photosensitive: true,
                textures: Vec::new(),
                graphics: None,
                cell: None,
            }))
        );
    }

    #[test]
    fn cell_takes_a_width_and_a_height_in_pixels() {
        let Ok(Parsed::Run(args)) = parse_strs(&["--cell", "9x19"]) else {
            panic!("not a run");
        };
        assert_eq!(args.cell, Some((9, 19)));
        let error = parse_strs(&["--cell", "9"]).unwrap_err();
        assert!(error.contains("not: 9"), "{error}");
        assert!(parse_strs(&["--cell"]).is_err());
    }

    #[test]
    fn texture_folders_are_collected_and_need_a_folder() {
        let folder = existing_folder();
        let Ok(Parsed::Run(args)) = parse_strs(&["--textures", &folder, "--textures", &folder])
        else {
            panic!("not a run");
        };
        assert_eq!(args.textures.len(), 2);
        assert_eq!(
            parse_strs(&["--textures"]),
            Err("--textures needs a folder".to_string())
        );
    }

    #[test]
    fn graphics_takes_a_known_kind() {
        let Ok(Parsed::Run(args)) = parse_strs(&["--graphics", "sixel"]) else {
            panic!("not a run");
        };
        assert_eq!(args.graphics, Some(Graphics::Sixel));
        assert!(parse_strs(&["--graphics", "png"]).is_err());
        assert!(parse_strs(&["--graphics"]).is_err());
    }

    #[test]
    fn help_and_version_have_short_and_long_forms() {
        assert_eq!(parse_strs(&["-h"]), Ok(Parsed::Help));
        assert_eq!(parse_strs(&["--help"]), Ok(Parsed::Help));
        assert_eq!(parse_strs(&["-V"]), Ok(Parsed::Version));
        assert_eq!(parse_strs(&["--version"]), Ok(Parsed::Version));
    }

    #[test]
    fn an_unknown_option_is_an_error_that_names_it() {
        let error = parse_strs(&["--loud"]).unwrap_err();
        assert!(error.contains("--loud"), "{error}");
    }

    #[test]
    fn a_second_folder_is_an_error_that_names_it() {
        let folder = existing_folder();
        let error = parse_strs(&[&folder, &folder]).unwrap_err();
        assert!(error.contains(&folder), "{error}");
    }

    #[test]
    fn a_missing_folder_is_an_error() {
        let missing = std::env::temp_dir()
            .join("mavi-no-such-folder-7f3a")
            .to_string_lossy()
            .into_owned();
        assert_eq!(
            parse_strs(&[&missing]),
            Err(format!("no such folder: {missing}"))
        );
    }

    #[test]
    fn the_help_lists_the_keys_and_the_settings_place() {
        for text in [
            "--photosensitive",
            "--cell",
            "--help",
            "--version",
            "space",
            "search the preset names",
            "favourites only",
            "hidden.txt",
            "Esc",
            "~/.config/mavi/presets",
        ] {
            assert!(HELP.contains(text), "{text}");
        }
    }

    #[test]
    fn the_help_says_may_and_never_safe() {
        assert!(HELP.contains("may contain flashing lights"));
        assert!(!HELP.to_lowercase().contains("safe"));
    }
}
