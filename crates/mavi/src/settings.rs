//! The small settings file in the user's config folder.

#![allow(dead_code)]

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
        todo!()
    }

    /// Writes the settings file, creating its folder.
    pub fn save(&self) -> std::io::Result<()> {
        todo!()
    }
}
