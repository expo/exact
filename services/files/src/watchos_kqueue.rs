//! Native Darwin `kqueue` (`EVFILT_VNODE`) file watcher for watchOS (LLP 1279 step 5d, P12).
//!
//! `notify`'s `RecommendedWatcher` selects `KqueueWatcher` on `ios` and falls back to a 30-second
//! `PollWatcher` on `watchos`. This per-session watcher uses watchOS's kernel `kqueue` directly
//! with `O_EVTONLY | O_CLOEXEC` and `EVFILT_USER` wake for immediate change delivery without
//! polling or global mutable state.

use crate::{FileChange, FileChangeKind, FileError};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::CString;
use std::os::fd::RawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

const WAKE_IDENT: usize = 0;

struct WatchedFd {
    watch_id: u64,
    path: PathBuf,
    recursive: bool,
    is_root: bool,
}

#[derive(Default)]
struct Shared {
    closed: bool,
    by_fd: BTreeMap<RawFd, WatchedFd>,
    by_watch: BTreeMap<u64, Vec<RawFd>>,
    paths_by_watch: BTreeMap<u64, BTreeSet<PathBuf>>,
}

pub(crate) struct WatchosKqueueHub {
    kq: RawFd,
    shared: Arc<Mutex<Shared>>,
    thread: Option<JoinHandle<()>>,
    sink: Arc<dyn Fn(FileChange) + Send + Sync>,
}

fn open_evtonly(path: &Path) -> Result<RawFd, FileError> {
    let cpath = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| FileError::new("E_INVALID", "watch path contains NUL"))?;
    // SAFETY: valid NUL-terminated path; `O_EVTONLY` watches vnodes without holding unmount.
    let fd = unsafe { libc::open(cpath.as_ptr(), libc::O_EVTONLY | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(FileError::new(
            "E_IO",
            format!(
                "watch {}: {}",
                path.display(),
                std::io::Error::last_os_error()
            ),
        ));
    }
    Ok(fd)
}

fn register_vnode(kq: RawFd, fd: RawFd) {
    let ev = libc::kevent {
        ident: fd as usize,
        filter: libc::EVFILT_VNODE,
        flags: libc::EV_ADD | libc::EV_ENABLE | libc::EV_CLEAR,
        fflags: libc::NOTE_WRITE
            | libc::NOTE_DELETE
            | libc::NOTE_RENAME
            | libc::NOTE_EXTEND
            | libc::NOTE_ATTRIB
            | libc::NOTE_LINK
            | libc::NOTE_REVOKE,
        data: 0,
        udata: ptr::null_mut(),
    };
    // SAFETY: `kq` and `fd` are live open descriptors.
    unsafe { libc::kevent(kq, &ev, 1, ptr::null_mut(), 0, ptr::null()) };
}

impl WatchosKqueueHub {
    pub(crate) fn new(sink: Arc<dyn Fn(FileChange) + Send + Sync>) -> Self {
        Self {
            kq: -1,
            shared: Arc::new(Mutex::new(Shared::default())),
            thread: None,
            sink,
        }
    }

    fn ensure_started(&mut self) -> Result<RawFd, FileError> {
        self.ensure_started_with(|work| {
            std::thread::Builder::new()
                .name("exact-watchos-files".into())
                .spawn(work)
        })
    }

    fn ensure_started_with(
        &mut self,
        spawn: impl FnOnce(Box<dyn FnOnce() + Send + 'static>) -> std::io::Result<JoinHandle<()>>,
    ) -> Result<RawFd, FileError> {
        if self.kq >= 0 {
            return Ok(self.kq);
        }
        // SAFETY: standard Darwin `kqueue()` and `EVFILT_USER` setup.
        let kq = unsafe { libc::kqueue() };
        if kq < 0 {
            return Err(FileError::new(
                "E_IO",
                format!("kqueue failed: {}", std::io::Error::last_os_error()),
            ));
        }
        let flags = unsafe { libc::fcntl(kq, libc::F_GETFD) };
        if flags >= 0 {
            unsafe { libc::fcntl(kq, libc::F_SETFD, flags | libc::FD_CLOEXEC) };
        }
        let reg = libc::kevent {
            ident: WAKE_IDENT,
            filter: libc::EVFILT_USER,
            flags: libc::EV_ADD | libc::EV_CLEAR,
            fflags: 0,
            data: 0,
            udata: ptr::null_mut(),
        };
        unsafe { libc::kevent(kq, &reg, 1, ptr::null_mut(), 0, ptr::null()) };
        self.shared.lock().unwrap_or_else(|e| e.into_inner()).closed = false;

        let shared = self.shared.clone();
        let sink = self.sink.clone();
        match spawn(Box::new(move || run_loop(kq, shared, sink))) {
            Ok(handle) => {
                self.kq = kq;
                self.thread = Some(handle);
                Ok(kq)
            }
            Err(e) => {
                // Close `kq` immediately so failed thread creation never leaks a descriptor.
                unsafe { libc::close(kq) };
                Err(FileError::new(
                    "E_IO",
                    format!("spawn watchos file watcher: {e}"),
                ))
            }
        }
    }

    pub(crate) fn watch(
        &mut self,
        watch_id: u64,
        path: &Path,
        recursive: bool,
    ) -> Result<(), FileError> {
        let kq = self.ensure_started()?;
        let mut paths = vec![path.to_path_buf()];
        if recursive && path.is_dir() {
            collect_subdirs(path, &mut paths);
        }
        let mut fds = Vec::with_capacity(paths.len());
        for (idx, p) in paths.iter().enumerate() {
            match open_evtonly(p) {
                Ok(fd) => fds.push((fd, p.clone(), idx == 0)),
                Err(err) => {
                    for (open_fd, _, _) in fds {
                        unsafe { libc::close(open_fd) };
                    }
                    return Err(err);
                }
            }
        }
        {
            let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            let mut id_fds = Vec::with_capacity(fds.len());
            let mut id_paths = BTreeSet::new();
            for (fd, p, is_root) in &fds {
                guard.by_fd.insert(
                    *fd,
                    WatchedFd {
                        watch_id,
                        path: p.clone(),
                        recursive,
                        is_root: *is_root,
                    },
                );
                id_fds.push(*fd);
                id_paths.insert(p.clone());
            }
            guard.by_watch.insert(watch_id, id_fds);
            guard.paths_by_watch.insert(watch_id, id_paths);
        }
        for (fd, _, _) in &fds {
            register_vnode(kq, *fd);
        }
        Ok(())
    }

    #[cfg_attr(not(target_os = "watchos"), allow(dead_code))]
    pub(crate) fn unwatch(&mut self, watch_id: u64) {
        let fds = {
            let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            guard.paths_by_watch.remove(&watch_id);
            let fds = guard.by_watch.remove(&watch_id).unwrap_or_default();
            for fd in &fds {
                guard.by_fd.remove(fd);
            }
            fds
        };
        for fd in fds {
            unsafe { libc::close(fd) };
        }
        let empty = self
            .shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .by_watch
            .is_empty();
        if empty {
            self.stop_thread();
        }
    }

    pub(crate) fn unwatch_all(&mut self) {
        let fds: Vec<RawFd> = {
            let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            guard.by_watch.clear();
            guard.paths_by_watch.clear();
            let list: Vec<RawFd> = guard.by_fd.keys().copied().collect();
            guard.by_fd.clear();
            list
        };
        for fd in fds {
            unsafe { libc::close(fd) };
        }
        self.stop_thread();
    }

    fn stop_thread(&mut self) {
        if self.kq < 0 {
            return;
        }
        self.shared.lock().unwrap_or_else(|e| e.into_inner()).closed = true;
        let trig = libc::kevent {
            ident: WAKE_IDENT,
            filter: libc::EVFILT_USER,
            flags: 0,
            fflags: libc::NOTE_TRIGGER,
            data: 0,
            udata: ptr::null_mut(),
        };
        unsafe { libc::kevent(self.kq, &trig, 1, ptr::null_mut(), 0, ptr::null()) };
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
        unsafe { libc::close(self.kq) };
        self.kq = -1;
    }
}

impl Drop for WatchosKqueueHub {
    fn drop(&mut self) {
        self.unwatch_all();
    }
}

fn collect_subdirs(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(root) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            out.push(p.clone());
            collect_subdirs(&p, out);
        }
    }
}

fn watch_new_subdirs(
    kq: RawFd,
    shared: &Arc<Mutex<Shared>>,
    watch_id: u64,
    dir: &Path,
    batch: &mut Vec<FileChange>,
) {
    let mut found = Vec::new();
    collect_subdirs(dir, &mut found);
    if found.is_empty() {
        return;
    }
    let missing: Vec<PathBuf> = {
        let guard = shared.lock().unwrap_or_else(|e| e.into_inner());
        if guard.closed {
            return;
        }
        let Some(known) = guard.paths_by_watch.get(&watch_id) else {
            return;
        };
        found.into_iter().filter(|p| !known.contains(p)).collect()
    };
    for sub in missing {
        let Ok(fd) = open_evtonly(&sub) else {
            continue;
        };
        let inserted = {
            let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
            if guard.closed || !guard.by_watch.contains_key(&watch_id) {
                false
            } else if guard
                .paths_by_watch
                .entry(watch_id)
                .or_default()
                .insert(sub.clone())
            {
                guard.by_fd.insert(
                    fd,
                    WatchedFd {
                        watch_id,
                        path: sub.clone(),
                        recursive: true,
                        is_root: false,
                    },
                );
                guard.by_watch.entry(watch_id).or_default().push(fd);
                true
            } else {
                false
            }
        };
        if inserted {
            register_vnode(kq, fd);
            batch.push(FileChange {
                watch_id,
                kind: FileChangeKind::Created,
                path: sub,
            });
        } else {
            unsafe { libc::close(fd) };
        }
    }
}

fn run_loop(kq: RawFd, shared: Arc<Mutex<Shared>>, sink: Arc<dyn Fn(FileChange) + Send + Sync>) {
    let mut events = [libc::kevent {
        ident: 0,
        filter: 0,
        flags: 0,
        fflags: 0,
        data: 0,
        udata: ptr::null_mut(),
    }; 16];
    loop {
        if shared.lock().unwrap_or_else(|e| e.into_inner()).closed {
            break;
        }
        // SAFETY: `kq` stays open until after this thread exits and joins.
        let n = unsafe {
            libc::kevent(
                kq,
                ptr::null(),
                0,
                events.as_mut_ptr(),
                events.len() as i32,
                ptr::null(),
            )
        };
        if n < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        if shared.lock().unwrap_or_else(|e| e.into_inner()).closed {
            break;
        }
        let mut batch = Vec::new();
        let mut rescans: Vec<(u64, PathBuf)> = Vec::new();
        let mut closed_fds: Vec<RawFd> = Vec::new();
        {
            let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
            for ev in &events[..n as usize] {
                if ev.filter != libc::EVFILT_VNODE {
                    continue;
                }
                let fd = ev.ident as RawFd;
                let Some((watch_id, path, recursive, is_root)) = guard
                    .by_fd
                    .get(&fd)
                    .map(|i| (i.watch_id, i.path.clone(), i.recursive, i.is_root))
                else {
                    continue;
                };
                let kind = if ev.fflags & libc::NOTE_DELETE != 0 {
                    FileChangeKind::Removed
                } else if ev.fflags & libc::NOTE_RENAME != 0 {
                    FileChangeKind::Renamed
                } else {
                    FileChangeKind::Modified
                };
                if recursive
                    && (ev.fflags & (libc::NOTE_WRITE | libc::NOTE_EXTEND | libc::NOTE_LINK) != 0)
                {
                    rescans.push((watch_id, path.clone()));
                }
                if !is_root && (ev.fflags & libc::NOTE_DELETE != 0) {
                    guard.by_fd.remove(&fd);
                    if let Some(list) = guard.by_watch.get_mut(&watch_id) {
                        list.retain(|&f| f != fd);
                    }
                    if let Some(set) = guard.paths_by_watch.get_mut(&watch_id) {
                        set.remove(&path);
                    }
                    closed_fds.push(fd);
                }
                batch.push(FileChange {
                    watch_id,
                    kind,
                    path,
                });
            }
        }
        for fd in closed_fds {
            unsafe { libc::close(fd) };
        }
        for (watch_id, dir) in rescans {
            watch_new_subdirs(kq, &shared, watch_id, &dir, &mut batch);
        }
        for change in batch {
            sink(change);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    #[test]
    fn b20_new_subdir_under_recursive_watch_is_watched() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let mut hub = WatchosKqueueHub::new(Arc::new(move |ev| {
            let _ = tx.send(ev);
        }));
        hub.watch(1, dir.path(), true).unwrap();

        let sub = dir.path().join("newly_created_dir");
        std::fs::create_dir(&sub).unwrap();
        std::thread::sleep(Duration::from_millis(80));
        while rx.try_recv().is_ok() {}

        std::fs::write(sub.join("deep.txt"), b"hello").unwrap();
        let deadline = Instant::now() + Duration::from_millis(500);
        let mut saw_sub = false;
        while Instant::now() < deadline {
            if let Ok(ev) = rx.recv_timeout(Duration::from_millis(50)) {
                if ev.path == sub || ev.path.starts_with(&sub) {
                    saw_sub = true;
                    break;
                }
            }
        }
        hub.unwatch_all();
        assert!(
            saw_sub,
            "new subdirectory `{}` created under recursive watch must be watched",
            sub.display()
        );
    }

    #[test]
    fn b20_failed_thread_spawn_closes_kqueue_fd() {
        let mut hub = WatchosKqueueHub::new(Arc::new(|_| {}));
        // Reserve the next available fd slot by probing before and after a failed spawn.
        let probe = unsafe { libc::dup(0) };
        assert!(probe >= 0);
        unsafe { libc::close(probe) };

        let err = hub
            .ensure_started_with(|_| Err(std::io::Error::other("injected spawn failure")))
            .expect_err("failed thread spawn must return an error");
        assert_eq!(err.code, "E_IO");
        assert_eq!(hub.kq, -1, "hub.kq must stay -1 on spawn failure");

        // If `kq` had leaked, `probe` (the lowest free fd) would still be open!
        let next = unsafe { libc::dup(0) };
        assert!(next >= 0);
        unsafe { libc::close(next) };
        assert_eq!(
            next, probe,
            "kqueue descriptor leaked on thread spawn failure (expected next fd {probe}, got {next})"
        );
    }
}
