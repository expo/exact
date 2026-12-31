//! End-to-end session tests for Step 5c: packages, platform main-thread handles,
//! latest-value & every-value streams (including zero-copy Table/Bytes handles and
//! lossless backpressure), and owned-source resource refresh (LLP 1279 step 5c, P12).

use crate::{
    abi,
    services::{PackageBackend, PlatformMainBackend, ServiceBundle},
    AppLibraries, Libraries, MainClosure, NoNetwork, PackageCallRequest, PackageEvent,
    PackageReply, PackageSubscribeRequest, Replies, ServiceError, ServiceReply, StreamNotice,
    StreamSampleData, Token,
};
use exact_app::{packages, platform, refresh, refresher, Bytes, Error, EveryStream, Stream};
use exact_plan::Value;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc, Arc, Condvar, Mutex,
};
use std::time::{Duration, Instant};

struct Barrier2 {
    state: Mutex<usize>,
    cv: Condvar,
}

impl Barrier2 {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(0),
            cv: Condvar::new(),
        })
    }

    fn arrive(&self, timeout: Duration) -> bool {
        let mut n = self.state.lock().unwrap();
        *n += 1;
        if *n >= 2 {
            self.cv.notify_all();
            return true;
        }
        let (g, _) = self.cv.wait_timeout_while(n, timeout, |c| *c < 2).unwrap();
        *g >= 2
    }
}

#[derive(Default)]
struct Step5cApp;

impl exact_app::__private::App for Step5cApp {
    fn call(
        self: std::rc::Rc<Self>,
        source: &str,
        _args: Vec<exact_app::__private::Value>,
        _tables: Vec<exact_app::__private::RawTable>,
    ) -> exact_app::__private::Answering {
        let source = source.to_owned();
        Box::pin(async move {
            match source.as_str() {
                "pkg_parallel_and_events" => {
                    let (a, b) = exact_app::join!(
                        packages::call(
                            "@exact/device",
                            "getInfo",
                            exact_app::__private::Value::List(vec![]),
                            vec![]
                        ),
                        packages::call(
                            "@exact/device",
                            "getNetwork",
                            exact_app::__private::Value::List(vec![]),
                            vec![]
                        ),
                    );
                    let (av, _) = a?;
                    let (bv, _) = b?;
                    let mut evs = packages::subscribe(
                        "@exact/device",
                        "networkChanges",
                        exact_app::__private::Value::List(vec![]),
                        vec![],
                        |v, _| v.number().map(|n| n as i64),
                    );
                    let first = evs
                        .next()
                        .await
                        .transpose()?
                        .ok_or_else(|| Error::code("E_EMPTY", "missing event"))?;
                    drop(evs);
                    let out = format!(
                        "{}:{}:{}",
                        av.text().unwrap_or(""),
                        bv.text().unwrap_or(""),
                        first
                    );
                    Ok(exact_app::__private::Value::Text(out).into())
                }
                "platform_probe" => {
                    let (tid_match, raw_ptr) = platform::main_thread(|p| {
                        let ptr = p.macos_window().map(|h| h.as_ptr() as usize).unwrap_or(0);
                        (std::thread::current().id(), ptr)
                    })
                    .await?;
                    Ok(
                        exact_app::__private::Value::Text(format!("{tid_match:?}:{raw_ptr:#x}"))
                            .into(),
                    )
                }
                "latest_burst" => {
                    let out = Stream::<f64>::open_for_current_call();
                    std::thread::spawn(move || {
                        for i in 1..=10_000u64 {
                            if out.try_send(i as f64).is_err() {
                                break;
                            }
                        }
                        out.close();
                    });
                    Ok(exact_app::__private::Answer::StreamDone)
                }
                "every_backpressure" => {
                    let out = EveryStream::<f64>::open_with_capacity(4);
                    std::thread::spawn(move || {
                        for i in 1..=12u64 {
                            if out.send_blocking(i as f64).is_err() {
                                break;
                            }
                        }
                        out.close();
                    });
                    Ok(exact_app::__private::Answer::StreamDone)
                }
                "bytes_zero_copy" => {
                    let out = Stream::<Bytes>::open_for_current_call();
                    let payload = vec![0x42u8; 64 * 1024];
                    let ptr = payload.as_ptr() as usize;
                    let bytes = Bytes::from_vec(payload);
                    assert_eq!(bytes.as_slice().as_ptr() as usize, ptr);
                    out.try_send(bytes).unwrap();
                    out.close();
                    Ok(exact_app::__private::Answer::StreamDone)
                }
                "refresh_probe" => {
                    refresh("pkg_parallel_and_events");
                    refresh("foreign_unowned_source");
                    let h = refresher();
                    std::thread::spawn(move || {
                        h.refresh_all();
                    })
                    .join()
                    .unwrap();
                    Ok(exact_app::__private::Value::Text("refreshed".into()).into())
                }
                other => Err(Error::code("E_UNKNOWN", other)),
            }
        })
    }
}

extern "C" fn step5c_entry(_: *const abi::Platform) -> *const abi::Library {
    static LIB: std::sync::OnceLock<abi::Library> = std::sync::OnceLock::new();
    LIB.get_or_init(|| {
        exact_app::__private::library::<Step5cApp>(
            exact_app::__private::exports(&[
                "pkg_parallel_and_events",
                "platform_probe",
                "latest_burst",
                "every_backpressure",
                "bytes_zero_copy",
                "refresh_probe",
            ]),
            &[],
        )
    })
}

fn step5c_app_libraries() -> AppLibraries {
    static ENTRIES: [abi::Entry; 1] = [step5c_entry];
    AppLibraries {
        entries: ENTRIES.as_ptr(),
        count: 1,
        grants: abi::Bytes {
            data: std::ptr::null(),
            length: 0,
        },
        sources: abi::Bytes {
            data: std::ptr::null(),
            length: 0,
        },
    }
}

struct MockPackageBackend {
    barrier: Arc<Barrier2>,
    unsubscribed: Arc<AtomicUsize>,
    subs: BTreeMap<(u64, u64), Arc<AtomicBool>>,
}

impl PackageBackend for MockPackageBackend {
    fn call(&mut self, token: Token, req: PackageCallRequest, replies: &Replies) {
        let barrier = self.barrier.clone();
        let replies = replies.clone();
        std::thread::spawn(move || {
            if !barrier.arrive(Duration::from_millis(800)) {
                replies.give_service(
                    token,
                    ServiceReply::Package(Err(ServiceError::new(
                        "E_SERIAL",
                        "parallel package calls did not overlap",
                    ))),
                );
                return;
            }
            let text = format!("ok-{}", req.operation);
            replies.give_service(
                token,
                ServiceReply::Package(Ok(PackageReply {
                    value: Value::str(&text).to_bytes(),
                    views: Vec::new(),
                })),
            );
        });
    }

    fn stop(&mut self, _: Token) {}

    fn subscribe(
        &mut self,
        opening: u64,
        _call: u64,
        sub_id: u64,
        _req: PackageSubscribeRequest,
        replies: &Replies,
    ) {
        let alive = Arc::new(AtomicBool::new(true));
        self.subs.insert((opening, sub_id), alive.clone());
        let replies = replies.clone();
        std::thread::spawn(move || {
            if alive.load(Ordering::Acquire) {
                replies.push_package_event(
                    opening,
                    PackageEvent {
                        sub_id,
                        kind: abi::pkg_event::ITEM,
                        payload: Value::Number(99.0).to_bytes(),
                        views: Vec::new(),
                        error: None,
                    },
                );
            }
        });
    }

    fn unsubscribe(&mut self, opening: u64, sub_id: u64) {
        if let Some(alive) = self.subs.remove(&(opening, sub_id)) {
            alive.store(false, Ordering::Release);
            self.unsubscribed.fetch_add(1, Ordering::AcqRel);
        }
    }

    fn close_opening(&mut self, opening: u64) {
        self.subs.retain(|&(op, _), alive| {
            if op == opening {
                alive.store(false, Ordering::Release);
                false
            } else {
                true
            }
        });
    }
}

struct MockMainThread {
    tx: mpsc::Sender<MainJob>,
    tid: std::thread::ThreadId,
}

struct MainJob {
    closure: MainClosure,
    token: Token,
    replies: Replies,
}

impl MockMainThread {
    fn start(handle_addr: usize) -> (Self, std::thread::JoinHandle<()>) {
        let (tx, rx) = mpsc::channel::<MainJob>();
        let (tid_tx, tid_rx) = mpsc::channel();
        let join = std::thread::spawn(move || {
            let _ = tid_tx.send(std::thread::current().id());
            while let Ok(job) = rx.recv() {
                let mut handles = abi::PlatformHandles::empty(abi::platform_kind::MACOS);
                handles.macos_window = handle_addr as *mut c_void;
                job.closure.run_with(&handles);
                job.replies
                    .give_service(job.token, ServiceReply::PlatformMain(Ok(())));
            }
        });
        let tid = tid_rx.recv().unwrap();
        (Self { tx, tid }, join)
    }
}

impl PlatformMainBackend for MockMainThread {
    fn run_main(&mut self, token: Token, closure: MainClosure, replies: &Replies) {
        let _ = self.tx.send(MainJob {
            closure,
            token,
            replies: replies.clone(),
        });
    }
    fn stop(&mut self, _: Token) {}
    fn close_opening(&mut self, _: u64) {}
}

#[test]
fn step5c_packages_platform_streams_and_refresh_end_to_end() {
    let (wake_tx, wake_rx) = mpsc::channel::<()>();
    let mut libs = Libraries::<u64>::new(move || {
        let _ = wake_tx.send(());
    });

    let barrier = Barrier2::new();
    let unsubscribed = Arc::new(AtomicUsize::new(0));
    let sentinel_window: usize = 0x1234_5678;
    let (mock_main, main_join) = MockMainThread::start(sentinel_window);
    let main_tid = mock_main.tid;
    let mut main_opt = Some(mock_main);
    let unsub_c = unsubscribed.clone();
    let barrier_c = barrier.clone();

    let app = step5c_app_libraries();
    unsafe {
        libs.install(&app, &abi::Platform::NONE, |_| {
            let b = barrier_c.clone();
            let u = unsub_c.clone();
            let pm = main_opt.take().unwrap();
            Ok((
                move |replies: Replies| {
                    ServiceBundle::new(NoNetwork(replies.clone()), replies)
                        .with_packages(MockPackageBackend {
                            barrier: b,
                            unsubscribed: u,
                            subs: BTreeMap::new(),
                        })
                        .with_platform_main(pm)
                },
                (),
            ))
        })
        .unwrap();
    }

    // 1. Parallel package calls + package event stream + unsubscribe on drop.
    assert!(libs.ask(
        1,
        1,
        "pkg_parallel_and_events",
        Value::list(vec![]).to_bytes()
    ));
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut got_pkg = None;
    while got_pkg.is_none() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for pkg_parallel_and_events"
        );
        for (id, rep) in libs.answers() {
            if id == 1 {
                got_pkg = Some(rep);
            }
        }
        if got_pkg.is_none() {
            let _ = wake_rx.recv_timeout(Duration::from_millis(20));
        }
    }
    match got_pkg.unwrap() {
        exact_engine_api::Reply::Called(Ok(bytes)) => {
            let val = Value::from_bytes(&bytes).unwrap();
            assert_eq!(val.as_str(), Some("ok-getInfo:ok-getNetwork:99"));
        }
        other => panic!("unexpected package reply: {other:?}"),
    }
    let deadline = Instant::now() + Duration::from_secs(1);
    while unsubscribed.load(Ordering::Acquire) == 0 {
        assert!(
            Instant::now() < deadline,
            "package subscription was not unsubscribed on drop"
        );
        std::thread::sleep(Duration::from_millis(5));
    }

    // 2. Platform main_thread executes on the host UI thread and lends the exact handle.
    assert!(libs.ask(2, 2, "platform_probe", Value::list(vec![]).to_bytes()));
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut got_pm = None;
    while got_pm.is_none() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for platform_probe"
        );
        for (id, rep) in libs.answers() {
            if id == 2 {
                got_pm = Some(rep);
            }
        }
        if got_pm.is_none() {
            let _ = wake_rx.recv_timeout(Duration::from_millis(20));
        }
    }
    match got_pm.unwrap() {
        exact_engine_api::Reply::Called(Ok(bytes)) => {
            let val = Value::from_bytes(&bytes).unwrap();
            let expected = format!("{main_tid:?}:{sentinel_window:#x}");
            assert_eq!(val.as_str(), Some(expected.as_str()));
        }
        other => panic!("unexpected platform reply: {other:?}"),
    }

    // 3. Latest-value stream coalesces 10,000 bursts to the newest value without blocking.
    assert!(libs.ask(3, 3, "latest_burst", Value::list(vec![]).to_bytes()));
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut latest_vals = Vec::new();
    let mut latest_ended = false;
    while !latest_ended {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for latest_burst"
        );
        libs.drain_streams(true, |n| match n {
            StreamNotice::Sample {
                sample: StreamSampleData::Bytes(b),
                ..
            } => {
                if let Ok(Value::Number(x)) = Value::from_bytes(&b) {
                    latest_vals.push(x as u64);
                }
            }
            StreamNotice::Ended { .. } => latest_ended = true,
            StreamNotice::Failed { failure, .. } => panic!("latest failed: {failure:?}"),
            _ => {}
        });
        if !latest_ended {
            let _ = wake_rx.recv_timeout(Duration::from_millis(10));
        }
    }
    assert_eq!(latest_vals.last(), Some(&10_000));
    assert!(
        latest_vals.len() < 10_000,
        "latest-value stream must coalesce bursts (saw {} samples)",
        latest_vals.len()
    );

    // 4. Every-value lossless stream delivers all 12 items in exact order via demand credits.
    assert!(libs.ask(4, 4, "every_backpressure", Value::list(vec![]).to_bytes()));
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut every_vals = Vec::new();
    let mut every_ended = false;
    while !every_ended {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for every_backpressure"
        );
        libs.drain_streams(true, |n| match n {
            StreamNotice::Sample {
                sample: StreamSampleData::Bytes(b),
                ..
            } => {
                if let Ok(Value::Number(x)) = Value::from_bytes(&b) {
                    every_vals.push(x as u64);
                }
            }
            StreamNotice::Ended { .. } => every_ended = true,
            StreamNotice::Failed { failure, .. } => panic!("every failed: {failure:?}"),
            _ => {}
        });
        if !every_ended {
            let _ = wake_rx.recv_timeout(Duration::from_millis(10));
        }
    }
    assert_eq!(every_vals, (1..=12).collect::<Vec<_>>());

    // 5. Zero-copy Bytes stream crosses as SharedBytes without copying payload.
    assert!(libs.ask(5, 5, "bytes_zero_copy", Value::list(vec![]).to_bytes()));
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut raw_len = 0usize;
    let mut raw_ended = false;
    while !raw_ended {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for bytes_zero_copy"
        );
        libs.drain_streams(true, |n| match n {
            StreamNotice::Sample {
                sample: StreamSampleData::RawBytes(b),
                ..
            } => {
                raw_len = b.as_slice().len();
                assert!(b.as_slice().iter().all(|&byte| byte == 0x42));
            }
            StreamNotice::Ended { .. } => raw_ended = true,
            StreamNotice::Failed { failure, .. } => panic!("bytes stream failed: {failure:?}"),
            _ => {}
        });
        if !raw_ended {
            let _ = wake_rx.recv_timeout(Duration::from_millis(10));
        }
    }
    assert_eq!(raw_len, 64 * 1024);

    // 6. Resource refresh filters foreign sources and expands empty refresh_all to owned sources.
    assert!(libs.ask(6, 6, "refresh_probe", Value::list(vec![]).to_bytes()));
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut refreshed = Vec::new();
    let mut got_ref = false;
    while !got_ref || refreshed.len() < 6 {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for refresh_probe: {refreshed:?}"
        );
        for (id, _) in libs.answers() {
            if id == 6 {
                got_ref = true;
            }
        }
        refreshed.extend(libs.take_refreshes());
        if !got_ref || refreshed.len() < 6 {
            let _ = wake_rx.recv_timeout(Duration::from_millis(10));
        }
    }
    assert!(!refreshed.iter().any(|s| s == "foreign_unowned_source"));
    assert!(refreshed.iter().any(|s| s == "pkg_parallel_and_events"));
    assert!(refreshed.iter().any(|s| s == "refresh_probe"));

    drop(libs);
    main_join.join().unwrap();
}
