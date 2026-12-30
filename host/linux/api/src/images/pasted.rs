//! The pictures that a person pasted into the window, for its `image` elements.
use super::MIB;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Result, Seek, SeekFrom, Write},
    path::Path,
    sync::{Arc, Mutex, PoisonError},
};

const MAX_BYTES: u64 = 512 * MIB as u64;
/// Each picture is an open file, of which a process commonly gets 1024.
const MAX_PICTURES: usize = 512;
const FILE: &str = "/image.png";

/// Whether `source` has the form of a pasted picture's address. A picked file ends in a number.
pub fn names(source: &str) -> bool {
    source.starts_with("app:/tmp/picked/") && source.ends_with(FILE)
}

/// Every copy names the same pictures. The last one to go removes them.
#[derive(Clone, Debug, Default)]
pub struct Pasted(Arc<Mutex<BTreeMap<String, Picture>>>);

/// A private PNG that the system drops with the last handle.
#[derive(Debug)]
pub struct Picture {
    file: File,
    size: u64,
}

impl Picture {
    /// No other process can open the file once it contains pixels.
    pub fn save(png: &[u8], cache: &Path, key: &str) -> Result<Self> {
        std::fs::create_dir_all(cache)?;
        let path = cache.join(format!("exact-paste-{key}"));
        let mut options = File::options();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x04000000;
            options
                .share_mode(0)
                .custom_flags(FILE_FLAG_DELETE_ON_CLOSE);
        }
        let mut file = options.open(&path)?;
        #[cfg(not(windows))]
        std::fs::remove_file(&path)?;
        file.write_all(png)?;
        let size = png.len() as u64;
        Ok(Self { file, size })
    }
}

impl Pasted {
    /// The address for `image`, or `None` if the window holds as much as it may.
    pub fn keep(&self, key: &str, picture: Picture) -> Option<String> {
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let size = held.values().map(|p| p.size).sum::<u64>() + picture.size;
        if size > MAX_BYTES || held.len() == MAX_PICTURES {
            return None;
        }
        let name = format!("app:/tmp/picked/{key}{FILE}");
        held.insert(name.clone(), picture);
        Some(name)
    }

    pub fn holds(&self, name: &str) -> bool {
        let held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        held.contains_key(name)
    }

    /// The bytes, but no more than `most`.
    pub fn read(&self, name: &str, most: u64) -> Option<Vec<u8>> {
        let held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut file = &held.get(name)?.file;
        let mut bytes = Vec::new();
        file.seek(SeekFrom::Start(0)).ok()?;
        file.take(most).read_to_end(&mut bytes).ok()?;
        Some(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pasted_picture_has_no_file_that_another_app_can_open() {
        let folder = tempfile::tempdir().unwrap();
        let pasted = Pasted::default();
        let window = pasted.clone();
        let save = |key| Picture::save(b"a picture", folder.path(), key).unwrap();
        let name = pasted.keep("one", save("one")).unwrap();
        assert_eq!(name, "app:/tmp/picked/one/image.png");
        #[cfg(not(windows))]
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
        assert!(File::open(folder.path().join("exact-paste-one")).is_err());
        for _ in 0..2 {
            assert_eq!(window.read(&name, 64).unwrap(), b"a picture");
        }
        assert_eq!(window.read(&name, 3).unwrap(), b"a p");
        assert!(window.holds(&name) && !window.holds("app:/tmp/picked/two/image.png"));
        drop((pasted, window));
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_window_holds_at_most_512_mib_of_pasted_pictures() {
        let folder = tempfile::tempdir().unwrap();
        let pasted = Pasted::default();
        let sized = |size: u64| {
            let picture = Picture::save(b"", folder.path(), &size.to_string()).unwrap();
            Picture { size, ..picture }
        };
        assert!(pasted.keep("one", sized(MAX_BYTES)).is_some());
        assert!(pasted.keep("two", sized(1)).is_none());
        assert!(!pasted.holds("app:/tmp/picked/two/image.png"));
    }

    // macOS gives a process 256 open files.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_window_keeps_open_at_most_512_pasted_pictures() {
        let folder = tempfile::tempdir().unwrap();
        let pasted = Pasted::default();
        let keep = |key: usize| {
            let key = key.to_string();
            let picture = Picture::save(b"", folder.path(), &key).unwrap();
            pasted.keep(&key, picture)
        };
        assert!((0..MAX_PICTURES).all(|key| keep(key).is_some()));
        assert!(keep(MAX_PICTURES).is_none());
    }
}
