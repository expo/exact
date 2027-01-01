//! One FSEvents stream for the app tree. A batch leaves at most one scan pending.

use super::Input;
use std::{
    ffi::{c_char, c_void, CStr, CString, OsStr},
    io::{self, Read, Write},
    os::unix::{ffi::OsStrExt, net::UnixStream},
    path::{Path, PathBuf},
    ptr,
    sync::Arc,
    time::Duration,
};

pub(super) struct Events {
    stream: Handle,
    pending: UnixStream,
}

struct Wake {
    app: PathBuf,
    sender: UnixStream,
}

impl Events {
    pub(super) fn start(app: &Path) -> Option<Self> {
        let app = app.canonicalize().ok()?;
        let path = CString::new(app.as_os_str().as_bytes()).ok()?;
        let (sender, pending) = UnixStream::pair().ok()?;
        sender.set_nonblocking(true).ok()?;
        pending.set_nonblocking(true).ok()?;
        // The stream retains its paths and context. A callback already queued at
        // shutdown can finish after the receiver has gone away.
        unsafe {
            let string = CFStringCreateWithFileSystemRepresentation(ptr::null(), path.as_ptr());
            if string.is_null() {
                return None;
            }
            let paths = CFArrayCreate(ptr::null(), &string, 1, &kCFTypeArrayCallBacks);
            CFRelease(string);
            if paths.is_null() {
                return None;
            }
            let wake = Arc::new(Wake { app, sender });
            let context = Context {
                version: 0,
                info: Arc::into_raw(wake).cast(),
                retain,
                release,
                description: ptr::null(),
            };
            const NO_DEFER: u32 = 2;
            const FILE_EVENTS: u32 = 16;
            let stream = FSEventStreamCreate(
                ptr::null(),
                changed,
                &context,
                paths,
                u64::MAX,
                0.01,
                NO_DEFER | FILE_EVENTS,
            );
            release(context.info);
            CFRelease(paths);
            if stream.is_null() {
                return None;
            }
            FSEventStreamSetDispatchQueue(stream, dispatch_get_global_queue(0, 0));
            if FSEventStreamStart(stream) == 0 {
                FSEventStreamInvalidate(stream);
                FSEventStreamRelease(stream);
                return None;
            }
            Some(Self { stream, pending })
        }
    }

    pub(super) fn wait(&self, delay: Duration, interactive: bool) -> io::Result<Input> {
        use rustix::event::{poll, PollFd, PollFlags};
        let stdin = io::stdin();
        let mut fds = [
            PollFd::new(&self.pending, PollFlags::IN),
            PollFd::new(&stdin, PollFlags::IN),
        ];
        let count = if interactive { 2 } else { 1 };
        if poll(&mut fds[..count], Some(&delay.try_into().unwrap()))? == 0 {
            return Ok(Input::Timeout);
        }
        let keys = fds[1].revents();
        if keys.contains(PollFlags::IN) {
            // Read only the key that poll saw. A buffered read can hide the next one.
            let mut byte = [0];
            return Ok(match rustix::io::read(stdin, &mut byte) {
                Ok(0) => Input::Timeout,
                Ok(_) => Input::Key(byte[0]),
                Err(_) => Input::Closed,
            });
        }
        if !keys.is_empty() {
            return Ok(Input::Closed);
        }
        // Saves during a build need only one more scan.
        match (&self.pending).read(&mut [0; 4096])? {
            0 => Err(io::ErrorKind::UnexpectedEof.into()),
            _ => Ok(Input::Saved),
        }
    }
}

impl Drop for Events {
    fn drop(&mut self) {
        unsafe {
            FSEventStreamStop(self.stream);
            FSEventStreamInvalidate(self.stream);
            FSEventStreamRelease(self.stream);
        }
    }
}

unsafe extern "C" fn retain(info: Handle) -> Handle {
    unsafe { Arc::increment_strong_count(info.cast::<Wake>()) };
    info
}

unsafe extern "C" fn release(info: Handle) {
    unsafe { Arc::decrement_strong_count(info.cast::<Wake>()) };
}

unsafe extern "C" fn changed(
    _: Handle,
    info: Handle,
    count: usize,
    paths: *const *const c_char,
    flags: *const u32,
    _: *const u64,
) {
    let wake = unsafe { &*info.cast::<Wake>() };
    // Without UseCFTypes each path is a C string valid for this callback.
    for i in 0..count {
        let path = unsafe { CStr::from_ptr(*paths.add(i)) };
        let path = Path::new(OsStr::from_bytes(path.to_bytes()));
        let flags = unsafe { *flags.add(i) };
        const MUST_SCAN_SUBDIRS: u32 = 1;
        if flags & MUST_SCAN_SUBDIRS != 0 || saved(&wake.app, path) {
            let _ = (&wake.sender).write(&[1]);
            break;
        }
    }
}

fn saved(app: &Path, path: &Path) -> bool {
    let Ok(relative) = path.strip_prefix(app) else {
        return false;
    };
    relative.iter().all(|name| name.to_str().is_some_and(super::listed))
        && !relative.as_os_str().as_bytes().ends_with(b"~")
        // Editors can move the old file away before writing the new one.
        && path.symlink_metadata().is_ok()
}

type Handle = *const c_void;
type Callback =
    unsafe extern "C" fn(Handle, Handle, usize, *const *const c_char, *const u32, *const u64);

#[repr(C)]
struct Context {
    version: isize,
    info: Handle,
    retain: unsafe extern "C" fn(Handle) -> Handle,
    release: unsafe extern "C" fn(Handle),
    description: Handle,
}

#[link(name = "CoreFoundation", kind = "framework")]
#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    static kCFTypeArrayCallBacks: u8;
    fn CFStringCreateWithFileSystemRepresentation(allocator: Handle, path: *const c_char)
        -> Handle;
    fn CFArrayCreate(
        allocator: Handle,
        values: *const Handle,
        count: isize,
        callbacks: *const u8,
    ) -> Handle;
    fn CFRelease(value: Handle);
    fn dispatch_get_global_queue(priority: isize, flags: usize) -> Handle;
    fn FSEventStreamCreate(
        allocator: Handle,
        callback: Callback,
        context: *const Context,
        paths: Handle,
        since: u64,
        latency: f64,
        flags: u32,
    ) -> Handle;
    fn FSEventStreamSetDispatchQueue(stream: Handle, queue: Handle);
    fn FSEventStreamStart(stream: Handle) -> u8;
    fn FSEventStreamStop(stream: Handle);
    fn FSEventStreamInvalidate(stream: Handle);
    fn FSEventStreamRelease(stream: Handle);
}
