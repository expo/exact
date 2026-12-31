//! The app's compiled code behind the off-main engine of a Mac app (LLP 1279 D2).
use super::window::{Window, LIMIT};
use exact_app::__private::{Answer, Answering, App, RawTable as Table, Value};
use exact_app::abi;
use exact_apple_session::mac_calls::{exact_app_libraries_install, exact_mac_calls_idle};
use std::{
    rc::Rc,
    sync::{Condvar, Mutex},
};

static DROPPED: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

struct Held;

impl Drop for Held {
    fn drop(&mut self) {
        *DROPPED.0.lock().unwrap() = true;
        DROPPED.1.notify_all();
    }
}

#[derive(Default)]
struct Probe;

extern "C" fn exact_library_app(_: *const abi::Platform) -> *const abi::Library {
    // The host keeps the pointer for the life of the process, so the table is never freed.
    let exports = exact_app::__private::exports(&["held"]);
    Box::into_raw(Box::new(exact_app::__private::library::<Probe>(
        exports,
        &[],
    )))
}

impl App for Probe {
    fn call(self: Rc<Self>, _: &str, args: Vec<Value>, _: Vec<Table>) -> Answering {
        Box::pin(async move {
            if args == [Value::Number(1.)] {
                let _held = Held;
                std::future::pending::<()>().await;
            }
            Ok(Answer::Value(args[0].clone()))
        })
    }
}

/// What the build links for an app, in the same layout.
#[repr(C)]
struct AppLibraries {
    entries: *const abi::Entry,
    count: usize,
    grants: abi::Bytes,
    sources: abi::Bytes,
}

#[test]
fn a_call_that_an_off_main_engine_dropped_ends_in_the_library() {
    let window = Window::open(
        r#"component App:
  state n = 1
  resource held = held(n) as shape number
  action next:
    n = 2
  view:
    column:
      button "Next" press=next
      match held:
        case Ok(v):
          text `held ${v}`
        _:
          text "waiting"
"#,
    );
    let app = AppLibraries {
        entries: &(exact_library_app as abi::Entry),
        count: 1,
        grants: abi::Bytes {
            data: std::ptr::null(),
            length: 0,
        },
        sources: abi::Bytes {
            data: std::ptr::null(),
            length: 0,
        },
    };
    // SAFETY: the test owns the worker, and the entry lives as long as the process.
    assert!(unsafe { exact_app_libraries_install(window.calls, (&raw const app).cast()) });
    window.press(&window.until("waiting"));
    window.until("held 2");
    let dropped = DROPPED.0.lock().unwrap();
    let waited = DROPPED
        .1
        .wait_timeout_while(dropped, LIMIT, |dropped| !*dropped);
    assert!(*waited.unwrap().0, "nobody told the library");
    // SAFETY: as above.
    assert!(unsafe { exact_mac_calls_idle(window.calls) });
}
