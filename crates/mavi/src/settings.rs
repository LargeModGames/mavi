//! mavi's folder and the small settings file in it.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

/// Values that survive a restart.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    /// The user has seen and accepted the photosensitivity warning.
    pub warning_accepted: bool,
    /// The photosensitive mode was on when mavi last quit.
    pub photosensitive: bool,
    /// The cell size in screen pixels that the user wrote, as `cell=9x19`.
    pub cell: Option<(u32, u32)>,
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

/// mavi's folder: `$XDG_CONFIG_HOME/mavi`, or `~/.config/mavi` on every system.
pub fn folder() -> Option<PathBuf> {
    folder_from(std::env::var_os("XDG_CONFIG_HOME"), dirs::home_dir())
}

fn folder_from(xdg: Option<OsString>, home: Option<PathBuf>) -> Option<PathBuf> {
    let base = xdg
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| home.map(|home| home.join(".config")))?;
    Some(base.join("mavi"))
}

/// The folder that plays when no preset folder is given.
pub fn presets_folder() -> Option<PathBuf> {
    folder().map(|dir| dir.join("presets"))
}

/// The presets folder as the status line names it, with `~` for the home folder.
pub fn presets_label() -> String {
    let Some(folder) = presets_folder() else {
        return "~/.config/mavi/presets".to_string();
    };
    let below_home =
        dirs::home_dir().and_then(|home| folder.strip_prefix(home).ok().map(Path::to_owned));
    match below_home {
        Some(rest) => format!("~/{}", rest.to_string_lossy().replace('\\', "/")),
        None => folder.to_string_lossy().into_owned(),
    }
}

/// Creates mavi's folder with its `presets` folder, and copies each file that mavi
/// 0.1.0 kept in the system's config directory and that the folder does not have yet.
pub fn prepare() {
    if let (Some(new), Some(old)) = (folder(), dirs::config_dir()) {
        prepare_in(&new, &old.join("mavi"));
    }
}

fn prepare_in(new: &Path, old: &Path) {
    if std::fs::create_dir_all(new.join("presets")).is_err() || old == new {
        return;
    }
    for name in [
        "settings.txt",
        crate::marks::FAVOURITES,
        crate::marks::HIDDEN,
    ] {
        if !new.join(name).exists() {
            let _ = std::fs::copy(old.join(name), new.join(name));
        }
    }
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
        let flag = match value.trim() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        };
        match (key.trim(), flag) {
            ("warning_accepted", Some(flag)) => settings.warning_accepted = flag,
            ("photosensitive", Some(flag)) => settings.photosensitive = flag,
            ("cell", _) => settings.cell = crate::graphics::parse_cell(value),
            _ => {}
        }
    }
    settings
}

fn format(settings: &Settings) -> String {
    let mut text = format!(
        "warning_accepted={}\nphotosensitive={}\n",
        settings.warning_accepted, settings.photosensitive
    );
    if let Some((width, height)) = settings.cell {
        text.push_str(&format!("cell={width}x{height}\n"));
    }
    text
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
    fn the_folder_is_in_dot_config_unless_xdg_config_home_is_an_absolute_path() {
        let home = std::env::temp_dir().join("home");
        let xdg = std::env::temp_dir().join("xdg");
        assert_eq!(
            folder_from(None, Some(home.clone())),
            Some(home.join(".config").join("mavi"))
        );
        assert_eq!(
            folder_from(Some(xdg.clone().into()), Some(home.clone())),
            Some(xdg.join("mavi"))
        );
        assert_eq!(
            folder_from(Some("relative".into()), Some(home.clone())),
            Some(home.join(".config").join("mavi"))
        );
        assert_eq!(folder_from(None, None), None);
    }

    #[test]
    fn the_folder_gets_presets_and_each_file_of_the_old_folder_that_it_lacks() {
        let dir = scratch_dir("prepare");
        let (old, new) = (dir.join("old"), dir.join("new"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(new.join("presets")).unwrap();
        std::fs::write(
            old.join("settings.txt"),
            "photosensitive=true
",
        )
        .unwrap();
        prepare_in(&new, &old);
        assert!(new.join("presets").is_dir());
        assert!(load_from(&new.join("settings.txt")).photosensitive);

        std::fs::write(
            old.join("settings.txt"),
            "photosensitive=false
",
        )
        .unwrap();
        prepare_in(&new, &old);
        assert!(load_from(&new.join("settings.txt")).photosensitive);
        std::fs::remove_dir_all(&dir).unwrap();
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
                cell: None,
            }
        );
    }

    #[test]
    fn a_cell_size_is_read_and_written_back() {
        let settings = parse("warning_accepted=true\ncell = 9x19\n");
        assert_eq!(settings.cell, Some((9, 19)));
        assert_eq!(parse(&format(&settings)), settings);
        assert!(format(&settings).ends_with("cell=9x19\n"));
        assert_eq!(parse("cell=wide\n").cell, None);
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
            cell: None,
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
            cell: Some((9, 19)),
        };
        save_to(&settings, &path).unwrap();
        let loaded = load_from(&path);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(loaded, settings);
    }
}
