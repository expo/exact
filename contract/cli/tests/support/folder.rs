//! A folder for the files of one test, removed when it is dropped, also when the test fails.
#![allow(dead_code)]

use std::ffi::OsStr;
use std::ops::Deref;
use std::path::{Path, PathBuf};

/// Reads as the path of the folder, or of the entry in it that [`Folder::at`] names.
pub struct Folder {
    // Removes the folder when it is dropped.
    _owner: tempfile::TempDir,
    path: PathBuf,
}

impl Folder {
    pub fn new() -> Self {
        let owner = tempfile::Builder::new()
            .prefix("contract-")
            .tempdir()
            .unwrap();
        // The compiler names canonical paths; the temporary folder of macOS is behind a link.
        let path = owner.path().canonicalize().unwrap();
        Self {
            _owner: owner,
            path,
        }
    }

    /// A folder with these files, read as the path of its `app.contract`.
    pub fn app(files: &[(&str, &str)]) -> Self {
        let folder = Self::new();
        for (name, text) in files {
            folder.write(name, text);
        }
        folder.at("app.contract")
    }

    /// The same folder, read as the path of `name` in it.
    pub fn at(mut self, name: &str) -> Self {
        self.path.push(name);
        self
    }

    /// Writes a file and the folders above it.
    pub fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.path.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }
}

impl Deref for Folder {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for Folder {
    fn as_ref(&self) -> &Path {
        self
    }
}

impl AsRef<OsStr> for Folder {
    fn as_ref(&self) -> &OsStr {
        self.path.as_os_str()
    }
}
