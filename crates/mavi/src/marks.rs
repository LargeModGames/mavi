//! The favourite and the hidden presets: one text file each beside the settings, with
//! one preset key per line.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

/// The file with the favourite presets.
pub const FAVOURITES: &str = "favourites.txt";
/// The file with the presets that never play.
pub const HIDDEN: &str = "hidden.txt";

/// The lists in mavi's config folder, and the ones that could not be read.
#[derive(Debug, Default)]
pub struct Store {
    dir: Option<PathBuf>,
    unread: BTreeSet<&'static str>,
}

impl Store {
    /// The lists in mavi's config folder.
    pub fn new() -> Store {
        Store {
            dir: crate::settings::folder(),
            unread: BTreeSet::new(),
        }
    }

    /// Reads a list; empty when it is missing, and empty and never saved when it cannot
    /// be read.
    pub fn load(&mut self, name: &'static str) -> BTreeSet<String> {
        let Some(dir) = &self.dir else {
            return BTreeSet::new();
        };
        load_from(&dir.join(name)).unwrap_or_else(|_| {
            self.unread.insert(name);
            BTreeSet::new()
        })
    }

    /// Writes a whole list, creating the folder; refused for a list that could not be
    /// read, so that its file is not overwritten.
    pub fn save(&self, name: &str, keys: &BTreeSet<String>) -> io::Result<()> {
        if self.unread.contains(name) {
            return Err(io::Error::other(format!("{name} could not be read")));
        }
        let dir = self
            .dir
            .as_ref()
            .ok_or_else(|| io::Error::other("no config directory"))?;
        save_to(keys, &dir.join(name))
    }
}

fn load_from(path: &Path) -> io::Result<BTreeSet<String>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(parse(&decode(&bytes))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(BTreeSet::new()),
        Err(e) => Err(e),
    }
}

/// UTF-16 with its byte order mark, as Notepad can save it, or else UTF-8 with the
/// bytes that are not UTF-8 replaced.
fn decode(bytes: &[u8]) -> String {
    match bytes {
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let units = bytes.as_chunks::<2>().0.iter().map(|&pair| unit(pair));
    char::decode_utf16(units)
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

fn save_to(keys: &BTreeSet<String>, path: &Path) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, format(keys))
}

fn parse(text: &str) -> BTreeSet<String> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(str::to_string)
        .collect()
}

fn format(keys: &BTreeSet<String>) -> String {
    keys.iter().map(|key| format!("{key}\n")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn keys(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|key| key.to_string()).collect()
    }

    #[test]
    fn each_line_is_a_key_and_blank_lines_are_skipped() {
        let text = "deep/Wave Pool.milk\r\n\n   \nbuiltin:Dancer\n";
        assert_eq!(
            parse(text),
            keys(&["builtin:Dancer", "deep/Wave Pool.milk"])
        );
    }

    #[test]
    fn a_byte_order_mark_from_an_editor_is_ignored() {
        assert_eq!(parse("\u{feff}a.milk\n"), keys(&["a.milk"]));
    }

    #[test]
    fn formatted_keys_read_back_the_same() {
        let list = keys(&["b/c.milk", "a.milk", "builtin:Dancer"]);
        assert_eq!(format(&list), "a.milk\nb/c.milk\nbuiltin:Dancer\n");
        assert_eq!(parse(&format(&list)), list);
    }

    #[test]
    fn a_missing_file_loads_an_empty_list() {
        let missing = std::env::temp_dir().join("mavi-no-such-list-7f3a.txt");
        assert!(load_from(&missing).unwrap().is_empty());
    }

    fn scratch(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("mavi-marks-{name}-{}-{nanos}", std::process::id()))
    }

    fn utf16(text: &str, bom: [u8; 2], unit: fn(u16) -> [u8; 2]) -> Vec<u8> {
        bom.into_iter()
            .chain(text.encode_utf16().flat_map(unit))
            .collect()
    }

    #[test]
    fn a_utf16_file_from_notepad_loads_in_either_byte_order() {
        let dir = scratch("utf16");
        std::fs::create_dir_all(&dir).unwrap();
        let text = "a.milk\r\nb/Ünïcode.milk\r\n";
        let little = dir.join("le.txt");
        let big = dir.join("be.txt");
        std::fs::write(&little, utf16(text, [0xff, 0xfe], u16::to_le_bytes)).unwrap();
        std::fs::write(&big, utf16(text, [0xfe, 0xff], u16::to_be_bytes)).unwrap();
        let loaded = (load_from(&little).unwrap(), load_from(&big).unwrap());
        std::fs::remove_dir_all(&dir).unwrap();
        let wanted = keys(&["a.milk", "b/Ünïcode.milk"]);
        assert_eq!(loaded, (wanted.clone(), wanted));
    }

    #[test]
    fn a_file_that_is_not_utf8_loads_lossily() {
        let dir = scratch("latin1");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FAVOURITES);
        std::fs::write(&path, b"caf\xe9.milk\nb.milk\n").unwrap();
        let loaded = load_from(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(loaded, keys(&["b.milk", "caf\u{fffd}.milk"]));
    }

    #[test]
    fn saving_creates_the_folder_and_replaces_the_whole_file() {
        let dir = scratch("save");
        let path = dir.join("mavi").join(HIDDEN);
        save_to(&keys(&["a.milk", "b.milk"]), &path).unwrap();
        save_to(&keys(&["b.milk"]), &path).unwrap();
        let loaded = load_from(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(loaded, keys(&["b.milk"]));
    }

    #[test]
    fn a_list_that_cannot_be_read_is_never_saved_over() {
        let dir = scratch("unread");
        std::fs::create_dir_all(dir.join(FAVOURITES)).unwrap();
        let mut store = Store {
            dir: Some(dir.clone()),
            ..Store::default()
        };
        let loaded = (store.load(FAVOURITES), store.load(HIDDEN));
        let refused = store.save(FAVOURITES, &keys(&["a.milk"]));
        let saved = store.save(HIDDEN, &keys(&["b.milk"]));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(loaded, (keys(&[]), keys(&[])));
        let refused = refused.unwrap_err().to_string();
        assert!(refused.contains("could not be read"), "{refused}");
        assert!(saved.is_ok(), "{saved:?}");
    }
}
