//! The list of presets to play.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use tidewarp::presets::{ALL, BuiltinPreset, SHADER};

/// One preset in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// A preset that ships with tidewarp.
    Builtin(&'static BuiltinPreset),
    /// A `.milk` or `.milk2` file.
    File(PathBuf),
}

static FALLBACK: Entry = Entry::Builtin(&ALL[0]);

/// Real presets are a few kilobytes; a larger preset file is not read.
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

    /// The line for this preset in the favourites and the hidden file: the path below
    /// `folder` with `/` between its parts, or `builtin:` and the name.
    fn key(&self, folder: Option<&Path>) -> String {
        match self {
            Entry::Builtin(preset) => format!("builtin:{}", preset.name),
            Entry::File(path) => {
                let relative = folder
                    .and_then(|folder| path.strip_prefix(folder).ok())
                    .unwrap_or(path);
                let parts: Vec<_> = relative
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy())
                    .collect();
                parts.join("/")
            }
        }
    }
}

/// The presets in play order, with the one playing now.
#[derive(Debug, Clone)]
pub struct Playlist {
    entries: Vec<Entry>,
    current: usize,
    folder: Option<PathBuf>,
    favourites: BTreeSet<String>,
    hidden: BTreeSet<String>,
    /// Every preset was hidden, so the hidden ones play.
    every_hidden: bool,
    favourites_only: bool,
}

impl Playlist {
    /// The `.milk` and `.milk2` files under `folder` (searched recursively) in a shuffled order set by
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
            folder: folder.map(Path::to_path_buf),
            favourites: BTreeSet::new(),
            hidden: BTreeSet::new(),
            every_hidden: false,
            favourites_only: false,
        }
    }

    /// Takes the favourite and the hidden presets by key; the hidden ones leave the list,
    /// unless that would leave it empty.
    pub fn with_marks(
        mut self,
        favourites: BTreeSet<String>,
        hidden: BTreeSet<String>,
    ) -> Playlist {
        let folder = self.folder.as_deref();
        self.every_hidden = self
            .entries
            .iter()
            .all(|entry| hidden.contains(&entry.key(folder)));
        if !self.every_hidden {
            self.entries
                .retain(|entry| !hidden.contains(&entry.key(folder)));
        }
        self.favourites = favourites;
        self.hidden = hidden;
        self
    }

    /// Whether every preset was hidden, so that the hidden ones play.
    pub fn every_hidden(&self) -> bool {
        self.every_hidden
    }

    /// The preset playing now.
    pub fn current(&self) -> &Entry {
        self.entries.get(self.current).unwrap_or(&FALLBACK)
    }

    /// The place of the current preset in the list.
    pub fn position(&self) -> usize {
        self.current
    }

    /// Goes back to a place that [`Playlist::position`] gave.
    pub fn set_position(&mut self, position: usize) {
        self.current = position;
    }

    /// Moves to the next preset, after the last back to the first. With only the
    /// favourites playing, the other presets are passed.
    pub fn next(&mut self) {
        self.seek(false, Playlist::shown);
    }

    /// Moves to the previous preset, before the first to the last.
    pub fn previous(&mut self) {
        self.seek(true, Playlist::shown);
    }

    /// Moves to the nearest other preset that `wanted` accepts, forward or `back` and
    /// around the ends; false when there is none.
    fn seek(&mut self, back: bool, wanted: impl Fn(&Playlist, usize) -> bool) -> bool {
        let found = self.nearest(back, wanted);
        if let Some(index) = found {
            self.current = index;
        }
        found.is_some()
    }

    /// The place that [`Playlist::seek`] moves to.
    fn nearest(&self, back: bool, wanted: impl Fn(&Playlist, usize) -> bool) -> Option<usize> {
        let len = self.len();
        (1..len)
            .map(|distance| (self.current + if back { len - distance } else { distance }) % len)
            .find(|&index| wanted(self, index))
    }

    /// Whether the preset at `index` plays in the current mode.
    fn shown(&self, index: usize) -> bool {
        !self.favourites_only || self.favourite_at(index)
    }

    fn favourite_at(&self, index: usize) -> bool {
        let key = self.entries[index].key(self.folder.as_deref());
        self.favourites.contains(&key)
    }

    fn has_favourites(&self) -> bool {
        (0..self.len()).any(|index| self.favourite_at(index))
    }

    fn key(&self) -> String {
        self.current().key(self.folder.as_deref())
    }

    /// Whether the preset playing now is a favourite.
    pub fn is_favourite(&self) -> bool {
        self.favourites.contains(&self.key())
    }

    /// Marks the preset playing now as a favourite, or removes the mark. Without a
    /// favourite left, all presets play again.
    pub fn toggle_favourite(&mut self) {
        let key = self.key();
        if !self.favourites.remove(&key) {
            self.favourites.insert(key);
        }
        self.favourites_only &= self.has_favourites();
    }

    /// Whether only the favourites play.
    pub fn favourites_only(&self) -> bool {
        self.favourites_only
    }

    /// The number of presets that play in the current mode.
    pub fn playing(&self) -> usize {
        (0..self.len()).filter(|&index| self.shown(index)).count()
    }

    /// Whether the preset at `index` plays in the current mode and has `query` in its
    /// name.
    fn matches(&self, index: usize, query: &str) -> bool {
        self.shown(index) && contains_ignoring_case(&self.entries[index].name(), query)
    }

    /// The number of presets that a search for `query` finds.
    pub fn count(&self, query: &str) -> usize {
        (0..self.len())
            .filter(|&index| self.matches(index, query))
            .count()
    }

    /// The name of the preset that [`Playlist::find`] moves to.
    pub fn next_match(&self, query: &str) -> Option<String> {
        self.nearest(false, |playlist, index| playlist.matches(index, query))
            .map(|index| self.entries[index].name())
    }

    /// Moves to the next preset after the current one that a search for `query` finds,
    /// after the last back to the first; false when there is no other one.
    pub fn find(&mut self, query: &str) -> bool {
        self.seek(false, |playlist, index| playlist.matches(index, query))
    }

    /// Like [`Playlist::find`], but passes the preset at `skipped` too.
    pub fn find_except(&mut self, query: &str, skipped: usize) -> bool {
        self.seek(false, |playlist, index| {
            index != skipped && playlist.matches(index, query)
        })
    }

    /// Switches between all presets and the favourites only, and moves to a favourite
    /// when the current preset is none; false when there is no favourite to play.
    pub fn toggle_favourites_only(&mut self) -> bool {
        if !self.favourites_only && !self.has_favourites() {
            return false;
        }
        self.favourites_only = !self.favourites_only;
        if !self.shown(self.current) {
            self.next();
        }
        true
    }

    /// Hides the preset playing now for good and moves to the next one; false for the
    /// last preset, which stays.
    pub fn hide(&mut self) -> bool {
        if self.len() < 2 {
            return false;
        }
        self.hidden.insert(self.key());
        self.entries.remove(self.current);
        self.current %= self.len();
        self.favourites_only &= self.has_favourites();
        if !self.shown(self.current) {
            self.next();
        }
        true
    }

    /// The keys of the favourite presets, for the favourites file.
    pub fn favourites(&self) -> &BTreeSet<String> {
        &self.favourites
    }

    /// The keys of the hidden presets, for the hidden file.
    pub fn hidden(&self) -> &BTreeSet<String> {
        &self.hidden
    }

    /// Whether only tidewarp's built-in presets play, as no preset file was found.
    pub fn builtin_only(&self) -> bool {
        self.entries
            .iter()
            .all(|entry| matches!(entry, Entry::Builtin(_)))
    }

    /// The number of presets.
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

/// Whether `name` has `query` in it, in any case. Every name has the empty query.
fn contains_ignoring_case(name: &str, query: &str) -> bool {
    name.to_lowercase().contains(&query.to_lowercase())
}

/// The shader presets first when `gpu`, so the first preset is the best one.
fn builtins(gpu: bool) -> Vec<Entry> {
    let shader: &'static [BuiltinPreset] = if gpu { SHADER } else { &[] };
    shader.iter().chain(ALL).map(Entry::Builtin).collect()
}

/// Every `.milk` and `.milk2` file under `folder`.
fn milk_files(folder: &Path) -> Vec<PathBuf> {
    files_under(folder, is_milk)
}

/// Every file under `folder` that `keep` accepts. Each directory is visited once, so
/// symlink loops end, and directories whose name starts with `_` are skipped, as preset
/// packs mark broken or unfinished presets that way.
fn files_under(folder: &Path, keep: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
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
        .is_some_and(|ext| ext.eq_ignore_ascii_case("milk") || ext.eq_ignore_ascii_case("milk2"))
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

    /// The presets `names` in that order, as files in one folder.
    fn listed(names: &[&str]) -> Playlist {
        let folder = PathBuf::from("presets");
        Playlist {
            entries: names
                .iter()
                .map(|name| Entry::File(folder.join(format!("{name}.milk"))))
                .collect(),
            folder: Some(folder),
            ..Playlist::new(None, false, 1)
        }
    }

    fn keys(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|key| key.to_string()).collect()
    }

    fn playing(playlist: &Playlist) -> String {
        playlist.current().name()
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
        let playlist = Playlist::new(Some(&scratch.0), false, 1);
        assert_eq!(playlist.len(), ALL.len());
        assert!(playlist.builtin_only());
    }

    #[test]
    fn a_folder_with_a_preset_is_not_builtin_only() {
        let scratch = Scratch::new("one");
        scratch.file("a.milk2", "");
        assert!(!Playlist::new(Some(&scratch.0), true, 1).builtin_only());
        assert!(Playlist::new(None, true, 1).builtin_only());
    }

    #[test]
    fn milk_files_are_found_in_subfolders_with_any_case() {
        let scratch = Scratch::new("found");
        scratch.file("a.milk", "");
        scratch.file("deep/er/B.MILK", "");
        scratch.file("deep/c.Milk", "");
        scratch.file("deep/d.milk2", "");
        scratch.file("deep/readme.txt", "");
        let mut found = names(&Playlist::new(Some(&scratch.0), true, 7));
        found.sort();
        assert_eq!(found, ["B", "a", "c", "d"]);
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
            ..Playlist::new(None, false, 1)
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

    #[test]
    fn a_key_is_the_path_below_the_folder_or_the_built_in_name() {
        let folder = Path::new("presets");
        let file = Entry::File(folder.join("deep").join("Wave Pool.milk"));
        assert_eq!(file.key(Some(folder)), "deep/Wave Pool.milk");
        assert_eq!(
            Entry::Builtin(&ALL[0]).key(Some(folder)),
            format!("builtin:{}", ALL[0].name)
        );
    }

    #[test]
    fn hidden_presets_leave_the_list_and_unknown_keys_are_kept() {
        let hidden = keys(&["b.milk", "other/x.milk"]);
        let playlist = listed(&["a", "b", "c"]).with_marks(keys(&[]), hidden.clone());
        assert_eq!(names(&playlist), ["a", "c"]);
        assert_eq!(playlist.hidden(), &hidden);
    }

    #[test]
    fn with_every_preset_hidden_the_whole_list_plays() {
        let mut playlist = listed(&["a", "b"]).with_marks(keys(&[]), keys(&["a.milk", "b.milk"]));
        assert!(playlist.every_hidden());
        assert!(
            !listed(&["a", "b"])
                .with_marks(keys(&[]), keys(&["a.milk"]))
                .every_hidden()
        );
        assert_eq!(names(&playlist), ["a", "b"]);
        assert_eq!(playing(&playlist), "a");
        playlist.next();
        assert_eq!(playing(&playlist), "b");
        playlist.previous();
        assert_eq!(playing(&playlist), "a");
    }

    #[test]
    fn a_hidden_file_in_a_real_folder_does_not_play() {
        let scratch = Scratch::new("hidden");
        scratch.file("a.milk", "");
        scratch.file("deep/b.milk", "");
        let playlist =
            Playlist::new(Some(&scratch.0), false, 1).with_marks(keys(&[]), keys(&["deep/b.milk"]));
        assert_eq!(names(&playlist), ["a"]);
    }

    #[test]
    fn a_favourite_is_marked_and_unmarked() {
        let mut playlist = listed(&["a", "b"]);
        playlist.toggle_favourite();
        assert!(playlist.is_favourite());
        assert_eq!(playlist.favourites(), &keys(&["a.milk"]));
        playlist.next();
        assert!(!playlist.is_favourite());
        playlist.previous();
        playlist.toggle_favourite();
        assert!(playlist.favourites().is_empty());
    }

    #[test]
    fn favourites_only_plays_the_favourites_around_the_ends() {
        let mut playlist =
            listed(&["a", "b", "c", "d"]).with_marks(keys(&["b.milk", "d.milk"]), keys(&[]));
        assert!(playlist.toggle_favourites_only());
        assert_eq!(playing(&playlist), "b");
        assert_eq!(playlist.playing(), 2);
        playlist.next();
        assert_eq!(playing(&playlist), "d");
        playlist.next();
        assert_eq!(playing(&playlist), "b");
        playlist.previous();
        assert_eq!(playing(&playlist), "d");
        assert!(playlist.toggle_favourites_only());
        playlist.next();
        assert_eq!(playing(&playlist), "a");
    }

    #[test]
    fn favourites_only_needs_a_favourite_in_the_list() {
        let mut playlist = listed(&["a", "b"]).with_marks(keys(&["elsewhere.milk"]), keys(&[]));
        assert!(!playlist.toggle_favourites_only());
        assert!(!playlist.favourites_only());
    }

    #[test]
    fn without_a_favourite_left_all_presets_play_again() {
        let mut playlist = listed(&["a", "b"]).with_marks(keys(&["a.milk"]), keys(&[]));
        playlist.toggle_favourites_only();
        playlist.toggle_favourite();
        assert!(!playlist.favourites_only());
        playlist.next();
        assert_eq!(playing(&playlist), "b");
    }

    #[test]
    fn hiding_moves_to_the_next_preset_and_the_last_one_stays() {
        let mut playlist = listed(&["a", "b", "c"]);
        playlist.previous();
        assert!(playlist.hide());
        assert_eq!(playing(&playlist), "a");
        assert!(playlist.hide());
        assert_eq!(playing(&playlist), "b");
        assert!(!playlist.hide());
        assert_eq!(names(&playlist), ["b"]);
        assert_eq!(playlist.hidden(), &keys(&["a.milk", "c.milk"]));
    }

    #[test]
    fn hiding_a_favourite_moves_to_the_next_favourite() {
        let mut playlist =
            listed(&["a", "b", "c", "d"]).with_marks(keys(&["a.milk", "d.milk"]), keys(&[]));
        playlist.toggle_favourites_only();
        assert!(playlist.hide());
        assert_eq!(playing(&playlist), "d");
        assert!(playlist.hide());
        assert!(!playlist.favourites_only());
        assert_eq!(playing(&playlist), "b");
    }

    #[test]
    fn a_search_finds_a_part_of_the_name_in_any_case() {
        assert!(contains_ignoring_case("Geiss - Cosmic Dust 2", "COSMIC d"));
        assert!(contains_ignoring_case("Geiss - Cosmic Dust 2", ""));
        assert!(!contains_ignoring_case("Geiss - Cosmic Dust 2", "dusty"));
        let playlist = listed(&["Geiss - Swirl", "Rovastar - Fractopia", "geiss - Bipolar"]);
        assert_eq!(playlist.count("GEISS"), 2);
        assert_eq!(playlist.count("fract"), 1);
        assert_eq!(playlist.count("zylot"), 0);
        assert_eq!(playlist.count(""), 3);
    }

    #[test]
    fn find_moves_to_the_next_match_after_the_current_preset_and_wraps() {
        let mut playlist = listed(&["swirl 1", "tide", "swirl 2", "ember", "swirl 3"]);
        playlist.next();
        assert_eq!(playlist.next_match("SWIRL").as_deref(), Some("swirl 2"));
        assert!(playlist.find("SWIRL"));
        assert_eq!(playing(&playlist), "swirl 2");
        assert!(playlist.find("SWIRL"));
        assert_eq!(playing(&playlist), "swirl 3");
        assert!(playlist.find("SWIRL"));
        assert_eq!(playing(&playlist), "swirl 1");
    }

    #[test]
    fn find_stays_when_no_other_preset_matches() {
        let mut playlist = listed(&["swirl", "tide", "ember"]);
        assert_eq!(playlist.next_match("swirl"), None);
        assert!(!playlist.find("swirl"));
        assert!(!playlist.find("lasers"));
        assert_eq!(playing(&playlist), "swirl");
    }

    #[test]
    fn a_search_in_the_favourites_passes_the_other_presets() {
        let mut playlist = listed(&["swirl 1", "swirl 2", "swirl 3"])
            .with_marks(keys(&["swirl 1.milk", "swirl 3.milk"]), keys(&[]));
        playlist.toggle_favourites_only();
        assert_eq!(playlist.count("swirl"), 2);
        assert!(playlist.find("swirl"));
        assert_eq!(playing(&playlist), "swirl 3");
    }
}
