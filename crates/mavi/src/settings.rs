//! The small settings file in the user's config folder.

use std::io;
use std::path::{Path, PathBuf};

/// Values that survive a restart.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    /// The user has seen and accepted the photosensitivity warning.
    pub warning_accepted: bool,
    /// The photosensitive mode was on when mavi last quit.
    pub photosensitive: bool,
}

impl Settings {
    /// Reads the settings file, or the defaults when it is missing or unreadable.
    pub fn load() -> Settings {
        file().map_or_else(Settings::default, |path| load_from(&path))
    }

    /// Writes the settings file, creating its folder.
    pub fn save(&self) -> io::Result<()> {
        let path = file().ok_or_else(|| io::Error::other("no config directory"))?;
        save_to(self, &path)
    }
}

/// mavi's folder in the user's config directory.
pub fn folder() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("mavi"))
}

fn file() -> Option<PathBuf> {
    folder().map(|dir| dir.join("settings.txt"))
}

fn load_from(path: &Path) -> Settings {
    std::fs::read_to_string(path).map_or_else(|_| Settings::default(), |text| parse(&text))
}

fn save_to(settings: &Settings, path: &Path) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, format(settings))
}

fn parse(text: &str) -> Settings {
    let mut settings = Settings::default();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = match value.trim() {
            "true" => true,
            "false" => false,
            _ => continue,
        };
        match key.trim() {
            "warning_accepted" => settings.warning_accepted = value,
            "photosensitive" => settings.photosensitive = value,
            _ => {}
        }
    }
    settings
}

fn format(settings: &Settings) -> String {
    format!(
        "warning_accepted={}\nphotosensitive={}\n",
        settings.warning_accepted, settings.photosensitive
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_dir(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "mavi-settings-{name}-{}-{nanos}",
            std::process::id()
        ))
    }

    #[test]
    fn known_keys_are_read() {
        let settings = parse("warning_accepted=true\nphotosensitive=true\n");
        assert!(settings.warning_accepted);
        assert!(settings.photosensitive);
    }

    #[test]
    fn a_byte_order_mark_from_an_editor_is_ignored() {
        assert!(parse("\u{feff}warning_accepted=true\n").warning_accepted);
    }

    #[test]
    fn unknown_keys_and_bad_lines_are_ignored() {
        let text = "colour=blue\nnonsense\nphotosensitive=maybe\n warning_accepted = true \n";
        assert_eq!(
            parse(text),
            Settings {
                warning_accepted: true,
                photosensitive: false,
            }
        );
    }

    #[test]
    fn an_empty_file_gives_the_defaults() {
        assert_eq!(parse(""), Settings::default());
    }

    #[test]
    fn formatted_settings_read_back_the_same() {
        let settings = Settings {
            warning_accepted: true,
            photosensitive: false,
        };
        assert_eq!(
            format(&settings),
            "warning_accepted=true\nphotosensitive=false\n"
        );
        assert_eq!(parse(&format(&settings)), settings);
    }

    #[test]
    fn a_missing_file_loads_the_defaults() {
        let dir = scratch_dir("missing");
        assert_eq!(load_from(&dir.join("settings.txt")), Settings::default());
    }

    #[test]
    fn saving_creates_the_folder_and_loads_back() {
        let dir = scratch_dir("save");
        let path = dir.join("mavi").join("settings.txt");
        let settings = Settings {
            warning_accepted: true,
            photosensitive: true,
        };
        save_to(&settings, &path).unwrap();
        let loaded = load_from(&path);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(loaded, settings);
    }
}
