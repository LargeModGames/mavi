//! The favourite and the hidden presets: one text file each beside the settings, with
//! one preset key per line.

use std::collections::BTreeSet;
use std::io;
use std::path::Path;

/// The file with the favourite presets.
pub const FAVOURITES: &str = "favourites.txt";
/// The file with the presets that never play.
pub const HIDDEN: &str = "hidden.txt";

/// Reads a list from mavi's config folder; empty when it is missing or unreadable.
pub fn load(name: &str) -> BTreeSet<String> {
    crate::settings::folder().map_or_else(BTreeSet::new, |dir| load_from(&dir.join(name)))
}

/// Writes a whole list to mavi's config folder, creating the folder.
pub fn save(name: &str, keys: &BTreeSet<String>) -> io::Result<()> {
    let dir = crate::settings::folder().ok_or_else(|| io::Error::other("no config directory"))?;
    save_to(keys, &dir.join(name))
}

fn load_from(path: &Path) -> BTreeSet<String> {
    std::fs::read_to_string(path).map_or_else(|_| BTreeSet::new(), |text| parse(&text))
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
        assert!(load_from(&missing).is_empty());
    }

    #[test]
    fn saving_creates_the_folder_and_replaces_the_whole_file() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("mavi-marks-{}-{nanos}", std::process::id()));
        let path = dir.join("mavi").join(HIDDEN);
        save_to(&keys(&["a.milk", "b.milk"]), &path).unwrap();
        save_to(&keys(&["b.milk"]), &path).unwrap();
        let loaded = load_from(&path);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(loaded, keys(&["b.milk"]));
    }
}
