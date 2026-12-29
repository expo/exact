//! A private, bounded store for versioned picture URLs (LLP 1162.003 D3).
use super::{Response, MOST};
use exact_linux_api::PictureCache;
use ring::digest::{Context, SHA256};
use std::{
    collections::VecDeque,
    fs::{self, File},
    io::{self, Read, Write},
    path::PathBuf,
    sync::{Arc, Mutex, Weak},
};

const BYTES: u64 = 128 << 20;
const COUNT: usize = 4096;

pub(crate) struct Cache {
    pub account: String,
    sources: Vec<String>,
    current: Mutex<Option<(String, u64)>>,
    files: Arc<Mutex<Files>>,
}

struct Files {
    root: PathBuf,
    _lock: File,
    oldest: VecDeque<(PathBuf, u64)>,
    bytes: u64,
    generation: u64,
}

pub(super) struct Entry {
    files: Weak<Mutex<Files>>,
    generation: u64,
    name: String,
    refresh: bool,
}

impl Cache {
    pub(super) fn open(root: PathBuf, policy: PictureCache) -> io::Result<Self> {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(&root)?;
        let dir = root.symlink_metadata()?;
        if !dir.is_dir() {
            return Err(io::Error::other("expected a picture cache directory"));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if dir.permissions().mode() & 0o077 != 0 {
                return Err(io::Error::other("make the picture cache private (0700)"));
            }
        }
        let lock = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join("lock"))?;
        lock.try_lock()?;
        let mut found = Vec::new();
        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            let name = entry.file_name();
            let bytes = name.as_encoded_bytes();
            if name != "next" && !(bytes.len() == 64 && bytes.iter().all(u8::is_ascii_hexdigit)) {
                continue;
            }
            if name == "next" || !entry.file_type()?.is_file() {
                fs::remove_file(entry.path())?;
                continue;
            }
            let meta = entry.metadata()?;
            found.push((meta.modified()?, entry.path(), meta.len()));
        }
        found.sort_unstable();
        let mut files = Files {
            bytes: found.iter().map(|row| row.2).sum(),
            oldest: found
                .into_iter()
                .map(|(_, path, len)| (path, len))
                .collect(),
            root,
            _lock: lock,
            generation: 0,
        };
        files.trim(COUNT, BYTES)?;
        Ok(Self {
            account: policy.account,
            sources: policy.sources,
            current: Mutex::default(),
            files: Arc::new(Mutex::new(files)),
        })
    }

    // Observe sign-out even on a page with no pictures. Invalidate outstanding writes
    // under the same lock that publishes a file, including a reply for a later login.
    pub(crate) fn observe(&self, account: &str) -> Result<(), String> {
        let mut current = self.current.lock().unwrap();
        if current.as_ref().map(|(name, _)| name.as_str()) != Some(account) {
            let mut files = self.files.lock().unwrap();
            files.generation += 1;
            if account.is_empty() {
                files
                    .trim(0, 0)
                    .map_err(|e| format!("Cannot clear pictureCache: {e}"))?;
            }
            *current = Some((account.to_owned(), files.generation));
        }
        Ok(())
    }

    pub(super) fn entry(&self, source: &str, url: &str, refresh: bool) -> Option<Entry> {
        if !self.sources.iter().any(|s| s == source) {
            return None;
        }
        let current = self.current.lock().unwrap();
        let (account, generation) = current.as_ref().filter(|(name, _)| !name.is_empty())?;
        let mut hash = Context::new(&SHA256);
        for part in [account.as_str(), source, url] {
            hash.update(&(part.len() as u64).to_le_bytes());
            hash.update(part.as_bytes());
        }
        use std::fmt::Write;
        let mut name = String::with_capacity(64);
        for byte in hash.finish().as_ref() {
            write!(name, "{byte:02x}").unwrap();
        }
        Some(Entry {
            files: Arc::downgrade(&self.files),
            generation: *generation,
            name,
            refresh,
        })
    }
}

impl Files {
    fn trim(&mut self, count: usize, bytes: u64) -> io::Result<()> {
        while self.oldest.len() > count || self.bytes > bytes {
            self.remove(0)?;
        }
        Ok(())
    }

    fn remove(&mut self, at: usize) -> io::Result<()> {
        let (path, len) = &self.oldest[at];
        match fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        self.bytes -= len;
        self.oldest.remove(at);
        Ok(())
    }

    fn forget(&mut self, path: &std::path::Path) -> io::Result<()> {
        if let Some(at) = self.oldest.iter().position(|(file, _)| file == path) {
            self.remove(at)?;
        }
        Ok(())
    }

    fn write(&mut self, path: PathBuf, bytes: &[u8]) -> io::Result<()> {
        if path.try_exists()? {
            self.forget(&path)?;
        }
        let len = bytes.len() as u64;
        self.trim(COUNT - 1, BYTES - len)?;
        let next = self.root.join("next");
        let mut file = File::create_new(&next)?;
        let written = file.write_all(bytes);
        drop(file);
        if let Err(e) = written.and_then(|()| fs::rename(&next, &path)) {
            fs::remove_file(next)?;
            return Err(e);
        }
        self.bytes += len;
        self.oldest.push_back((path, len));
        Ok(())
    }
}

impl Entry {
    pub(super) fn load(&self) -> Option<Vec<u8>> {
        let files = self.files.upgrade()?;
        let mut files = files.lock().unwrap();
        if files.generation != self.generation {
            return None;
        }
        let path = files.root.join(&self.name);
        if self.refresh {
            if let Err(e) = files.forget(&path) {
                eprintln!("Cannot remove picture: {e}");
            }
            return None;
        }
        if !path.symlink_metadata().ok()?.is_file() {
            return None;
        }
        let mut bytes = Vec::new();
        File::open(path)
            .ok()?
            .take(MOST as u64 + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        (bytes.len() <= MOST).then_some(bytes)
    }

    pub(super) fn save(&self, bytes: &[u8]) {
        let Some(files) = self.files.upgrade() else {
            return;
        };
        let mut files = files.lock().unwrap();
        if files.generation == self.generation {
            let path = files.root.join(&self.name);
            if let Err(e) = files.write(path, bytes) {
                eprintln!("Cannot save picture: {e}");
            }
        }
    }
}

pub(super) fn permitted(reply: &Response) -> bool {
    reply.status() == 200
        && reply.headers().iter().all(|(key, value)| {
            let Ok(value) = value.to_str() else {
                return false;
            };
            if key == "vary" {
                return value
                    .split(',')
                    .all(|field| field.trim().eq_ignore_ascii_case("accept-encoding"));
            }
            if key == "cache-control" {
                return value.split(',').all(|part| {
                    let (name, value) = part.split_once('=').unwrap_or((part, ""));
                    let name = name.trim();
                    !name.eq_ignore_ascii_case("no-store")
                        && !name.eq_ignore_ascii_case("no-cache")
                        && !(name.eq_ignore_ascii_case("max-age") && value.trim() == "0")
                });
            }
            true
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eviction_refresh_and_late_replies_respect_the_store_lifetime() {
        let dir = tempfile::tempdir().unwrap();
        let open = || {
            Cache::open(
                dir.path().join("pictures"),
                PictureCache {
                    account: "userId".into(),
                    sources: vec!["thumb".into()],
                },
            )
            .unwrap()
        };
        let cache = open();
        assert!(cache.entry("thumb", "/a", false).is_none());
        cache.observe("one").unwrap();
        assert!(cache.entry("other", "/a", false).is_none());
        let a = cache.entry("thumb", "/a", false).unwrap();
        let b = cache.entry("thumb", "/b", false).unwrap();
        let c = cache.entry("thumb", "/c", false).unwrap();
        a.save(b"aaa");
        b.save(b"bbb");
        c.save(b"ccc");
        cache.files.lock().unwrap().trim(2, BYTES).unwrap();
        assert!(a.load().is_none());
        assert_eq!(b.load().unwrap(), b"bbb");
        cache.files.lock().unwrap().trim(COUNT, 4).unwrap();
        assert!(b.load().is_none());
        assert_eq!(c.load().unwrap(), b"ccc");
        // A forced read can answer no-store. Its old file must not come back.
        assert!(cache.entry("thumb", "/c", true).unwrap().load().is_none());
        assert!(c.load().is_none());
        cache.observe("").unwrap();
        cache.observe("one").unwrap();
        a.save(b"late");
        drop(cache);
        let again = open();
        again.observe("one").unwrap();
        assert!(again.entry("thumb", "/a", false).unwrap().load().is_none());
    }
}
