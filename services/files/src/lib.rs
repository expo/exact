//! Engine-free app folders, bundled assets, picked-file leases, OPFS-compatible private files,
//! and native OS file/folder watchers for compiled app code (LLP 1279 step 5).
//!
//! Native code already has `std::fs` (and Swift `FileManager` / Kotlin `java.io.File`), so this
//! crate does not duplicate standard file I/O. It gives native code what it cannot find itself:
//! app directories, bundled assets, security-scoped/SAF picked items kept across launches, and
//! filesystem change events. All state hangs off a per-session instance (P12).

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

#[cfg(all(
    feature = "watch",
    any(target_os = "watchos", all(test, target_os = "macos"))
))]
mod watchos_kqueue;

/// The app's own directories on this host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppFolders {
    /// Kept app data (Application Support / `filesDir` / XDG data / test temp `data`).
    pub data: PathBuf,
    /// OS-evictable caches (`Caches` / `cacheDir` / XDG cache / test temp `caches`).
    pub caches: PathBuf,
    /// Temporary scratch (`NSTemporaryDirectory` / `cacheDir/tmp` / test temp `temp`).
    pub temp: PathBuf,
    /// Shared folder with widgets/extensions (Apple App Group / Android `filesDir` / test `shared`).
    pub shared: Option<PathBuf>,
    /// Bundled read-only assets directory when exposed directly on the host filesystem.
    pub assets: Option<PathBuf>,
}

/// Request to open the platform file/folder picker.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PickRequest {
    pub is_dir: bool,
    pub multiple: bool,
    pub writable: bool,
    pub persist: bool,
    pub types: Vec<String>,
}

/// One picked file or folder returned by the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickedItem {
    /// Live host lease id (`0` when not actively open; non-zero while security-scoped/fd is held).
    pub lease_id: u64,
    /// Opaque persistent bookmark (Apple security-scoped bookmark base64, Android SAF URI, or test token).
    pub bookmark: String,
    pub name: String,
    pub is_dir: bool,
    /// Directly openable filesystem path (Apple, desktop, `exact test`).
    pub path: Option<PathBuf>,
    /// Detached open file descriptor (Android SAF `ContentResolver.openFileDescriptor().detachFd()`).
    /// When `Some(fd)`, ownership of a valid OS file descriptor transfers to the caller so
    /// session teardown and cancelled requests can close it safely.
    pub fd: Option<i32>,
}

/// Kind of filesystem change event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum FileChangeKind {
    Created = 1,
    Modified = 2,
    Removed = 3,
    Renamed = 4,
    Rescan = 5,
}

/// One filesystem change delivered to a library watching a file or folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileChange {
    pub watch_id: u64,
    pub kind: FileChangeKind,
    pub path: PathBuf,
}

/// Typed file-service error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileError {
    pub code: &'static str,
    pub message: String,
}

impl FileError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for FileError {}

/// Platform-specific reader for bundled app assets (e.g. Android `AssetManager` or filesystem).
pub trait AssetBackend: Send + Sync {
    fn read_asset(&self, rel_path: &str) -> Result<Vec<u8>, FileError>;
}

/// Default asset backend reading safely beneath an `assets` directory (rejecting traversal).
pub struct DirAssetBackend {
    root: Option<PathBuf>,
}

impl DirAssetBackend {
    pub fn new(root: Option<PathBuf>) -> Self {
        Self { root }
    }
}

impl AssetBackend for DirAssetBackend {
    fn read_asset(&self, rel_path: &str) -> Result<Vec<u8>, FileError> {
        let root = self.root.as_ref().ok_or_else(|| {
            FileError::new("E_UNAVAILABLE", "this app has no bundled assets directory")
        })?;
        let target = safe_join(root, rel_path)?;
        fs::read(&target).map_err(|e| {
            let code = if e.kind() == std::io::ErrorKind::NotFound {
                "E_NOT_FOUND"
            } else {
                "E_IO"
            };
            FileError::new(code, format!("read asset `{rel_path}`: {e}"))
        })
    }
}

/// Platform-specific picker and persistent security-scoped / SAF bookmark backend.
pub trait PickedBackend: Send + Sync {
    fn pick(&self, request: &PickRequest) -> Result<Vec<PickedItem>, FileError>;
    fn pick_for(
        &self,
        _opening: u64,
        _request_id: u64,
        request: &PickRequest,
    ) -> Result<Vec<PickedItem>, FileError> {
        self.pick(request)
    }
    fn cancel_pick(&self, _opening: u64, _request_id: u64) {}
    fn cancel_opening(&self, _opening: u64) {}
    fn open_picked(&self, bookmark: &str, writable: bool) -> Result<PickedItem, FileError>;
    fn release_picked(&self, lease_id: u64);
}

/// Fallback picker backend when a host has not attached a UI document picker.
pub struct UnsupportedPicker {
    reason: String,
}

impl UnsupportedPicker {
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
        }
    }
}

impl PickedBackend for UnsupportedPicker {
    fn pick(&self, _: &PickRequest) -> Result<Vec<PickedItem>, FileError> {
        Err(FileError::new("E_UNSUPPORTED", self.reason.clone()))
    }
    fn open_picked(&self, _: &str, _: bool) -> Result<PickedItem, FileError> {
        Err(FileError::new("E_UNSUPPORTED", self.reason.clone()))
    }
    fn release_picked(&self, _: u64) {}
}

/// Joins a relative path under `root`, refusing absolute paths, `..`, NULs, and backslashes.
pub fn safe_join(root: &Path, rel: &str) -> Result<PathBuf, FileError> {
    if rel.is_empty() || rel.contains('\0') || rel.contains('\\') {
        return Err(FileError::new(
            "E_INVALID",
            format!("invalid relative path `{rel}`"),
        ));
    }
    let path = Path::new(rel);
    let mut out = root.to_path_buf();
    let mut depth = 0usize;
    for comp in path.components() {
        match comp {
            Component::Normal(part) => {
                out.push(part);
                depth += 1;
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(FileError::new(
                    "E_INVALID",
                    format!("path `{rel}` escapes its root"),
                ));
            }
        }
    }
    if depth == 0 {
        return Err(FileError::new("E_INVALID", "path must name an entry"));
    }
    Ok(out)
}

#[cfg(all(
    feature = "watch",
    any(target_os = "linux", target_os = "android", test)
))]
#[derive(Clone, Debug)]
struct WatchEntry {
    path: PathBuf,
    canonical: PathBuf,
    recursive: bool,
}

/// Tracks the union of overlapping watches on a single shared `notify` instance (used on Linux
/// and Android where watcher instances are scarce, B.19). Never downgrades an active recursive
/// watch when a non-recursive watch is added on the same path, and re-watches surviving child
/// paths whenever a parent watch is removed or downgraded.
#[cfg(all(
    feature = "watch",
    any(target_os = "linux", target_os = "android", test)
))]
#[derive(Default)]
struct SharedWatchPlanner {
    applied: BTreeMap<PathBuf, (PathBuf, bool)>,
}

#[cfg(all(
    feature = "watch",
    any(target_os = "linux", target_os = "android", test)
))]
impl SharedWatchPlanner {
    /// Returns `Some((path, recursive))` to pass to `watcher.watch` if `canonical` is new or
    /// needs upgrading from non-recursive to recursive; `None` if already covered.
    fn plan_add(
        &mut self,
        canonical: PathBuf,
        path: PathBuf,
        recursive: bool,
    ) -> Option<(PathBuf, bool)> {
        if let Some((_, cur_rec)) = self.applied.get(&canonical) {
            if *cur_rec || !recursive {
                return None;
            }
        }
        self.applied.insert(canonical, (path.clone(), recursive));
        Some((path, recursive))
    }

    fn rollback_add(&mut self, canonical: &Path, remaining: &BTreeMap<u64, WatchEntry>) {
        let mut need: Option<(PathBuf, bool)> = None;
        for entry in remaining.values() {
            if entry.canonical == canonical {
                need = match need {
                    None => Some((entry.path.clone(), entry.recursive)),
                    Some((p, r)) => Some((p, r || entry.recursive)),
                };
            }
        }
        match need {
            Some(v) => {
                self.applied.insert(canonical.to_path_buf(), v);
            }
            None => {
                self.applied.remove(canonical);
            }
        }
    }

    /// Computes `(unwatch_path, rewatch_list)` after removing one entry whose canonical path was
    /// `removed_canonical`, given the remaining live watches.
    fn plan_remove(
        &mut self,
        removed_canonical: &Path,
        remaining: &BTreeMap<u64, WatchEntry>,
    ) -> (Option<PathBuf>, Vec<(PathBuf, bool)>) {
        let mut desired: BTreeMap<PathBuf, (PathBuf, bool)> = BTreeMap::new();
        for entry in remaining.values() {
            desired
                .entry(entry.canonical.clone())
                .and_modify(|(_, r)| *r |= entry.recursive)
                .or_insert_with(|| (entry.path.clone(), entry.recursive));
        }
        let Some((applied_path, was_rec)) = self.applied.get(removed_canonical).cloned() else {
            return (None, Vec::new());
        };
        let still_same_or_stronger = desired
            .get(removed_canonical)
            .is_some_and(|(_, need_rec)| *need_rec || !was_rec);
        if still_same_or_stronger {
            return (None, Vec::new());
        }
        self.applied.remove(removed_canonical);
        let mut rewatch = Vec::new();
        // Re-watch `removed_canonical` itself if it downgraded from recursive -> non-recursive,
        // plus every surviving descendant watch (because `notify::INotifyWatcher::unwatch` removes
        // subtree descriptors under a recursive root).
        for (canon, (path, rec)) in desired {
            if canon == removed_canonical || (was_rec && canon.starts_with(removed_canonical)) {
                self.applied.insert(canon, (path.clone(), rec));
                rewatch.push((path, rec));
            }
        }
        (Some(applied_path), rewatch)
    }
}

#[cfg(all(feature = "watch", any(target_os = "linux", target_os = "android")))]
struct SharedWatchHub {
    watcher: Option<notify::RecommendedWatcher>,
    entries: Arc<Mutex<BTreeMap<u64, WatchEntry>>>,
    planner: SharedWatchPlanner,
}

/// Per-session file service (P12: owns all watchers and releases them on drop).
pub struct HostFileService {
    folders: AppFolders,
    assets: Arc<dyn AssetBackend>,
    picker: Arc<dyn PickedBackend>,
    #[cfg(all(feature = "watch", not(target_os = "watchos")))]
    on_change: Arc<dyn Fn(FileChange) + Send + Sync>,
    #[cfg(all(feature = "watch", target_os = "watchos"))]
    watches: Mutex<watchos_kqueue::WatchosKqueueHub>,
    #[cfg(all(feature = "watch", any(target_os = "linux", target_os = "android")))]
    watches: Mutex<SharedWatchHub>,
    #[cfg(all(
        feature = "watch",
        not(any(target_os = "watchos", target_os = "linux", target_os = "android"))
    ))]
    watches: Mutex<BTreeMap<u64, notify::RecommendedWatcher>>,
    #[cfg(not(feature = "watch"))]
    watches: Mutex<BTreeMap<u64, ()>>,
    next_watch: Mutex<u64>,
    next_tmp: std::sync::atomic::AtomicU64,
}

impl HostFileService {
    pub fn new(
        folders: AppFolders,
        assets: Arc<dyn AssetBackend>,
        picker: Arc<dyn PickedBackend>,
        on_change: impl Fn(FileChange) + Send + Sync + 'static,
    ) -> Self {
        let on_change: Arc<dyn Fn(FileChange) + Send + Sync> = Arc::new(on_change);
        #[cfg(not(feature = "watch"))]
        let _ = &on_change;
        Self {
            folders,
            assets,
            picker,
            #[cfg(all(feature = "watch", target_os = "watchos"))]
            watches: Mutex::new(watchos_kqueue::WatchosKqueueHub::new(on_change)),
            #[cfg(all(feature = "watch", not(target_os = "watchos")))]
            on_change,
            #[cfg(all(feature = "watch", any(target_os = "linux", target_os = "android")))]
            watches: Mutex::new(SharedWatchHub {
                watcher: None,
                entries: Arc::new(Mutex::new(BTreeMap::new())),
                planner: SharedWatchPlanner::default(),
            }),
            #[cfg(all(
                feature = "watch",
                not(any(target_os = "watchos", target_os = "linux", target_os = "android"))
            ))]
            watches: Mutex::default(),
            #[cfg(not(feature = "watch"))]
            watches: Mutex::default(),
            next_watch: Mutex::new(0),
            next_tmp: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// Returns the app's own folders, creating `data`, `caches`, `temp`, and `shared` if absent.
    pub fn dirs(&self) -> Result<AppFolders, FileError> {
        for dir in [&self.folders.data, &self.folders.caches, &self.folders.temp] {
            fs::create_dir_all(dir)
                .map_err(|e| FileError::new("E_IO", format!("create {}: {e}", dir.display())))?;
        }
        if let Some(shared) = &self.folders.shared {
            fs::create_dir_all(shared)
                .map_err(|e| FileError::new("E_IO", format!("create {}: {e}", shared.display())))?;
        }
        Ok(self.folders.clone())
    }

    pub fn read_asset(&self, rel_path: &str) -> Result<Vec<u8>, FileError> {
        self.assets.read_asset(rel_path)
    }

    pub fn pick(&self, request: &PickRequest) -> Result<Vec<PickedItem>, FileError> {
        self.picker.pick(request)
    }

    pub fn pick_for(
        &self,
        opening: u64,
        request_id: u64,
        request: &PickRequest,
    ) -> Result<Vec<PickedItem>, FileError> {
        self.picker.pick_for(opening, request_id, request)
    }

    pub fn cancel_pick(&self, opening: u64, request_id: u64) {
        self.picker.cancel_pick(opening, request_id);
    }

    pub fn cancel_opening(&self, opening: u64) {
        self.picker.cancel_opening(opening);
    }

    pub fn open_picked(&self, bookmark: &str, writable: bool) -> Result<PickedItem, FileError> {
        self.picker.open_picked(bookmark, writable)
    }

    pub fn release_picked(&self, lease_id: u64) {
        self.picker.release_picked(lease_id);
    }

    /// Starts watching `path`. Linux and Android share one per-session `inotify` watcher
    /// maintaining the exact union of live watches; macOS, iOS, and Windows keep one watcher per
    /// `watch()` call so independent streams never restart or interfere with one another.
    pub fn watch(&self, path: &Path, recursive: bool) -> Result<u64, FileError> {
        #[cfg(all(feature = "watch", target_os = "watchos"))]
        {
            let watch_id = {
                let mut next = self.next_watch.lock().unwrap_or_else(|e| e.into_inner());
                *next += 1;
                *next
            };
            self.watches
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .watch(watch_id, path, recursive)?;
            Ok(watch_id)
        }
        #[cfg(all(feature = "watch", any(target_os = "linux", target_os = "android")))]
        {
            use notify::{Config, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
            let watch_id = {
                let mut next = self.next_watch.lock().unwrap_or_else(|e| e.into_inner());
                *next += 1;
                *next
            };
            let raw_path = path.to_path_buf();
            let canonical = fs::canonicalize(path).unwrap_or_else(|_| raw_path.clone());
            let mut hub = self.watches.lock().unwrap_or_else(|e| e.into_inner());
            if hub.watcher.is_none() {
                let sink = self.on_change.clone();
                let entries_ref = hub.entries.clone();
                let watcher = RecommendedWatcher::new(
                    move |res: notify::Result<notify::Event>| {
                        let snapshot: Vec<(u64, WatchEntry)> = entries_ref
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .iter()
                            .map(|(&id, e)| (id, e.clone()))
                            .collect();
                        match res {
                            Ok(ev) => {
                                let kind = match ev.kind {
                                    EventKind::Create(_) => FileChangeKind::Created,
                                    EventKind::Modify(notify::event::ModifyKind::Name(_)) => {
                                        FileChangeKind::Renamed
                                    }
                                    EventKind::Modify(_) => FileChangeKind::Modified,
                                    EventKind::Remove(_) => FileChangeKind::Removed,
                                    EventKind::Other | EventKind::Any => FileChangeKind::Rescan,
                                    EventKind::Access(_) => return,
                                };
                                if ev.paths.is_empty() {
                                    for (id, entry) in &snapshot {
                                        sink(FileChange {
                                            watch_id: *id,
                                            kind,
                                            path: entry.path.clone(),
                                        });
                                    }
                                } else {
                                    for p in ev.paths {
                                        for (id, entry) in &snapshot {
                                            let matched = if entry.recursive {
                                                p.starts_with(&entry.path)
                                                    || p.starts_with(&entry.canonical)
                                            } else {
                                                p == entry.path
                                                    || p == entry.canonical
                                                    || p.parent() == Some(entry.path.as_path())
                                                    || p.parent() == Some(entry.canonical.as_path())
                                            };
                                            if matched {
                                                sink(FileChange {
                                                    watch_id: *id,
                                                    kind,
                                                    path: p.clone(),
                                                });
                                            }
                                        }
                                    }
                                }
                            }
                            Err(_) => {
                                for (id, entry) in &snapshot {
                                    sink(FileChange {
                                        watch_id: *id,
                                        kind: FileChangeKind::Rescan,
                                        path: entry.path.clone(),
                                    });
                                }
                            }
                        }
                    },
                    Config::default(),
                )
                .map_err(|e| FileError::new("E_IO", format!("start watcher: {e}")))?;
                hub.watcher = Some(watcher);
            }

            hub.entries
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(
                    watch_id,
                    WatchEntry {
                        path: raw_path.clone(),
                        canonical: canonical.clone(),
                        recursive,
                    },
                );
            if let Some((watch_path, rec)) =
                hub.planner.plan_add(canonical.clone(), raw_path, recursive)
            {
                let mode = if rec {
                    RecursiveMode::Recursive
                } else {
                    RecursiveMode::NonRecursive
                };
                if let Err(e) = hub.watcher.as_mut().unwrap().watch(&watch_path, mode) {
                    let mut entries = hub.entries.lock().unwrap_or_else(|e| e.into_inner());
                    entries.remove(&watch_id);
                    hub.planner.rollback_add(&canonical, &entries);
                    return Err(FileError::new(
                        "E_IO",
                        format!("watch {}: {e}", path.display()),
                    ));
                }
            }
            Ok(watch_id)
        }
        #[cfg(all(
            feature = "watch",
            not(any(target_os = "watchos", target_os = "linux", target_os = "android"))
        ))]
        {
            use notify::{Config, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
            let watch_id = {
                let mut next = self.next_watch.lock().unwrap_or_else(|e| e.into_inner());
                *next += 1;
                *next
            };
            let sink = self.on_change.clone();
            let fallback_path = path.to_path_buf();
            let mut watcher = RecommendedWatcher::new(
                move |res: notify::Result<notify::Event>| match res {
                    Ok(ev) => {
                        let kind = match ev.kind {
                            EventKind::Create(_) => FileChangeKind::Created,
                            EventKind::Modify(notify::event::ModifyKind::Name(_)) => {
                                FileChangeKind::Renamed
                            }
                            EventKind::Modify(_) => FileChangeKind::Modified,
                            EventKind::Remove(_) => FileChangeKind::Removed,
                            EventKind::Other | EventKind::Any => FileChangeKind::Rescan,
                            EventKind::Access(_) => return,
                        };
                        if ev.paths.is_empty() {
                            sink(FileChange {
                                watch_id,
                                kind,
                                path: fallback_path.clone(),
                            });
                        } else {
                            for p in ev.paths {
                                sink(FileChange {
                                    watch_id,
                                    kind,
                                    path: p,
                                });
                            }
                        }
                    }
                    Err(_) => {
                        sink(FileChange {
                            watch_id,
                            kind: FileChangeKind::Rescan,
                            path: fallback_path.clone(),
                        });
                    }
                },
                Config::default(),
            )
            .map_err(|e| FileError::new("E_IO", format!("start watcher: {e}")))?;
            let mode = if recursive {
                RecursiveMode::Recursive
            } else {
                RecursiveMode::NonRecursive
            };
            watcher
                .watch(path, mode)
                .map_err(|e| FileError::new("E_IO", format!("watch {}: {e}", path.display())))?;
            self.watches
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(watch_id, watcher);
            Ok(watch_id)
        }
        #[cfg(not(feature = "watch"))]
        {
            let _ = (path, recursive);
            Err(FileError::new(
                "E_UNSUPPORTED",
                "file watching is not linked in this build",
            ))
        }
    }

    pub fn unwatch(&self, watch_id: u64) {
        #[cfg(all(feature = "watch", target_os = "watchos"))]
        {
            self.watches
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .unwatch(watch_id);
        }
        #[cfg(all(feature = "watch", any(target_os = "linux", target_os = "android")))]
        {
            use notify::{RecursiveMode, Watcher};
            let mut hub = self.watches.lock().unwrap_or_else(|e| e.into_inner());
            let (removed, is_empty, unwatch_path, rewatch) = {
                let mut entries = hub.entries.lock().unwrap_or_else(|e| e.into_inner());
                let removed = entries.remove(&watch_id);
                let is_empty = entries.is_empty();
                let (unwatch_path, rewatch) = if let Some(ref entry) = removed {
                    if is_empty {
                        hub.planner.applied.clear();
                        (None, Vec::new())
                    } else {
                        hub.planner.plan_remove(&entry.canonical, &entries)
                    }
                } else {
                    (None, Vec::new())
                };
                (removed, is_empty, unwatch_path, rewatch)
            };
            let _ = removed;
            if is_empty {
                hub.watcher = None;
            } else if let Some(w) = hub.watcher.as_mut() {
                if let Some(p) = unwatch_path {
                    let _ = w.unwatch(&p);
                }
                for (p, rec) in rewatch {
                    let mode = if rec {
                        RecursiveMode::Recursive
                    } else {
                        RecursiveMode::NonRecursive
                    };
                    let _ = w.watch(&p, mode);
                }
            }
        }
        #[cfg(all(
            feature = "watch",
            not(any(target_os = "watchos", target_os = "linux", target_os = "android"))
        ))]
        {
            self.watches
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&watch_id);
        }
        #[cfg(not(feature = "watch"))]
        {
            self.watches
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&watch_id);
        }
    }

    pub fn unwatch_all(&self) {
        #[cfg(all(feature = "watch", target_os = "watchos"))]
        {
            self.watches
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .unwatch_all();
        }
        #[cfg(all(feature = "watch", any(target_os = "linux", target_os = "android")))]
        {
            let mut hub = self.watches.lock().unwrap_or_else(|e| e.into_inner());
            hub.entries
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clear();
            hub.planner.applied.clear();
            hub.watcher = None;
        }
        #[cfg(all(
            feature = "watch",
            not(any(target_os = "watchos", target_os = "linux", target_os = "android"))
        ))]
        {
            self.watches
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clear();
        }
        #[cfg(not(feature = "watch"))]
        {
            self.watches
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clear();
        }
    }

    fn private_root(&self) -> Result<PathBuf, FileError> {
        let root = self.folders.data.join("private");
        fs::create_dir_all(&root)
            .map_err(|e| FileError::new("E_IO", format!("create private store: {e}")))?;
        Ok(root)
    }

    /// Reads an app-private file (mirrors web OPFS `exact_app::files::private::read`).
    pub fn private_read(&self, rel_path: &str) -> Result<Option<Vec<u8>>, FileError> {
        let root = self.private_root()?;
        let path = safe_join(&root, rel_path)?;
        match fs::read(&path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(FileError::new("E_IO", format!("read `{rel_path}`: {e}"))),
        }
    }

    /// Writes an app-private file atomically (mirrors web OPFS `exact_app::files::private::write`).
    pub fn private_write(&self, rel_path: &str, data: &[u8]) -> Result<(), FileError> {
        let root = self.private_root()?;
        let path = safe_join(&root, rel_path)?;
        let parent = path.parent().unwrap_or(&root);
        fs::create_dir_all(parent)
            .map_err(|e| FileError::new("E_IO", format!("mkdir for `{rel_path}`: {e}")))?;
        let seq = self
            .next_tmp
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = parent.join(format!(".exact-tmp-{}-{seq}", std::process::id()));
        if let Err(e) = fs::write(&tmp, data) {
            let _ = fs::remove_file(&tmp);
            return Err(FileError::new("E_IO", format!("write `{rel_path}`: {e}")));
        }
        if let Err(e) = fs::rename(&tmp, &path) {
            let _ = fs::remove_file(&tmp);
            return Err(FileError::new("E_IO", format!("rename `{rel_path}`: {e}")));
        }
        Ok(())
    }

    /// Removes an app-private file (mirrors web OPFS `exact_app::files::private::remove`).
    pub fn private_remove(&self, rel_path: &str) -> Result<(), FileError> {
        let root = self.private_root()?;
        let path = safe_join(&root, rel_path)?;
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(FileError::new("E_IO", format!("remove `{rel_path}`: {e}"))),
        }
    }

    /// Lists entry names in an app-private folder (`""` for root; mirrors web OPFS `list`).
    pub fn private_list(&self, rel_dir: &str) -> Result<Vec<String>, FileError> {
        let root = self.private_root()?;
        let dir = if rel_dir.is_empty() {
            root
        } else {
            safe_join(&root, rel_dir)?
        };
        let mut names = Vec::new();
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(FileError::new("E_IO", format!("list `{rel_dir}`: {e}"))),
        };
        for entry in entries {
            let entry = entry.map_err(|e| FileError::new("E_IO", e.to_string()))?;
            if let Some(name) = entry.file_name().to_str() {
                if !name.starts_with(".exact-tmp-") {
                    names.push(name.to_owned());
                }
            }
        }
        names.sort();
        Ok(names)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn folders_assets_private_files_and_native_watcher_work_end_to_end() {
        let tmp = tempfile::tempdir().unwrap();
        let assets = tmp.path().join("assets");
        fs::create_dir_all(&assets).unwrap();
        fs::write(assets.join("hello.txt"), b"bundled").unwrap();

        let folders = AppFolders {
            data: tmp.path().join("data"),
            caches: tmp.path().join("caches"),
            temp: tmp.path().join("temp"),
            shared: Some(tmp.path().join("shared")),
            assets: Some(assets.clone()),
        };
        let (tx, rx) = mpsc::channel();
        let svc = HostFileService::new(
            folders,
            Arc::new(DirAssetBackend::new(Some(assets))),
            Arc::new(UnsupportedPicker::new("no picker in unit test")),
            move |change| {
                let _ = tx.send(change);
            },
        );

        let dirs = svc.dirs().unwrap();
        assert!(dirs.data.is_dir());
        assert!(dirs.caches.is_dir());
        assert!(dirs.temp.is_dir());
        assert!(dirs.shared.as_ref().unwrap().is_dir());

        // Bundled asset + traversal refusal
        assert_eq!(svc.read_asset("hello.txt").unwrap(), b"bundled");
        assert_eq!(
            svc.read_asset("../escape.txt").unwrap_err().code,
            "E_INVALID"
        );

        // Private store (OPFS-compatible)
        svc.private_write("notes/a.txt", b"one").unwrap();
        assert_eq!(
            svc.private_read("notes/a.txt").unwrap().as_deref(),
            Some(&b"one"[..])
        );
        assert_eq!(svc.private_list("notes").unwrap(), vec!["a.txt"]);
        svc.private_remove("notes/a.txt").unwrap();
        assert_eq!(svc.private_read("notes/a.txt").unwrap(), None);

        // Native OS watcher receives real filesystem event
        let watch_id = svc.watch(&dirs.data, false).unwrap();
        let watched_file = dirs.data.join("watched.txt");
        fs::write(&watched_file, b"changed").unwrap();
        let ev = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("OS file watch event");
        assert_eq!(ev.watch_id, watch_id);
        svc.unwatch(watch_id);
    }

    #[test]
    fn seeded_path_traversal_and_absolute_paths_are_refused() {
        let root = Path::new("/tmp/exact-seeded-root");
        assert!(safe_join(root, "../outside").is_err());
        assert!(safe_join(root, "/etc/passwd").is_err());
        assert!(safe_join(root, "nested/../../escape").is_err());
        assert_eq!(
            safe_join(root, "notes/item.txt").unwrap(),
            root.join("notes/item.txt")
        );
    }

    #[test]
    fn private_write_is_atomic_under_concurrent_readers_and_writers() {
        let tmp = tempfile::tempdir().unwrap();
        let folders = AppFolders {
            data: tmp.path().join("data"),
            caches: tmp.path().join("caches"),
            temp: tmp.path().join("temp"),
            shared: None,
            assets: None,
        };
        let svc = Arc::new(HostFileService::new(
            folders,
            Arc::new(DirAssetBackend::new(None)),
            Arc::new(UnsupportedPicker::new("none")),
            |_| {},
        ));
        let size = 65_536usize;
        svc.private_write("shared.bin", &vec![b'A'; size]).unwrap();

        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut threads = Vec::new();
        for fill in [b'A', b'B', b'C', b'D'] {
            let svc = svc.clone();
            let payload = vec![fill; size];
            threads.push(std::thread::spawn(move || {
                for _ in 0..40 {
                    svc.private_write("shared.bin", &payload).unwrap();
                }
            }));
        }
        let mut readers = Vec::new();
        for _ in 0..2 {
            let svc = svc.clone();
            let done = done.clone();
            readers.push(std::thread::spawn(move || {
                let mut reads = 0usize;
                while !done.load(std::sync::atomic::Ordering::Relaxed) || reads < 10 {
                    if let Some(bytes) = svc.private_read("shared.bin").unwrap() {
                        reads += 1;
                        assert_eq!(
                            bytes.len(),
                            size,
                            "non-atomic write exposed truncated private file ({} bytes)",
                            bytes.len()
                        );
                        let first = bytes[0];
                        assert!(
                            bytes.iter().all(|&b| b == first),
                            "non-atomic write exposed torn private file bytes"
                        );
                    }
                }
            }));
        }
        for t in threads {
            t.join().unwrap();
        }
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        for r in readers {
            r.join().unwrap();
        }
        let listed = svc.private_list("").unwrap();
        assert_eq!(listed, vec!["shared.bin"]);
    }

    #[test]
    fn b19_overlapping_watches_preserve_recursion_and_child_watches_on_unwatch() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let sub = root.join("sub");
        let deep = sub.join("deep");
        fs::create_dir_all(&deep).unwrap();

        let folders = AppFolders {
            data: tmp.path().join("data"),
            caches: tmp.path().join("caches"),
            temp: tmp.path().join("temp"),
            shared: None,
            assets: None,
        };
        let (tx, rx) = mpsc::channel();
        let svc = HostFileService::new(
            folders,
            Arc::new(DirAssetBackend::new(None)),
            Arc::new(UnsupportedPicker::new("none")),
            move |change| {
                let _ = tx.send(change);
            },
        );

        // 1. Recursive watch on `root`, then non-recursive watch on the SAME `root`:
        // the second non-recursive watch MUST NOT downgrade the recursive watch!
        let rec_id = svc.watch(&root, true).unwrap();
        let nonrec_id = svc.watch(&root, false).unwrap();
        std::thread::sleep(Duration::from_millis(80));
        while rx.try_recv().is_ok() {}
        fs::write(deep.join("nested.txt"), b"nested").unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        let mut saw_rec = false;
        while std::time::Instant::now() < deadline {
            if let Ok(ev) = rx.recv_timeout(Duration::from_millis(100)) {
                if ev.watch_id == rec_id && ev.path.ends_with("nested.txt") {
                    saw_rec = true;
                    break;
                }
            }
        }
        assert!(
            saw_rec,
            "adding non-recursive watch on same path downgraded active recursive watch"
        );
        svc.unwatch(nonrec_id);

        // 2. Child watch on `sub` alongside recursive parent watch on `root`:
        // unwatching `root` MUST NOT break the live watch on `sub`!
        let child_id = svc.watch(&sub, false).unwrap();
        svc.unwatch(rec_id);
        std::thread::sleep(Duration::from_millis(80));
        while rx.try_recv().is_ok() {}
        fs::write(sub.join("child.txt"), b"child").unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        let mut saw_child = false;
        while std::time::Instant::now() < deadline {
            if let Ok(ev) = rx.recv_timeout(Duration::from_millis(100)) {
                if ev.watch_id == child_id && ev.path.ends_with("child.txt") {
                    saw_child = true;
                    break;
                }
            }
        }
        assert!(
            saw_child,
            "unwatching parent recursive folder broke surviving child watch"
        );
        svc.unwatch(child_id);
    }

    #[test]
    fn b19_shared_watch_planner_keeps_union_and_rewatches_children_on_unwatch() {
        let mut planner = SharedWatchPlanner::default();
        let mut entries = BTreeMap::new();
        let root = PathBuf::from("/tmp/root");
        let sub = PathBuf::from("/tmp/root/sub");

        // 1. Add recursive watch on `root`.
        entries.insert(
            1,
            WatchEntry {
                path: root.clone(),
                canonical: root.clone(),
                recursive: true,
            },
        );
        assert_eq!(
            planner.plan_add(root.clone(), root.clone(), true),
            Some((root.clone(), true))
        );

        // 2. Adding non-recursive watch on same `root` must NOT downgrade recursive watch.
        entries.insert(
            2,
            WatchEntry {
                path: root.clone(),
                canonical: root.clone(),
                recursive: false,
            },
        );
        assert_eq!(planner.plan_add(root.clone(), root.clone(), false), None);

        // 3. Add non-recursive child watch on `root/sub`.
        entries.insert(
            3,
            WatchEntry {
                path: sub.clone(),
                canonical: sub.clone(),
                recursive: false,
            },
        );
        assert_eq!(
            planner.plan_add(sub.clone(), sub.clone(), false),
            Some((sub.clone(), false))
        );

        // 4. Removing recursive `root` watch while non-recursive `root` and `root/sub` survive
        //    must unwatch `root`, re-watch `root` non-recursively, AND re-watch `root/sub`!
        entries.remove(&1);
        let (unwatch, rewatch) = planner.plan_remove(&root, &entries);
        assert_eq!(unwatch, Some(root.clone()));
        assert!(rewatch.contains(&(root.clone(), false)));
        assert!(rewatch.contains(&(sub.clone(), false)));

        // 5. Rollback restores previous applied state if watcher.watch fails.
        let other = PathBuf::from("/tmp/other");
        assert_eq!(
            planner.plan_add(other.clone(), other.clone(), true),
            Some((other.clone(), true))
        );
        planner.rollback_add(&other, &entries);
        assert!(!planner.applied.contains_key(&other));
    }
}
