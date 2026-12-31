//! Native Darwin `kqueue` (`EVFILT_VNODE`) file watcher for watchOS (LLP 1279 step 5d, P12).
//!
//! `notify`'s `RecommendedWatcher` selects `KqueueWatcher` on `ios` and falls back to a 30-second
//! `PollWatcher` on `watchos`. This per-session watcher uses watchOS's kernel `kqueue` directly
//! with `O_EVTONLY | O_CLOEXEC` and `EVFILT_USER` wake for immediate change delivery without
//! polling or global mutable state.

use crate::{FileChange, FileChangeKind, FileError};
use std::collections::BTreeMap;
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
}

#[derive(Default)]
struct Shared {
    closed: bool,
    by_fd: BTreeMap<RawFd, WatchedFd>,
    by_watch: BTreeMap<u64, Vec<RawFd>>,
}

pub(crate) struct WatchosKqueueHub {
    kq: RawFd,
    shared: Arc<Mutex<Shared>>,
    thread: Option<JoinHandle<()>>,
    sink: Arc<dyn Fn(FileChange) + Send + Sync>,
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
        self.kq = kq;
        self.shared.lock().unwrap_or_else(|e| e.into_inner()).closed = false;

        let shared = self.shared.clone();
        let sink = self.sink.clone();
        let handle = std::thread::Builder::new()
            .name("exact-watchos-files".into())
            .spawn(move || run_loop(kq, shared, sink))
            .map_err(|e| FileError::new("E_IO", format!("spawn watchos file watcher: {e}")))?;
        self.thread = Some(handle);
        Ok(kq)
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
        for p in &paths {
            match Self::open_evtonly(p) {
                Ok(fd) => fds.push((fd, p.clone())),
                Err(err) => {
                    for (open_fd, _) in fds {
                        unsafe { libc::close(open_fd) };
                    }
                    return Err(err);
                }
            }
        }
        {
            let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            let mut id_fds = Vec::with_capacity(fds.len());
            for (fd, p) in &fds {
                guard.by_fd.insert(
                    *fd,
                    WatchedFd {
                        watch_id,
                        path: p.clone(),
                    },
                );
                id_fds.push(*fd);
            }
            guard.by_watch.insert(watch_id, id_fds);
        }
        for (fd, _) in &fds {
            let ev = libc::kevent {
                ident: *fd as usize,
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
        Ok(())
    }

    pub(crate) fn unwatch(&mut self, watch_id: u64) {
        let fds = {
            let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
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
        {
            let guard = shared.lock().unwrap_or_else(|e| e.into_inner());
            for ev in &events[..n as usize] {
                if ev.filter != libc::EVFILT_VNODE {
                    continue;
                }
                let fd = ev.ident as RawFd;
                let Some(info) = guard.by_fd.get(&fd) else {
                    continue;
                };
                let kind = if ev.fflags & libc::NOTE_DELETE != 0 {
                    FileChangeKind::Removed
                } else if ev.fflags & libc::NOTE_RENAME != 0 {
                    FileChangeKind::Renamed
                } else {
                    FileChangeKind::Modified
                };
                batch.push(FileChange {
                    watch_id: info.watch_id,
                    kind,
                    path: info.path.clone(),
                });
            }
        }
        for change in batch {
            sink(change);
        }
    }
}
