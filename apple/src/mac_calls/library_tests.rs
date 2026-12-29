//! A session whose sources a library answers, through the calls that the host makes.
use crate::{mac_calls::*, Session};
use exact_app::{abi, http, Answering, App, Error, Table, Value};
use std::{
    cell::{Cell, RefCell},
    future::poll_fn,
    rc::Rc,
    sync::{mpsc::channel, Condvar, Mutex},
    task::{Poll, Waker},
    time::Duration,
};

#[derive(Default)]
struct Probe {
    asked: Cell<u32>,
    open: Cell<bool>,
    waiting: RefCell<Vec<Waker>>,
}

impl App for Probe {
    fn open(_: bool) -> Self {
        Self::default()
    }

    fn call(self: Rc<Self>, source: &str, args: Vec<Value>, _: Vec<Table>) -> Answering {
        let source = source.to_owned();
        Box::pin(async move {
            match (source.as_str(), &args[..]) {
                ("count", [_]) => {
                    self.asked.set(self.asked.get() + 1);
                    Ok(Value::Number(self.asked.get().into()))
                }
                ("held", [gate]) => {
                    let turn = |context: &mut std::task::Context<'_>| {
                        if self.open.get() || *gate != Value::Number(1.) {
                            return Poll::Ready(());
                        }
                        self.waiting.borrow_mut().push(context.waker().clone());
                        Poll::Pending
                    };
                    poll_fn(turn).await;
                    Ok(gate.clone())
                }
                ("release", []) => {
                    self.open.set(true);
                    self.waiting.take().into_iter().for_each(Waker::wake);
                    Ok(Value::Bool(true))
                }
                ("add", [Value::Text(url)]) => {
                    match http::post(url.as_str(), "x").send().await?.status {
                        201 => Ok(Value::Text("added".into())),
                        other => Err(Error::code("E_STATUS", other.to_string())),
                    }
                }
                ("boom", []) => panic!("boom"),
                ("spin", []) => {
                    let _ = exact_app::thread(spin_wait).await;
                    Ok(Value::Text("done".into()))
                }
                _ => Err(Error::code("E_ARGUMENTS", source)),
            }
        })
    }
}

exact_app::export!(Probe: count, held, release, add, boom, spin);

static SPIN_GATE: (Mutex<[bool; 2]>, Condvar) = (Mutex::new([false; 2]), Condvar::new());

fn spin_wait() {
    {
        let mut state = SPIN_GATE.0.lock().unwrap();
        state[0] = true;
        SPIN_GATE.1.notify_all();
    }
    let locked = SPIN_GATE.0.lock().unwrap();
    let _ = SPIN_GATE
        .1
        .wait_timeout_while(locked, Duration::from_secs(10), |state| !state[1]);
}

fn spin_wait_started() {
    let locked = SPIN_GATE.0.lock().unwrap();
    let (state, _) = SPIN_GATE
        .1
        .wait_timeout_while(locked, Duration::from_secs(10), |state| !state[0])
        .unwrap();
    assert!(state[0], "library worker thread never started");
}

fn spin_release() {
    SPIN_GATE.0.lock().unwrap()[1] = true;
    SPIN_GATE.1.notify_all();
}

unsafe extern "C" fn notify(context: *mut c_void, _refused: bool) {
    let _ = (*context.cast::<mpsc::Sender<()>>()).send(());
}

unsafe extern "C" fn release(context: *mut c_void) {
    drop(Box::from_raw(context.cast::<mpsc::Sender<()>>()));
}

struct Window {
    session: Session,
    worker: *mut c_void,
    wakes: mpsc::Receiver<()>,
}

impl Window {
    fn open(source: &str) -> Self {
        Self::granted(source, "")
    }

    fn granted(source: &str, grants: &'static str) -> Self {
        Self::start(source, grants, true)
    }

    fn start(source: &str, grants: &'static str, pass_plan: bool) -> Self {
        let plan = contract::compile(source).unwrap().encode();
        let measure = Box::new(crate::tests::Measured);
        let session = Session::boot::<true>(&plan, 1, 180., 200., 17., measure).unwrap();
        let (send, wakes) = channel::<()>();
        let context = Box::into_raw(Box::new(send)).cast();
        let none = std::ptr::null;
        let (plan_ptr, plan_len) = if pass_plan {
            (plan.as_ptr(), plan.len())
        } else {
            (none(), 0)
        };
        // SAFETY: the callbacks and the libraries live as long as the test.
        let worker = unsafe {
            let worker = exact_mac_calls_start(
                plan_ptr,
                plan_len,
                none(),
                0,
                std::ptr::null(),
                context,
                notify,
                release,
            );
            assert!(!worker.is_null());
            let entries: &'static [_] = &[exact_library_app as abi::Entry];
            let app = library::AppLibraries::linked(entries, grants);
            assert!(exact_app_libraries_install(worker, &app));
            worker
        };
        Self {
            session,
            worker,
            wakes,
        }
    }

    fn pump(&mut self) {
        // SAFETY: the test owns both.
        assert!(unsafe { exact_mac_calls_pump(self.worker, (&raw mut self.session).cast()) });
    }

    fn value(&mut self, name: &str) -> Option<exact_plan::Value> {
        let engine = &self.session.engine().unwrap().engine;
        engine.answered_value(name).map(|(_, value)| value.clone())
    }

    fn until(&mut self, name: &str, value: &exact_plan::Value) {
        loop {
            self.pump();
            if self.value(name).as_ref() == Some(value) {
                return;
            }
            let woken = self.wakes.recv_timeout(Duration::from_secs(10));
            woken.unwrap_or_else(|_| panic!("`{name}` never was {value:?}"));
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the test owns the worker, and this is its one close.
        unsafe { exact_mac_calls_close(self.worker) };
        // The session's callback goes although the library's thread can still run.
        while self.wakes.recv_timeout(Duration::from_secs(10)).is_ok() {}
        assert_eq!(self.wakes.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }
}

const NUMBER: fn(f64) -> exact_plan::Value = exact_plan::Value::Number;

#[test]
fn a_source_that_waits_holds_no_other_source() {
    let mut window = Window::open(
        r#"component App:
  state open = false
  resource first = held(1) as shape number
  resource second = count(1) as shape number
  resource opened = release() when open as shape bool
  action go:
    open = true
  view:
    column:
      button "Go" press=go testId="go"
      text `${first} ${second} ${opened}`
"#,
    );
    window.until("second", &NUMBER(1.));
    assert_ne!(window.value("first"), Some(NUMBER(1.)));
    // SAFETY: the test owns the worker.
    assert!(!unsafe { exact_mac_calls_idle(window.worker) });
    crate::tests::pressed(&mut window.session, "go");
    window.until("first", &NUMBER(1.));
    // SAFETY: as above.
    assert!(unsafe { exact_mac_calls_idle(window.worker) });
}

#[test]
fn two_sessions_of_one_library_share_no_state() {
    let app =
        "component App:\n  resource n = count(1) as shape number\n  view:\n    text n.toString()\n";
    let (mut one, mut other) = (Window::open(app), Window::open(app));
    one.until("n", &NUMBER(1.));
    other.until("n", &NUMBER(1.));
}

#[test]
fn a_call_that_the_session_dropped_is_no_longer_waited_for() {
    let mut window = Window::open(
        r#"component App:
  state n = 1
  resource held = held(n) as shape number
  action next:
    n = 7
  view:
    column:
      button "Next" press=next testId="next"
      text held.toString()
"#,
    );
    window.pump();
    crate::tests::pressed(&mut window.session, "next");
    window.until("held", &NUMBER(7.));
    // SAFETY: the test owns the worker.
    assert!(unsafe { exact_mac_calls_idle(window.worker) });
}

#[cfg(not(feature = "ibex-carrier"))]
#[test]
fn i_os_query_worker_starts_app_code_without_plan_or_javascript() {
    let app =
        "component App:\n  resource n = count(1) as shape number\n  view:\n    text n.toString()\n";
    let mut window = Window::start(app, "", false);
    window.until("n", &NUMBER(1.));
}

#[test]
fn closing_a_session_while_a_library_works_neither_hangs_nor_crashes() {
    let app = "component App:\n  resource work = spin() as shape string\n  view:\n    text work\n";
    let mut window = Window::open(app);
    window.pump();
    spin_wait_started();
    // SAFETY: the test owns the worker.
    assert!(!unsafe { exact_mac_calls_idle(window.worker) });
    drop(window);
    spin_release();
}

#[cfg(exact_app_http)]
mod network {
    //! The sender of these tests answers without connecting, so the relay is never used.
    use super::*;
    use std::sync::{Condvar, Mutex};

    type Event = unsafe extern "C" fn(*const c_void, u8, u16, *const u8, usize) -> bool;

    const ADD: &str = r#"component App:
  state shown = true
  resource added = add("http://127.0.0.1:9/notes") when shown as shape string
  action hide:
    shown = false
  view:
    column:
      button "Hide" press=hide testId="hide"
      text added
"#;

    unsafe extern "C" fn answer(
        _: *const u8,
        _: usize,
        body: *const u8,
        length: usize,
        out: *const c_void,
        event: Event,
    ) -> *mut c_void {
        assert_eq!(std::slice::from_raw_parts(body, length), b"x");
        let out = out as usize;
        std::thread::spawn(move || {
            let out = out as *const c_void;
            event(out, 0, 201, std::ptr::null(), 0) && event(out, 2, 0, std::ptr::null(), 0)
        });
        std::ptr::null_mut()
    }

    unsafe extern "C" fn control(_: *mut c_void, _: bool) {}

    #[test]
    fn a_source_sends_a_write_and_waits_for_the_reply() {
        let mut window = Window::granted(ADD, "net.fetch http://127.0.0.1:9");
        // SAFETY: the callbacks live as long as the process.
        assert!(unsafe { exact_http_sender_install(window.worker, answer, control) });
        window.until("added", &exact_plan::Value::str("added"));
    }

    /// How many requests started, and how many were cancelled.
    static SEEN: (Mutex<[usize; 2]>, Condvar) = (Mutex::new([0; 2]), Condvar::new());

    fn see(event: usize) {
        SEEN.0.lock().unwrap()[event] += 1;
        SEEN.1.notify_all();
    }

    fn until_seen(event: usize, count: usize) {
        let seen = SEEN.0.lock().unwrap();
        let limit = Duration::from_secs(10);
        let waited = SEEN
            .1
            .wait_timeout_while(seen, limit, |seen| seen[event] < count);
        assert_eq!(waited.unwrap().0[event], count);
    }

    unsafe extern "C" fn never(
        _: *const u8,
        _: usize,
        _: *const u8,
        _: usize,
        out: *const c_void,
        event: Event,
    ) -> *mut c_void {
        Box::into_raw(Box::new((out, event))).cast()
    }

    /// As the host's sender does, it reports the end of a cancelled request.
    unsafe extern "C" fn cancel(task: *mut c_void, resume: bool) {
        if !resume {
            let (out, event) = *Box::from_raw(task.cast::<(*const c_void, Event)>());
            event(out, 3, 0, std::ptr::null(), 0);
        }
        see(usize::from(!resume));
    }

    #[test]
    fn a_dropped_call_and_a_closed_window_cancel_their_requests() {
        let grants = "net.fetch http://127.0.0.1:9";
        let mut windows = [Window::granted(ADD, grants), Window::granted(ADD, grants)];
        for window in &mut windows {
            // SAFETY: the callbacks live as long as the process.
            assert!(unsafe { exact_http_sender_install(window.worker, never, cancel) });
            window.pump();
        }
        until_seen(0, 2);
        let [mut hides, closes] = windows;
        crate::tests::pressed(&mut hides.session, "hide");
        hides.pump();
        until_seen(1, 1);
        drop(closes);
        until_seen(1, 2);
    }

    #[test]
    fn a_request_outside_the_grants_is_not_sent() {
        let app = r#"component App:
  resource added = add("http://127.0.0.1:9/notes") as shape string
  derive code = match failure(added) { case some(f) => f.code, case none => "" }
  view:
    text code
"#;
        let mut window = Window::granted(app, "net.fetch https://example.com");
        // SAFETY: the callbacks live as long as the process.
        assert!(unsafe { exact_http_sender_install(window.worker, answer, control) });
        window.until("code", &exact_plan::Value::str("E_NETWORK"));
    }

    /// Separate counters for the panic test so parallel tests do not contend on `SEEN`.
    static PANIC_SEEN: (Mutex<[usize; 2]>, Condvar) = (Mutex::new([0; 2]), Condvar::new());

    fn panic_see(event: usize) {
        PANIC_SEEN.0.lock().unwrap()[event] += 1;
        PANIC_SEEN.1.notify_all();
    }

    fn until_panic_seen(event: usize, count: usize) {
        let seen = PANIC_SEEN.0.lock().unwrap();
        let limit = Duration::from_secs(10);
        let waited = PANIC_SEEN
            .1
            .wait_timeout_while(seen, limit, |seen| seen[event] < count);
        assert_eq!(waited.unwrap().0[event], count);
    }

    unsafe extern "C" fn hold_for_panic(
        _: *const u8,
        _: usize,
        _: *const u8,
        _: usize,
        out: *const c_void,
        event: Event,
    ) -> *mut c_void {
        Box::into_raw(Box::new((out, event))).cast()
    }

    unsafe extern "C" fn control_for_panic(task: *mut c_void, resume: bool) {
        if !resume {
            let (out, event) = *Box::from_raw(task.cast::<(*const c_void, Event)>());
            event(out, 3, 0, std::ptr::null(), 0);
        }
        panic_see(usize::from(!resume));
    }

    #[test]
    fn a_panic_between_write_and_reply_gives_e_unknown_one_write_and_a_working_next_call() {
        let app = r#"component App:
  state crash = false
  state after = false
  resource added = add("http://127.0.0.1:9/notes") as shape string
  resource crashed = boom() when crash as shape string
  resource next = count(1) when after as shape number
  derive code = match failure(added) { case some(f) => f.code, case none => "" }
  action triggerCrash:
    crash = true
  action triggerNext:
    after = true
  view:
    column:
      button "Crash" press=triggerCrash testId="crash"
      button "Next" press=triggerNext testId="next"
      text `${code} ${next}`
"#;
        let mut window = Window::granted(app, "net.fetch http://127.0.0.1:9");
        // SAFETY: the callbacks live as long as the process.
        assert!(unsafe {
            exact_http_sender_install(window.worker, hold_for_panic, control_for_panic)
        });
        window.pump();
        until_panic_seen(0, 1);
        crate::tests::pressed(&mut window.session, "crash");
        window.until("code", &exact_plan::Value::str("E_UNKNOWN"));
        until_panic_seen(1, 1);
        assert_eq!(PANIC_SEEN.0.lock().unwrap()[0], 1);
        crate::tests::pressed(&mut window.session, "next");
        window.until("next", &NUMBER(1.));
        assert_eq!(PANIC_SEEN.0.lock().unwrap()[0], 1);
    }
}
