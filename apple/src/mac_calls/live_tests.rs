//! The Mac worker with a live data source that streams from a thread of its own.
use super::*;
use std::sync::{atomic::AtomicU64, mpsc::channel};
use std::time::Duration;

/// Each step waits until the one before was read, so a lost wake stops the source.
#[no_mangle]
fn exact_open_queries(wake: QueryWake) -> Queries {
    let latest = Arc::new(AtomicU64::new(0));
    let feed = latest.clone();
    let (read, reads) = channel();
    thread::spawn(move || {
        for (step, ()) in (1..=3).zip(reads) {
            feed.store(step, Ordering::SeqCst);
            wake();
        }
    });
    Box::new(move |_, _| {
        let step = latest.load(Ordering::SeqCst) as f64;
        let _ = read.send(());
        Reply::Called(Ok(exact_plan::Value::Number(step).to_bytes()))
    })
}

unsafe extern "C" fn notify(context: *mut c_void, _refused: bool) {
    let _ = (*context.cast::<mpsc::Sender<()>>()).send(());
}

unsafe extern "C" fn release(context: *mut c_void) {
    drop(Box::from_raw(context.cast::<mpsc::Sender<()>>()));
}

#[test]
fn a_stream_from_a_thread_reaches_the_view() {
    let plan = contract::compile(
        "component App:\n  resource latest = latest() as shape number\n  view:\n    text latest.toString()\n",
    )
    .unwrap();
    let measure = Box::new(crate::tests::Measured);
    let mut session = Session::boot::<true>(&plan.encode(), 1, 180., 200., 17., measure).unwrap();
    let (send, wakes) = channel::<()>();
    let context = Box::into_raw(Box::new(send)).cast();
    let raw = unsafe {
        exact_mac_calls_start(
            std::ptr::null(),
            0,
            std::ptr::null(),
            0,
            std::ptr::null(),
            context,
            notify,
            release,
        )
    };
    let last = exact_plan::Value::Number(3.);
    loop {
        assert!(unsafe { exact_mac_calls_pump(raw, (&raw mut session).cast()) });
        if session.engine().unwrap().engine.resource_by_name("latest") == Some(&last) {
            break;
        }
        wakes
            .recv_timeout(Duration::from_secs(10))
            .expect("an answer or a wake");
    }
    unsafe { exact_mac_calls_close(raw) };
    // The worker and the source let go of the callback, so nothing can post any more.
    while wakes.recv_timeout(Duration::from_secs(10)).is_ok() {}
    assert_eq!(wakes.try_recv(), Err(mpsc::TryRecvError::Disconnected));
}
