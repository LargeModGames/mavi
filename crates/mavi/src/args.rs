//! The command line.

#![allow(dead_code)]

use std::path::PathBuf;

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
    /// A folder of `.milk` presets, searched recursively. Without one, mavi plays its
    /// built-in presets.
    pub folder: Option<PathBuf>,
    /// Start in the photosensitive mode.
    pub photosensitive: bool,
}

/// The `--help` text.
pub const HELP: &str = "";

/// Parses the arguments after the program name. An error is a message for the user.
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Parsed, String> {
    let _ = args.into_iter();
    todo!()
}
