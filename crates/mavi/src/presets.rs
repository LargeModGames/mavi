//! The list of presets to play.

#![allow(dead_code)]

use std::path::{Path, PathBuf};

use tidewarp::presets::BuiltinPreset;

/// One preset in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// A preset that ships with tidewarp.
    Builtin(&'static BuiltinPreset),
    /// A `.milk` file.
    File(PathBuf),
}

impl Entry {
    /// The name for the status line.
    pub fn name(&self) -> String {
        todo!()
    }

    /// The preset text, or `None` when the file cannot be read.
    pub fn text(&self) -> Option<String> {
        todo!()
    }
}

/// The presets in play order, with the one playing now.
#[derive(Debug, Clone)]
pub struct Playlist {
    entries: Vec<Entry>,
    current: usize,
}

impl Playlist {
    /// The `.milk` files under `folder` (searched recursively) in a shuffled order set by
    /// `seed`, or tidewarp's built-in presets when there is no folder or it holds no
    /// presets. `gpu` adds the built-in shader presets.
    pub fn new(folder: Option<&Path>, gpu: bool, seed: u64) -> Playlist {
        let _ = (folder, gpu, seed);
        todo!()
    }

    /// The preset playing now.
    pub fn current(&self) -> &Entry {
        todo!()
    }

    /// Moves to the next preset, after the last back to the first.
    pub fn next(&mut self) {
        todo!()
    }

    /// Moves to the previous preset, before the first to the last.
    pub fn previous(&mut self) {
        todo!()
    }

    /// The number of presets.
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}
