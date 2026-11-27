//! The images that presets sample by name, such as `sampler_clouds`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use tidewarp::TextureImage;

use crate::presets::files_under;

/// Texture files are a few megabytes at most; a larger file is not read.
const MAX_TEXTURE_BYTES: u64 = 64 << 20;

/// Image files by lowercase file stem.
#[derive(Debug, Default)]
pub struct TextureFiles(HashMap<String, PathBuf>);

impl TextureFiles {
    /// The images in `folders` and their subfolders; on a name clash the first folder wins.
    pub fn scan<'a>(folders: impl IntoIterator<Item = &'a Path>) -> TextureFiles {
        let mut files = HashMap::new();
        for folder in folders {
            for path in files_under(folder, is_image) {
                if let Some(stem) = path.file_stem() {
                    files
                        .entry(stem.to_string_lossy().to_lowercase())
                        .or_insert(path);
                }
            }
        }
        TextureFiles(files)
    }

    /// The names that presets can sample.
    pub fn names(&self) -> Vec<String> {
        self.0.keys().cloned().collect()
    }

    /// The decoded image for `name`, or `None` when it is missing, too large or broken.
    pub fn image(&self, name: &str) -> Option<TextureImage> {
        let path = self.0.get(&name.to_lowercase())?;
        if std::fs::metadata(path).ok()?.len() > MAX_TEXTURE_BYTES {
            return None;
        }
        TextureImage::decode(&std::fs::read(path).ok()?).ok()
    }
}

fn is_image(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        ["jpg", "jpeg", "jfif", "png", "tga"]
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn scratch(name: &str) -> Scratch {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "mavi-textures-{name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    /// A 1x1 red TGA: no image header magic, so it is the smallest valid file to write.
    const RED_TGA: [u8; 22] = [
        0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 32, 8, 0, 0, 255, 255,
    ];

    #[test]
    fn images_are_found_by_lowercase_stem_and_the_first_folder_wins() {
        let (a, b) = (scratch("a"), scratch("b"));
        std::fs::create_dir_all(a.0.join("sub")).unwrap();
        std::fs::write(a.0.join("sub").join("Clouds.TGA"), RED_TGA).unwrap();
        std::fs::write(b.0.join("clouds.jpg"), b"not an image").unwrap();
        std::fs::write(b.0.join("notes.txt"), b"text").unwrap();
        let files = TextureFiles::scan([a.0.as_path(), b.0.as_path()]);
        assert_eq!(files.names(), vec!["clouds".to_string()]);
        let image = files.image("CLOUDS").expect("decoded");
        assert_eq!((image.width, image.height), (1, 1));
    }

    #[test]
    fn a_missing_or_broken_image_is_none() {
        let a = scratch("broken");
        std::fs::write(a.0.join("worms.png"), b"not an image").unwrap();
        let files = TextureFiles::scan([a.0.as_path()]);
        assert!(files.image("worms").is_none());
        assert!(files.image("clouds").is_none());
    }

    #[test]
    fn folders_starting_with_an_underscore_are_skipped() {
        let a = scratch("underscore");
        std::fs::create_dir_all(a.0.join("_broken_maybe")).unwrap();
        std::fs::write(a.0.join("_broken_maybe").join("sky.tga"), RED_TGA).unwrap();
        assert!(TextureFiles::scan([a.0.as_path()]).names().is_empty());
    }
}
