//! A private, bounded store for versioned picture URLs (LLP 1162.003 D3).
use super::{Response, MOST};
use exact_linux_api::PictureCache;
use ring::digest::{Context, SHA256};
use std::{
    collections::VecDeque,
    fs::{self, File, TryLockError},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering::SeqCst},
        Arc, Mutex, Weak,
    },
};

const BYTES: u64 = 128 << 20;
const COUNT: usize = 4096;

pub(crate) struct Cache {
    pub account: String,
    sources: Vec<String>,
    current: Mutex<Option<String>>,
    /// How often the account of this window has changed.
    changes: Arc<AtomicU64>,
    store: Store,
}

#[derive(Clone)]
enum Store {
    /// With the number of sign-outs in [`Files`], which is read without waiting for a file.
    Ours(Arc<Mutex<Files>>, Arc<AtomicU64>),
    /// Another open copy of the app holds the store in this folder.
    Theirs(PathBuf),
}

struct Files {
    root: PathBuf,
    _lock: File,
    oldest: VecDeque<(PathBuf, u64)>,
    bytes: u64,
    generation: Arc<AtomicU64>,
}

pub(super) struct Entry {
    files: Weak<Mutex<Files>>,
    generation: u64,
    /// The count of the window that asks, and its value then.
    changes: (Arc<AtomicU64>, u64),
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
                return Err(io::Error::other(
                    "others can open this folder. Run `chmod 700` on it",
                ));
            }
        }
        let lock = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join("lock"))?;
        let with = |store| Self {
            account: policy.account,
            sources: policy.sources,
            current: Mutex::default(),
            changes: Arc::default(),
            store,
        };
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                eprintln!("Only the first open copy of this app can use saved pictures.");
                return Ok(with(Store::Theirs(root)));
            }
            Err(TryLockError::Error(e)) => return Err(e),
        }
        let mut found = Vec::new();
        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            let name = entry.file_name();
            if name != "next" && !saved(&name) {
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
            generation: Arc::default(),
        };
        files.trim(COUNT, BYTES)?;
        let generation = files.generation.clone();
        Ok(with(Store::Ours(Arc::new(Mutex::new(files)), generation)))
    }

    /// The same store for one more window, whose account is not known yet.
    pub(super) fn window(&self) -> Self {
        Self {
            account: self.account.clone(),
            sources: self.sources.clone(),
            current: Mutex::default(),
            changes: Arc::default(),
            store: self.store.clone(),
        }
    }

    // Observe sign-out even on a page with no pictures. Under the same lock that publishes a file,
    // a change invalidates outstanding writes of this window, and a sign-out those of every window,
    // including a reply for a later login.
    pub(crate) fn observe(&self, account: &str) -> Result<(), String> {
        let mut current = self.current.lock().unwrap();
        if current.as_deref() == Some(account) {
            return Ok(());
        }
        let leaves = account.is_empty();
        let cleared = match &self.store {
            Store::Ours(files, generation) => {
                let mut files = files.lock().unwrap();
                self.changes.fetch_add(1, SeqCst);
                if leaves {
                    generation.fetch_add(1, SeqCst);
                    files.trim(0, 0)
                } else {
                    Ok(())
                }
            }
            // The other copy can close first. It asks again for what it no longer finds.
            Store::Theirs(root) if leaves => clear(root),
            Store::Theirs(_) => Ok(()),
        };
        cleared.map_err(|e| format!("Cannot clear pictureCache: {e}"))?;
        *current = Some(account.to_owned());
        Ok(())
    }

    pub(super) fn entry(&self, source: &str, url: &str, refresh: bool) -> Option<Entry> {
        let Store::Ours(files, generation) = &self.store else {
            return None;
        };
        if !self.sources.iter().any(|s| s == source) {
            return None;
        }
        let current = self.current.lock().unwrap();
        let account = current.as_ref().filter(|name| !name.is_empty())?;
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
            files: Arc::downgrade(files),
            // Another window can have signed out since this one last changed its account.
            generation: generation.load(SeqCst),
            changes: (self.changes.clone(), self.changes.load(SeqCst)),
            name,
            refresh,
        })
    }
}

/// Whether the store gave a file this name.
fn saved(name: &std::ffi::OsStr) -> bool {
    let name = name.as_encoded_bytes();
    name.len() == 64 && name.iter().all(u8::is_ascii_hexdigit)
}

fn clear(root: &Path) -> io::Result<()> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if saved(&entry.file_name()) {
            remove(&entry.path())?;
        }
    }
    Ok(())
}

/// Remove a file that another copy of the app can have removed first.
fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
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
        remove(path)?;
        self.bytes -= len;
        self.oldest.remove(at);
        Ok(())
    }

    fn forget(&mut self, path: &Path) -> io::Result<()> {
        if let Some(at) = self.oldest.iter().position(|(file, _)| file == path) {
            self.remove(at)?;
        }
        Ok(())
    }

    fn write(&mut self, path: PathBuf, bytes: &[u8]) -> io::Result<()> {
        // Another copy can have removed the file, but not its row.
        self.forget(&path)?;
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
    /// Whether the account that asked is still signed in to its window.
    fn current(&self, files: &Files) -> bool {
        let (changes, then) = &self.changes;
        files.generation.load(SeqCst) == self.generation && changes.load(SeqCst) == *then
    }

    pub(super) fn load(&self) -> Option<Vec<u8>> {
        let files = self.files.upgrade()?;
        let mut files = files.lock().unwrap();
        if !self.current(&files) {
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
        if self.current(&files) {
            let path = files.root.join(&self.name);
            if let Err(e) = files.write(path, bytes) {
                eprintln!("Cannot save picture: {e}");
            }
        }
    }
}

pub(super) fn permitted(reply: &Response) -> bool {
    // A value that cannot be read could forbid reuse.
    let every = |name: &str, allows: fn(&str) -> bool| {
        reply.headers().get_all(name).iter().all(|value| {
            let value = value.to_str();
            value.is_ok_and(|value| value.split(',').map(str::trim).all(allows))
        })
    };
    reply.status() == 200
        && every("vary", |field| {
            field.eq_ignore_ascii_case("accept-encoding")
        })
        && every("cache-control", |part| {
            let (name, value) = part.split_once('=').unwrap_or((part, ""));
            let is = |other| name.trim().eq_ignore_ascii_case(other);
            let zero = value.trim().trim_matches('"').parse() == Ok(0);
            !is("no-store") && !is("no-cache") && !(is("max-age") && zero)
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
        let Store::Ours(files, _) = &cache.store else {
            panic!("the first copy holds the store")
        };
        assert!(cache.entry("thumb", "/a", false).is_none());
        cache.observe("one").unwrap();
        assert!(cache.entry("other", "/a", false).is_none());
        let a = cache.entry("thumb", "/a", false).unwrap();
        let b = cache.entry("thumb", "/b", false).unwrap();
        let c = cache.entry("thumb", "/c", false).unwrap();
        a.save(b"aaa");
        b.save(b"bbb");
        c.save(b"ccc");
        files.lock().unwrap().trim(2, BYTES).unwrap();
        assert!(a.load().is_none());
        assert_eq!(b.load().unwrap(), b"bbb");
        files.lock().unwrap().trim(COUNT, 4).unwrap();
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

    #[cfg(unix)]
    #[test]
    fn a_folder_that_others_can_read_is_refused_by_its_path() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("pictures");
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
        let policy = PictureCache {
            account: "userId".into(),
            sources: vec!["thumb".into()],
        };
        let error = crate::reads::Reads::cached(root.clone(), policy)
            .err()
            .unwrap();
        assert!(error.contains(root.to_str().unwrap()), "{error}");
        assert!(error.contains("chmod 700"), "{error}");
    }
}
