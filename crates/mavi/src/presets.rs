//! The list of presets to play.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use tidewarp::presets::{ALL, BuiltinPreset, SHADER};

/// One preset in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// A preset that ships with tidewarp.
    Builtin(&'static BuiltinPreset),
    /// A `.milk` file.
    File(PathBuf),
}

static FALLBACK: Entry = Entry::Builtin(&ALL[0]);

/// Real presets are a few kilobytes; a larger `.milk` file is not read.
const MAX_PRESET_BYTES: u64 = 1 << 20;

impl Entry {
    /// The name for the status line.
    pub fn name(&self) -> String {
        match self {
            Entry::Builtin(preset) => preset.name.to_string(),
            Entry::File(path) => path
                .file_stem()
                .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned()),
        }
    }

    /// The preset text, or `None` when the file cannot be read or is larger than
    /// [`MAX_PRESET_BYTES`].
    pub fn text(&self) -> Option<String> {
        match self {
            Entry::Builtin(preset) => Some(preset.text.to_string()),
            Entry::File(path) => {
                let size = std::fs::metadata(path).ok()?.len();
                if size > MAX_PRESET_BYTES {
                    return None;
                }
                let bytes = std::fs::read(path).ok()?;
                Some(String::from_utf8_lossy(&bytes).into_owned())
            }
        }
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
        let mut files = folder.map(milk_files).unwrap_or_default();
        let entries = if files.is_empty() {
            builtins(gpu)
        } else {
            files.sort();
            shuffle(&mut files, seed);
            files.into_iter().map(Entry::File).collect()
        };
        Playlist {
            entries,
            current: 0,
        }
    }

    /// The preset playing now.
    pub fn current(&self) -> &Entry {
        self.entries.get(self.current).unwrap_or(&FALLBACK)
    }

    /// Moves to the next preset, after the last back to the first.
    pub fn next(&mut self) {
        self.current = (self.current + 1).checked_rem(self.len()).unwrap_or(0);
    }

    /// Moves to the previous preset, before the first to the last.
    pub fn previous(&mut self) {
        self.current = self
            .current
            .checked_sub(1)
            .unwrap_or_else(|| self.len().saturating_sub(1));
    }

    /// The number of presets.
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

/// The shader presets first when `gpu`, so the first preset is the best one.
fn builtins(gpu: bool) -> Vec<Entry> {
    let shader: &'static [BuiltinPreset] = if gpu { SHADER } else { &[] };
    shader.iter().chain(ALL).map(Entry::Builtin).collect()
}

/// Every `.milk` file under `folder`.
fn milk_files(folder: &Path) -> Vec<PathBuf> {
    files_under(folder, is_milk)
}

/// Every file under `folder` that `keep` accepts. Each directory is visited once, so
/// symlink loops end, and directories whose name starts with `_` are skipped, as preset
/// packs mark broken or unfinished presets that way.
pub fn files_under(folder: &Path, keep: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut visited = HashSet::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(real) = dir.canonicalize() else {
            continue;
        };
        if !visited.insert(real) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if !entry.file_name().to_string_lossy().starts_with('_') {
                    pending.push(path);
                }
            } else if keep(&path) {
                files.push(path);
            }
        }
    }
    files
}

fn is_milk(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("milk"))
}

/// Fisher-Yates with a splitmix64 stream.
fn shuffle<T>(items: &mut [T], seed: u64) {
    let mut state = seed;
    for i in (1..items.len()).rev() {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        items.swap(i, (z % (i as u64 + 1)) as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir = std::env::temp_dir().join(format!(
                "mavi-presets-{name}-{}-{nanos}",
                std::process::id()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }

        fn file(&self, relative: &str, text: &str) -> PathBuf {
            let path = self.0.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            path
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn names(playlist: &Playlist) -> Vec<String> {
        playlist.entries.iter().map(Entry::name).collect()
    }

    #[test]
    fn no_folder_plays_the_built_ins_in_their_order() {
        let playlist = Playlist::new(None, false, 1);
        let expected: Vec<String> = ALL.iter().map(|p| p.name.to_string()).collect();
        assert_eq!(names(&playlist), expected);
    }

    #[test]
    fn the_gpu_puts_the_shader_presets_first() {
        let playlist = Playlist::new(None, true, 1);
        assert_eq!(playlist.len(), SHADER.len() + ALL.len());
        assert_eq!(playlist.current(), &Entry::Builtin(&SHADER[0]));
        assert_eq!(playlist.entries[SHADER.len()], Entry::Builtin(&ALL[0]));
    }

    #[test]
    fn a_missing_folder_falls_back_to_the_built_ins() {
        let missing = std::env::temp_dir().join("mavi-no-such-folder-7f3a");
        assert_eq!(Playlist::new(Some(&missing), false, 1).len(), ALL.len());
    }

    #[test]
    fn a_folder_without_presets_falls_back_to_the_built_ins() {
        let scratch = Scratch::new("empty");
        scratch.file("notes.txt", "not a preset");
        assert_eq!(Playlist::new(Some(&scratch.0), false, 1).len(), ALL.len());
    }

    #[test]
    fn milk_files_are_found_in_subfolders_with_any_case() {
        let scratch = Scratch::new("found");
        scratch.file("a.milk", "");
        scratch.file("deep/er/B.MILK", "");
        scratch.file("deep/c.Milk", "");
        scratch.file("deep/readme.txt", "");
        let mut found = names(&Playlist::new(Some(&scratch.0), true, 7));
        found.sort();
        assert_eq!(found, ["B", "a", "c"]);
    }

    #[test]
    fn the_same_seed_gives_the_same_order_and_seeds_differ() {
        let scratch = Scratch::new("seed");
        for i in 0..20 {
            scratch.file(&format!("p{i:02}.milk"), "");
        }
        let order = |seed| names(&Playlist::new(Some(&scratch.0), false, seed));
        assert_eq!(order(42), order(42));
        assert_ne!(order(42), order(43));
        let mut sorted = order(42);
        sorted.sort();
        assert_eq!(
            sorted,
            (0..20).map(|i| format!("p{i:02}")).collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_file_entry_reads_its_text_lossily_and_names_its_stem() {
        let scratch = Scratch::new("text");
        let path = scratch.0.join("Wave Pool.milk");
        std::fs::write(&path, b"zoom=1.0\xff").unwrap();
        let entry = Entry::File(path);
        assert_eq!(entry.name(), "Wave Pool");
        assert_eq!(entry.text().unwrap(), "zoom=1.0\u{fffd}");
    }

    #[test]
    fn an_unreadable_file_has_no_text() {
        let entry = Entry::File(std::env::temp_dir().join("mavi-no-such-preset-7f3a.milk"));
        assert_eq!(entry.text(), None);
    }

    #[test]
    fn a_file_larger_than_a_preset_can_be_has_no_text() {
        let scratch = Scratch::new("large");
        let big = "x".repeat(MAX_PRESET_BYTES as usize + 1);
        let entry = Entry::File(scratch.file("big.milk", &big));
        assert_eq!(entry.text(), None);
    }

    #[test]
    fn a_built_in_entry_has_its_name_and_text() {
        let entry = Entry::Builtin(&ALL[0]);
        assert_eq!(entry.name(), ALL[0].name);
        assert_eq!(entry.text().as_deref(), Some(ALL[0].text));
    }

    #[test]
    fn next_and_previous_wrap_around() {
        let mut playlist = Playlist::new(None, false, 1);
        playlist.previous();
        assert_eq!(playlist.current(), &Entry::Builtin(&ALL[ALL.len() - 1]));
        playlist.next();
        assert_eq!(playlist.current(), &Entry::Builtin(&ALL[0]));
        playlist.next();
        assert_eq!(playlist.current(), &Entry::Builtin(&ALL[1]));
    }

    #[test]
    fn an_empty_playlist_still_has_a_current_preset() {
        let mut playlist = Playlist {
            entries: Vec::new(),
            current: 0,
        };
        playlist.next();
        playlist.previous();
        assert_eq!(playlist.current(), &Entry::Builtin(&ALL[0]));
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_loop_is_searched_once() {
        let scratch = Scratch::new("loop");
        scratch.file("inner/x.milk", "");
        std::os::unix::fs::symlink(&scratch.0, scratch.0.join("inner/back")).unwrap();
        assert_eq!(names(&Playlist::new(Some(&scratch.0), false, 1)), ["x"]);
    }
}
