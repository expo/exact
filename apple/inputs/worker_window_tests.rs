//! A window on main whose engine runs off main, for the tests of what answers its sources.
use super::*;
use exact_apple_session::mac_calls::{exact_mac_calls_close, exact_mac_calls_start};
use std::{
    sync::mpsc::{channel, Receiver, Sender},
    time::{Duration, Instant},
};

pub const LIMIT: Duration = Duration::from_secs(10);

unsafe extern "C" fn measure(
    _: *const u8,
    len: usize,
    size: f32,
    _: f32,
    out: *mut exact_scene::Metrics,
) {
    *out = exact_scene::Metrics {
        width: len as f32 * size * 0.5,
        height: size * 1.2,
        baseline: size * 0.8,
    };
}

unsafe extern "C" fn wake(context: *mut c_void) {
    let _ = (*context.cast::<Sender<()>>()).send(());
}

unsafe extern "C" fn notify(context: *mut c_void, _refused: bool) {
    wake(context);
}

unsafe extern "C" fn release(context: *mut c_void) {
    drop(Box::from_raw(context.cast::<Sender<()>>()));
}

/// The window's session and its worker. Both wake the same turn of main.
pub struct Window {
    session: *mut c_void,
    pub calls: *mut c_void,
    wakes: Receiver<()>,
}

impl Window {
    pub fn open(source: &str) -> Self {
        let plan = contract::compile(source).unwrap().encode();
        let (send, wakes) = channel::<()>();
        let context = || Box::into_raw(Box::new(send.clone())).cast();
        unsafe {
            let session = exact_worker_create_inputs(
                plan.as_ptr(),
                plan.len(),
                1,
                390.,
                700.,
                16.,
                Some(measure),
                ptr::null_mut(),
            );
            exact_worker_set_wake(session, context(), Some(wake), Some(release));
            let (data, length) = (plan.as_ptr(), plan.len());
            let none = ptr::null();
            let calls = exact_mac_calls_start(
                data,
                length,
                none,
                0,
                ptr::null(),
                context(),
                notify,
                release,
            );
            assert!(!calls.is_null());
            Self {
                session,
                calls,
                wakes,
            }
        }
    }

    /// Turn main as `SessionView.take` does, until `shown` is on the screen.
    pub fn until(&self, shown: &str) -> Box<exact_scene::Revision> {
        let end = Instant::now() + LIMIT;
        loop {
            unsafe {
                assert!(exact_worker_mac_calls_pump(self.calls, self.session));
                let raw = exact_worker_take(self.session);
                if !raw.is_null() {
                    let rev = Box::from_raw(raw.cast::<exact_scene::Revision>());
                    let h = &rev.header;
                    let seen = Acknowledgement::new(h.session, h.revision, h.generation);
                    assert!(exact_worker_acknowledge(self.session, &seen));
                    if std::str::from_utf8(&rev.utf8).unwrap().contains(shown) {
                        return rev;
                    }
                }
            }
            let left = end.saturating_duration_since(Instant::now());
            let woken = self.wakes.recv_timeout(left);
            woken.unwrap_or_else(|_| panic!("nothing woke main before `{shown}`"));
        }
    }

    /// Press the first button of a frame.
    pub fn press(&self, rev: &exact_scene::Revision) {
        let mut nodes = rev.nodes.iter();
        let button = nodes.find(|n| n.flags & exact_scene::flag::PRESSABLE != 0);
        let button = button.expect("the button");
        let target = Target::new(rev.header.revision, button.node, button.generation);
        let mut queued = false;
        unsafe {
            let shown = exact_worker_shown_identity(self.session);
            assert!(exact_worker_press(
                self.session,
                &target,
                shown,
                &mut queued
            ));
            crate::captured::exact_shown_identity_release(shown);
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            exact_mac_calls_close(self.calls);
            exact_worker_free(self.session);
        }
    }
}

#[test]
fn stopped_engine_refuses_the_next_app_pump() {
    let window = Window::open("component App:\n  view:\n    text \"Note\"\n");
    let mut failed = WorkerSession::start(|_| panic!("worker ended"), false, 200.);
    let meta = failed.meta.0.lock().unwrap();
    let (meta, _) = failed
        .meta
        .1
        .wait_timeout_while(meta, LIMIT, |m| m.publish_seq == 0)
        .unwrap();
    assert!(meta.publish_seq > 0);
    drop(meta);
    failed.drain_mailbox();
    assert!(!unsafe { exact_worker_mac_calls_pump(window.calls, (&raw mut failed).cast()) });
}
