//! A Rust data source behind the off-main engine of a Mac app.
use super::{
    window::{Window, LIMIT},
    *,
};
use exact_apple_session::mac_calls::{Queries, QueryWake};
use exact_plan::Value;
use std::{
    sync::{atomic::AtomicU64, mpsc::channel},
    time::{Duration, Instant},
};

/// `latest` counts on a thread of its own, one step after each answer, so a lost wake stops it.
/// The first `hold` lasts until the session no longer waits for it.
#[no_mangle]
fn exact_open_queries(wake: QueryWake) -> Queries {
    let latest = Arc::new(AtomicU64::new(0));
    let feed = latest.clone();
    let (read, reads) = channel();
    std::thread::spawn(move || {
        for (step, ()) in (1..=3).zip(reads) {
            feed.store(step, Ordering::SeqCst);
            wake();
        }
    });
    let mut answered = false;
    Box::new(move |source, _, waits| {
        let value = if source == "hold" {
            let end = Instant::now() + LIMIT;
            while !answered && waits() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(1));
            }
            answered = true;
            Value::Bool(waits())
        } else {
            let step = latest.load(Ordering::SeqCst);
            let _ = read.send(());
            Value::Number(step as f64)
        };
        Reply::Called(Ok(value.to_bytes()))
    })
}

#[test]
fn a_stream_from_a_thread_reaches_a_window_with_an_off_main_engine() {
    let window = Window::open(
        "component App:\n  resource latest = latest() as shape number\n  view:\n    text `step ${latest}`\n",
    );
    window.until("step 3");
}

#[test]
fn an_off_main_engine_stops_waiting_for_a_query_whose_arguments_changed() {
    let window = Window::open(
        r#"component App:
  state n = 1
  resource held = hold(n) as shape bool
  action next:
    n = n + 1
  view:
    column:
      button "Next" press=next
      match held:
        case Ok(v):
          text `waited ${v}`
        _:
          text "waiting"
"#,
    );
    let rev = window.until("waiting");
    window.press(&rev);
    let since = Instant::now();
    window.until("waited true");
    assert!(since.elapsed() < LIMIT / 2, "the first query held on");
}
