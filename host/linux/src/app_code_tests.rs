use super::*;
use std::ffi::c_void;
use std::sync::mpsc;
use std::time::{Duration, Instant};

static CLOSURE_RAN: AtomicBool = AtomicBool::new(false);

struct RawProbe {
    records: Vec<u8>,
    closure: Vec<u8>,
    views: Vec<abi::View>,
}

unsafe extern "C" fn run_cb(_: *mut c_void, _: *const abi::PlatformHandles) {
    CLOSURE_RAN.store(true, Ordering::SeqCst);
}
unsafe extern "C" fn drop_cb(_: *mut c_void) {}

unsafe extern "C" fn open_probe(_: *const abi::Host) -> *mut c_void {
    Box::into_raw(Box::new(RawProbe {
        records: Vec::new(),
        closure: Vec::new(),
        views: Vec::new(),
    }))
    .cast()
}

unsafe extern "C" fn turn_probe(
    app: *mut c_void,
    events: *const abi::Batch,
    work: *mut abi::Batch,
) -> i32 {
    let state = &mut *app.cast::<RawProbe>();
    state.records.clear();
    state.views.clear();
    let ev = &*events;
    let bytes = if ev.records.data.is_null() {
        &[][..]
    } else {
        std::slice::from_raw_parts(ev.records.data, ev.records.length)
    };
    let mut out_items: Vec<Value> = Vec::new();
    if let Ok(Value::List(events_list)) = Value::from_bytes(bytes) {
        for val in events_list.iter() {
            let Value::List(fields) = val else { continue };
            let Some(Value::Number(kind)) = fields.first() else {
                continue;
            };
            let k = *kind as u8;
            if k == abi::event::CALL {
                let call_id = match fields.get(1) {
                    Some(Value::Number(n)) => *n,
                    _ => 1.0,
                };
                let raw = abi::MainClosureRaw {
                    run: run_cb,
                    drop_ctx: drop_cb,
                    user_data: std::ptr::null_mut(),
                };
                state.closure = std::slice::from_raw_parts(
                    (&raw as *const abi::MainClosureRaw).cast::<u8>(),
                    std::mem::size_of::<abi::MainClosureRaw>(),
                )
                .to_vec();
                state.views.push(abi::View {
                    handle: 0,
                    bytes: abi::Bytes {
                        data: state.closure.as_ptr(),
                        length: state.closure.len(),
                    },
                });
                out_items.push(Value::list(vec![
                    Value::Number(f64::from(abi::work::PLATFORM_MAIN)),
                    Value::Number(call_id),
                    Value::Number(1.0),
                    Value::Number(0.0),
                ]));
            } else if k == abi::event::PLATFORM_MAIN_RESULT {
                let ok = matches!(fields.get(2), Some(Value::Bool(true)));
                if ok {
                    out_items.push(Value::list(vec![
                        Value::Number(f64::from(abi::work::ANSWER)),
                        Value::Number(1.0),
                        Value::Unit,
                    ]));
                } else {
                    let code = fields.get(3).and_then(|v| v.as_str()).unwrap_or("E_ERR");
                    let msg = fields.get(4).and_then(|v| v.as_str()).unwrap_or("failed");
                    out_items.push(Value::list(vec![
                        Value::Number(f64::from(abi::work::FAIL)),
                        Value::Number(1.0),
                        Value::str(code),
                        Value::str(msg),
                    ]));
                }
            }
        }
    }
    state.records = Value::list(out_items).to_bytes();
    (*work).records = abi::Bytes {
        data: state.records.as_ptr(),
        length: state.records.len(),
    };
    (*work).views = state.views.as_ptr();
    (*work).view_count = state.views.len();
    0
}

unsafe extern "C" fn release_probe(_: *mut c_void) {}
unsafe extern "C" fn close_probe(app: *mut c_void) {
    drop(Box::from_raw(app.cast::<RawProbe>()));
}

extern "C" fn probe_entry(_: *const abi::Platform) -> *const abi::Library {
    static EXPORTS: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let exports = EXPORTS.get_or_init(|| {
        Value::list(vec![Value::list(vec![
            Value::Number(f64::from(abi::export::SOURCE)),
            Value::str("run_main"),
            Value::str(""),
        ])])
        .to_bytes()
    });
    static LIB: std::sync::OnceLock<abi::Library> = std::sync::OnceLock::new();
    LIB.get_or_init(|| abi::Library {
        version: abi::VERSION,
        size: std::mem::size_of::<abi::Library>() as u32,
        exports: abi::Bytes {
            data: exports.as_ptr(),
            length: exports.len(),
        },
        functions: std::ptr::null(),
        function_count: 0,
        open: open_probe,
        turn: turn_probe,
        release: release_probe,
        close: close_probe,
        drop_view: None,
    })
}

#[test]
fn desktop_platform_main_without_hook_refuses_and_stop_cancels_queued() {
    static ENTRIES: [abi::Entry; 1] = [probe_entry];
    let app = AppLibraries::linked(&ENTRIES, "");

    CLOSURE_RAN.store(false, Ordering::SeqCst);
    let (tx, rx) = mpsc::channel::<()>();
    let mut libs = Libraries::<u64>::new(move || {
        let _ = tx.send(());
    });
    let empty_slot: DesktopPlatformMainSlot = Arc::default();
    unsafe {
        libs.install(&app, &abi::Platform::NONE, |_| {
            let s = empty_slot.clone();
            Ok((
                move |replies: Replies| {
                    ServiceBundle::new(NoNetwork(replies.clone()), replies)
                        .with_platform_main(DesktopPlatformMainBackend::new(s))
                },
                (),
            ))
        })
        .unwrap();
    }
    assert!(libs.ask(1, 1, "run_main", Value::list(vec![]).to_bytes()));
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut reply = None;
    while reply.is_none() && Instant::now() < deadline {
        for (id, rep) in libs.answers() {
            if id == 1 {
                reply = Some(rep);
            }
        }
        if reply.is_none() {
            let _ = rx.recv_timeout(Duration::from_millis(10));
        }
    }
    drop(libs);
    assert!(
        !CLOSURE_RAN.load(Ordering::SeqCst),
        "DesktopPlatformMainBackend without hook MUST NOT run closure on turn thread"
    );
    match reply.expect("expected refusal reply") {
        Reply::Called(Err(fail)) => assert_eq!(fail.failure_code(), "E_UNAVAILABLE"),
        other => panic!("expected E_UNAVAILABLE, got {other:?}"),
    }

    CLOSURE_RAN.store(false, Ordering::SeqCst);
    let queued: Arc<Mutex<Vec<(MainClosure, DesktopPlatformMainDone)>>> = Arc::default();
    let (q_tx, q_rx) = mpsc::channel::<()>();
    let q_c = queued.clone();
    let hook: DesktopPlatformMainHook = Arc::new(move |c, done| {
        q_c.lock().unwrap().push((c, done));
        let _ = q_tx.send(());
    });
    let slot: DesktopPlatformMainSlot = Arc::new(Mutex::new(Some(hook)));
    let (tx2, _rx2) = mpsc::channel::<()>();
    let mut libs2 = Libraries::<u64>::new(move || {
        let _ = tx2.send(());
    });
    unsafe {
        libs2
            .install(&app, &abi::Platform::NONE, |_| {
                let s = slot.clone();
                Ok((
                    move |replies: Replies| {
                        ServiceBundle::new(NoNetwork(replies.clone()), replies)
                            .with_platform_main(DesktopPlatformMainBackend::new(s))
                    },
                    (),
                ))
            })
            .unwrap();
    }
    assert!(libs2.ask(1, 1, "run_main", Value::list(vec![]).to_bytes()));
    q_rx.recv_timeout(Duration::from_secs(2))
        .expect("closure should queue on desktop hook");
    libs2.retain(|_| false);
    std::thread::sleep(Duration::from_millis(50));
    for (c, done) in queued.lock().unwrap().drain(..) {
        let handles = abi::PlatformHandles::empty(abi::platform_kind::LINUX);
        c.run_with(&handles);
        done(Ok(()));
    }
    drop(libs2);
    assert!(
        !CLOSURE_RAN.load(Ordering::SeqCst),
        "DesktopPlatformMainBackend::stop must stop a queued closure from running"
    );
}

#[test]
fn desktop_ordinary_poll_holds_latest_stream_samples_until_frame_flush() {
    unsafe extern "C" fn open_s(_: *const abi::Host) -> *mut c_void {
        Box::into_raw(Box::new(Vec::<u8>::new())).cast()
    }
    unsafe extern "C" fn turn_s(
        app: *mut c_void,
        events: *const abi::Batch,
        work: *mut abi::Batch,
    ) -> i32 {
        let records = &mut *app.cast::<Vec<u8>>();
        records.clear();
        let ev = &*events;
        let bytes = if ev.records.data.is_null() {
            &[][..]
        } else {
            std::slice::from_raw_parts(ev.records.data, ev.records.length)
        };
        let mut out = Vec::new();
        if let Ok(Value::List(list)) = Value::from_bytes(bytes) {
            for item in list.iter() {
                if let Value::List(f) = item {
                    if matches!(f.first(), Some(Value::Number(k)) if *k as u8 == abi::event::CALL) {
                        let id = f.get(1).cloned().unwrap_or(Value::Number(1.0));
                        out.push(Value::list(vec![
                            Value::Number(f64::from(abi::work::STREAM_OPEN)),
                            id.clone(),
                            Value::Number(f64::from(abi::stream_kind::LATEST)),
                            Value::Number(1.0),
                        ]));
                        out.push(Value::list(vec![
                            Value::Number(f64::from(abi::work::STREAM_EMIT)),
                            id,
                            Value::Number(42.0),
                        ]));
                    }
                }
            }
        }
        *records = Value::list(out).to_bytes();
        (*work).records = abi::Bytes {
            data: records.as_ptr(),
            length: records.len(),
        };
        (*work).views = std::ptr::null();
        (*work).view_count = 0;
        0
    }
    unsafe extern "C" fn rel_s(_: *mut c_void) {}
    unsafe extern "C" fn close_s(app: *mut c_void) {
        drop(Box::from_raw(app.cast::<Vec<u8>>()));
    }
    extern "C" fn stream_entry(_: *const abi::Platform) -> *const abi::Library {
        static EXPORTS: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        let exports = EXPORTS.get_or_init(|| {
            Value::list(vec![Value::list(vec![
                Value::Number(f64::from(abi::export::SOURCE)),
                Value::str("prices"),
                Value::str(""),
            ])])
            .to_bytes()
        });
        static LIB: std::sync::OnceLock<abi::Library> = std::sync::OnceLock::new();
        LIB.get_or_init(|| abi::Library {
            version: abi::VERSION,
            size: std::mem::size_of::<abi::Library>() as u32,
            exports: abi::Bytes {
                data: exports.as_ptr(),
                length: exports.len(),
            },
            functions: std::ptr::null(),
            function_count: 0,
            open: open_s,
            turn: turn_s,
            release: rel_s,
            close: close_s,
            drop_view: None,
        })
    }
    static ENTRIES: [abi::Entry; 1] = [stream_entry];
    let app: &'static AppLibraries = Box::leak(Box::new(AppLibraries::linked(&ENTRIES, "")));
    let plan = exact_plan::builder::PlanBuilder::new(0, 0)
        .finish()
        .unwrap();
    let mb = Arc::new(Mailbox::default());
    let (wake_tx, wake_rx) = mpsc::channel::<()>();
    mb.wake_with(Box::new(move || {
        let _ = wake_tx.send(());
    }));
    let mut app_code = AppCode::open_linked(
        app,
        &plan,
        false,
        AppIdentity::new("test.desktop.streams", false),
    )
    .unwrap();
    let ans = Answer::to(1, mb.clone());
    assert!(app_code
        .dispatch_bytes("prices", &Value::list(vec![]).to_bytes(), ans)
        .is_none());

    let _ = wake_rx.recv_timeout(Duration::from_secs(2));
    std::thread::sleep(Duration::from_millis(30));
    app_code.poll();
    let items = mb.take(true);
    let saw_opened = items.iter().any(|m| {
        matches!(
            m,
            Mail::Compiled(CompiledMail::StreamOpened { call: 1, .. })
        )
    });
    let saw_sample = items.iter().any(|m| {
        matches!(
            m,
            Mail::Compiled(CompiledMail::StreamSample { call: 1, .. })
        )
    });
    assert!(
        saw_opened,
        "StreamOpened must go immediately on ordinary poll"
    );
    assert!(
        !saw_sample,
        "latest-value sample MUST NOT flush on ordinary poll() before a display frame"
    );
    assert!(app_code.has_pending_latest_streams());
    app_code.poll_frame();
    let frame_items = mb.take(true);
    assert!(
        frame_items.iter().any(|m| matches!(
            m,
            Mail::Compiled(CompiledMail::StreamSample { call: 1, .. })
        )),
        "poll_frame() must flush the coalesced latest-value sample"
    );
    assert!(!app_code.has_pending_latest_streams());
}

#[cfg(feature = "app-code-timers")]
#[test]
fn single_opener_composes_services_packages_and_platform_main() {
    struct ComboState {
        records: Vec<u8>,
        closure: Vec<u8>,
        views: Vec<abi::View>,
        call_id: u64,
        got_timer: bool,
        got_pkg: bool,
        got_plat: bool,
    }
    unsafe extern "C" fn cb(_: *mut c_void, _: *const abi::PlatformHandles) {}
    unsafe extern "C" fn drop_combo(_: *mut c_void) {}
    unsafe extern "C" fn open_c(_: *const abi::Host) -> *mut c_void {
        Box::into_raw(Box::new(ComboState {
            records: Vec::new(),
            closure: Vec::new(),
            views: Vec::new(),
            call_id: 0,
            got_timer: false,
            got_pkg: false,
            got_plat: false,
        }))
        .cast()
    }
    unsafe extern "C" fn turn_c(
        app: *mut c_void,
        events: *const abi::Batch,
        work: *mut abi::Batch,
    ) -> i32 {
        let st = &mut *app.cast::<ComboState>();
        st.records.clear();
        st.views.clear();
        let ev = &*events;
        let bytes = if ev.records.data.is_null() {
            &[][..]
        } else {
            std::slice::from_raw_parts(ev.records.data, ev.records.length)
        };
        let mut out = Vec::new();
        if let Ok(Value::List(list)) = Value::from_bytes(bytes) {
            for item in list.iter() {
                let Value::List(f) = item else { continue };
                let Some(Value::Number(kind)) = f.first() else {
                    continue;
                };
                match *kind as u8 {
                    k if k == abi::event::CALL => {
                        let id = f.get(1).and_then(|v| match v {
                            Value::Number(n) => Some(*n as u64),
                            _ => None,
                        });
                        if let Some(id) = id {
                            st.call_id = id;
                            // 1) Timer service request (timer_id = 10, 1ms)
                            out.push(Value::list(vec![
                                Value::Number(f64::from(abi::work::TIMER_SET)),
                                Value::Number(id as f64),
                                Value::Number(10.0),
                                Value::Number(0.0),
                                Value::Number(1_000_000.0),
                            ]));
                            // 2) Device package call (req = 11)
                            out.push(Value::list(vec![
                                Value::Number(f64::from(abi::work::PACKAGE_CALL)),
                                Value::Number(id as f64),
                                Value::Number(11.0),
                                Value::str("@exact/probe"),
                                Value::str("ping"),
                                Value::list(vec![]),
                                Value::list(vec![]),
                            ]));
                            // 3) Platform main-thread hook (req = 12, view 0)
                            let raw = abi::MainClosureRaw {
                                run: cb,
                                drop_ctx: drop_combo,
                                user_data: std::ptr::null_mut(),
                            };
                            st.closure = std::slice::from_raw_parts(
                                (&raw as *const abi::MainClosureRaw).cast::<u8>(),
                                std::mem::size_of::<abi::MainClosureRaw>(),
                            )
                            .to_vec();
                            st.views.push(abi::View {
                                handle: 0,
                                bytes: abi::Bytes {
                                    data: st.closure.as_ptr(),
                                    length: st.closure.len(),
                                },
                            });
                            out.push(Value::list(vec![
                                Value::Number(f64::from(abi::work::PLATFORM_MAIN)),
                                Value::Number(id as f64),
                                Value::Number(12.0),
                                Value::Number(0.0),
                            ]));
                        }
                    }
                    k if k == abi::event::TIMER_FIRED => {
                        if matches!(f.get(1), Some(Value::Number(n)) if *n as u64 == 10) {
                            st.got_timer = true;
                        }
                    }
                    k if k == abi::event::PACKAGE_RESULT => {
                        if matches!(f.get(1), Some(Value::Number(n)) if *n as u64 == 11)
                            && matches!(f.get(2), Some(Value::Bool(true)))
                        {
                            st.got_pkg = true;
                        }
                    }
                    k if k == abi::event::PLATFORM_MAIN_RESULT => {
                        if matches!(f.get(1), Some(Value::Number(n)) if *n as u64 == 12)
                            && matches!(f.get(2), Some(Value::Bool(true)))
                        {
                            st.got_plat = true;
                        }
                    }
                    _ => {}
                }
                if st.got_timer && st.got_pkg && st.got_plat && st.call_id != 0 {
                    out.push(Value::list(vec![
                        Value::Number(f64::from(abi::work::ANSWER)),
                        Value::Number(st.call_id as f64),
                        Value::str("all-three-ok"),
                    ]));
                    st.call_id = 0;
                }
            }
        }
        st.records = Value::list(out).to_bytes();
        (*work).records = abi::Bytes {
            data: st.records.as_ptr(),
            length: st.records.len(),
        };
        (*work).views = st.views.as_ptr();
        (*work).view_count = st.views.len();
        0
    }
    unsafe extern "C" fn rel_c(_: *mut c_void) {}
    unsafe extern "C" fn close_c(app: *mut c_void) {
        drop(Box::from_raw(app.cast::<ComboState>()));
    }
    extern "C" fn combo_entry(_: *const abi::Platform) -> *const abi::Library {
        static EXPORTS: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        let exports = EXPORTS.get_or_init(|| {
            Value::list(vec![Value::list(vec![
                Value::Number(f64::from(abi::export::SOURCE)),
                Value::str("combo"),
                Value::str(""),
            ])])
            .to_bytes()
        });
        static LIB: std::sync::OnceLock<abi::Library> = std::sync::OnceLock::new();
        LIB.get_or_init(|| abi::Library {
            version: abi::VERSION,
            size: std::mem::size_of::<abi::Library>() as u32,
            exports: abi::Bytes {
                data: exports.as_ptr(),
                length: exports.len(),
            },
            functions: std::ptr::null(),
            function_count: 0,
            open: open_c,
            turn: turn_c,
            release: rel_c,
            close: close_c,
            drop_view: None,
        })
    }

    struct StubPackages;
    impl DesktopPackageHost for StubPackages {
        fn call(&self, token: Token, _req: PackageCallRequest, replies: &Replies) {
            replies.give_service(
                token,
                ServiceReply::Package(Ok(PackageReply {
                    value: Value::str("pong").to_bytes(),
                    views: Vec::new(),
                })),
            );
        }
        fn stop(&self, _token: Token) {}
        fn subscribe(
            &self,
            _opening: u64,
            _sub_id: u64,
            _req: PackageSubscribeRequest,
            _replies: &Replies,
        ) {
        }
        fn unsubscribe(&self, _opening: u64, _sub_id: u64) {}
        fn close_opening(&self, _opening: u64) {}
    }

    static ENTRIES: [abi::Entry; 1] = [combo_entry];
    let app: &'static AppLibraries = Box::leak(Box::new(AppLibraries::linked(&ENTRIES, "")));
    let plan = exact_plan::builder::PlanBuilder::new(0, 0)
        .finish()
        .unwrap();
    let mut app_code = AppCode::open_linked(
        app,
        &plan,
        false,
        AppIdentity::new("test.desktop.combo", false),
    )
    .unwrap();
    app_code.set_package_host(Arc::new(StubPackages));
    app_code.attach_platform_main(Arc::new(|closure, done| {
        let handles = abi::PlatformHandles::empty(abi::platform_kind::LINUX);
        closure.run_with(&handles);
        done(Ok(()));
    }));
    let out = app_code
        .run_source_blocking("combo", &[], Duration::from_secs(3))
        .expect("combo source must succeed with timer + package + platform_main");
    assert_eq!(out, Value::str("all-three-ok"));
}

#[test]
fn app_identity_separates_dev_and_matches_api_app_dir() {
    let prod = AppIdentity::new("com.example.identity", false);
    let dev = AppIdentity::new("com.example.identity", true);
    let prod_dir = crate::app_code_services::app_data_dir(&prod);
    let dev_dir = crate::app_code_services::app_data_dir(&dev);
    assert_ne!(
        prod_dir, dev_dir,
        "dev and prod identities must not share a directory"
    );
    assert_eq!(
        prod_dir,
        exact_linux_api::desktop_app_dir("com.example.identity", false)
    );
    assert_eq!(
        dev_dir,
        exact_linux_api::desktop_app_dir("com.example.identity", true)
    );
    #[cfg(feature = "app-code-http")]
    {
        assert_eq!(crate::library_http::app_state_dir(&prod), prod_dir);
        assert_eq!(crate::library_http::app_state_dir(&dev), dev_dir);
    }
}

#[cfg(feature = "app-code-life")]
#[test]
fn b8_suspend_resume_while_window_inactive_never_sends_foreground() {
    static SEEN_LIFE: Mutex<Vec<u8>> = Mutex::new(Vec::new());

    unsafe extern "C" fn open_life(_: *const abi::Host) -> *mut c_void {
        Box::into_raw(Box::new(Vec::<u8>::new())).cast()
    }
    unsafe extern "C" fn turn_life(
        app: *mut c_void,
        events: *const abi::Batch,
        work: *mut abi::Batch,
    ) -> i32 {
        let buf = &mut *app.cast::<Vec<u8>>();
        buf.clear();
        let ev = &*events;
        let bytes = if ev.records.data.is_null() {
            &[][..]
        } else {
            std::slice::from_raw_parts(ev.records.data, ev.records.length)
        };
        let mut out = Vec::new();
        if let Ok(Value::List(items)) = Value::from_bytes(bytes) {
            for item in items.iter() {
                let Value::List(fields) = item else { continue };
                let Some(Value::Number(k)) = fields.first() else {
                    continue;
                };
                if *k as u8 == abi::event::LIFE {
                    if let Some(Value::Number(kind)) = fields.get(1) {
                        SEEN_LIFE.lock().unwrap().push(*kind as u8);
                    }
                } else if *k as u8 == abi::event::CALL {
                    let id = match fields.get(1) {
                        Some(Value::Number(n)) => *n,
                        _ => 1.0,
                    };
                    out.push(Value::list(vec![
                        Value::Number(f64::from(abi::work::ANSWER)),
                        Value::Number(id),
                        Value::Unit,
                    ]));
                }
            }
        }
        *buf = Value::list(out).to_bytes();
        (*work).records = abi::Bytes {
            data: buf.as_ptr(),
            length: buf.len(),
        };
        (*work).views = std::ptr::null();
        (*work).view_count = 0;
        0
    }
    unsafe extern "C" fn close_life(app: *mut c_void) {
        drop(Box::from_raw(app.cast::<Vec<u8>>()));
    }
    extern "C" fn life_entry(_: *const abi::Platform) -> *const abi::Library {
        static EXPORTS: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        let exports = EXPORTS.get_or_init(|| {
            Value::list(vec![Value::list(vec![
                Value::Number(f64::from(abi::export::SOURCE)),
                Value::str("ping"),
                Value::str(""),
            ])])
            .to_bytes()
        });
        static LIB: std::sync::OnceLock<abi::Library> = std::sync::OnceLock::new();
        LIB.get_or_init(|| abi::Library {
            version: abi::VERSION,
            size: std::mem::size_of::<abi::Library>() as u32,
            exports: abi::Bytes {
                data: exports.as_ptr(),
                length: exports.len(),
            },
            functions: std::ptr::null(),
            function_count: 0,
            open: open_life,
            turn: turn_life,
            release: release_probe,
            close: close_life,
            drop_view: None,
        })
    }

    SEEN_LIFE.lock().unwrap().clear();
    static ENTRIES: [abi::Entry; 1] = [life_entry];
    let app: &'static AppLibraries = Box::leak(Box::new(AppLibraries::linked(&ENTRIES, "")));
    let plan = exact_plan::builder::PlanBuilder::new(0, 0)
        .finish()
        .unwrap();
    let mut app_code = AppCode::open_linked(
        app,
        &plan,
        false,
        AppIdentity::new("test.desktop.b8", false),
    )
    .unwrap();
    let pusher = app_code.life_pusher();
    // Open the library first.
    app_code
        .run_source_blocking("ping", &[], Duration::from_secs(2))
        .unwrap();
    // 1. Window becomes inactive -> BACKGROUND.
    crate::Calls::window_active(&mut app_code, false);
    // 2. System suspends then resumes while window is STILL inactive -> zero FOREGROUND.
    pusher.set_system_awake(false);
    pusher.set_system_awake(true);
    // 3. Session locks then unlocks while window is STILL inactive -> zero FOREGROUND.
    pusher.set_session_unlocked(false);
    pusher.set_session_unlocked(true);
    app_code
        .run_source_blocking("ping", &[], Duration::from_secs(2))
        .unwrap();
    let seen = SEEN_LIFE.lock().unwrap().clone();
    assert_eq!(
        seen,
        vec![abi::life_kind::BACKGROUND],
        "suspend/resume or lock/unlock while window is inactive must emit only one BACKGROUND; got {seen:?}"
    );
    // 4. Window regains focus -> FOREGROUND; lock + suspend + resume (still locked) -> only BACKGROUND until unlock.
    SEEN_LIFE.lock().unwrap().clear();
    crate::Calls::window_active(&mut app_code, true);
    crate::Calls::window_active(&mut app_code, true); // duplicate ignored
    pusher.set_session_unlocked(false);
    pusher.set_system_awake(false);
    pusher.set_system_awake(true); // still locked -> stays BACKGROUND
    assert!(!pusher.is_foreground());
    pusher.set_session_unlocked(true); // unlocked with focused window -> FOREGROUND
    assert!(pusher.is_foreground());
    app_code
        .run_source_blocking("ping", &[], Duration::from_secs(2))
        .unwrap();
    let seen2 = SEEN_LIFE.lock().unwrap().clone();
    assert_eq!(
        seen2,
        vec![
            abi::life_kind::FOREGROUND,
            abi::life_kind::BACKGROUND,
            abi::life_kind::FOREGROUND,
        ],
        "expected deduped FG -> BG -> FG sequence; got {seen2:?}"
    );
}
