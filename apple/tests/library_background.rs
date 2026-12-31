//! Integration test for the single unified windowless Apple compiled-code path
//! (`exact_library_background_run`) used by iOS `background_tasks`, `live_activities` `press`,
//! and macOS background tasks without an Ibex JavaScript engine (LLP 1266.003, LLP 1279).
#![cfg(all(exact_app_library, exact_app_background))]

use core::ffi::c_void;
use exact_app::__private::{Answer, Answering, App, RawTable as Table, Value};
use exact_app::Error;
use exact_apple_session::library_services::{
    bridge::{ExactAppleFolders, ExactAppleHttpHooks},
    exact_library_background_cancel_free, exact_library_background_cancel_new,
    exact_library_background_cancel_trigger, exact_library_background_run,
};
use exact_library_session::{abi, AppLibraries};
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

static DROPPED_APPS: OnceLock<Mutex<Option<Arc<(Mutex<bool>, Condvar)>>>> = OnceLock::new();
static STARTED_HANG: OnceLock<Mutex<Option<Arc<(Mutex<bool>, Condvar)>>>> = OnceLock::new();

#[derive(Default)]
struct BgApp;

impl Drop for BgApp {
    fn drop(&mut self) {
        if let Some(cell) = DROPPED_APPS.get() {
            if let Some(gate) = cell.lock().unwrap().as_ref() {
                *gate.0.lock().unwrap() = true;
                gate.1.notify_all();
            }
        }
    }
}

impl App for BgApp {
    fn call(self: Rc<Self>, source: &str, args: Vec<Value>, _: Vec<Table>) -> Answering {
        let source = source.to_owned();
        Box::pin(async move {
            match (source.as_str(), &args[..]) {
                ("syncFeed", []) => Ok(Answer::Value(Value::Text("done".into()))),
                ("syncSleep", []) => {
                    exact_app::sleep(Duration::from_millis(20)).await;
                    Ok(Answer::Value(Value::Text("done".into())))
                }
                ("syncFile", []) => {
                    let dirs = exact_app::files::dirs().await?;
                    let body = std::fs::read_to_string(dirs.data.join("note.txt"))
                        .map_err(|e| Error::code("E_IO", e.to_string()))?;
                    Ok(Answer::Value(Value::Text(body)))
                }
                ("syncHang", []) => {
                    if let Some(cell) = STARTED_HANG.get() {
                        if let Some(gate) = cell.lock().unwrap().as_ref() {
                            *gate.0.lock().unwrap() = true;
                            gate.1.notify_all();
                        }
                    }
                    std::future::pending::<()>().await;
                    unreachable!()
                }
                ("bumpActivity", [Value::Text(a), Value::Text(n), Value::Text(v)]) => {
                    Ok(Answer::Value(Value::Text(format!("{a}:{n}:{v}"))))
                }
                ("pressSleep", [Value::Text(a), Value::Text(n), Value::Text(v)]) => {
                    exact_app::sleep(Duration::from_millis(20)).await;
                    Ok(Answer::Value(Value::Text(format!("slept:{a}:{n}:{v}"))))
                }
                ("pressHang", [Value::Text(_), Value::Text(_), Value::Text(_)]) => {
                    if let Some(cell) = STARTED_HANG.get() {
                        if let Some(gate) = cell.lock().unwrap().as_ref() {
                            *gate.0.lock().unwrap() = true;
                            gate.1.notify_all();
                        }
                    }
                    std::future::pending::<()>().await;
                    unreachable!()
                }
                _ => Err(Error::code("E_UNKNOWN", source)),
            }
        })
    }
}

unsafe extern "C" fn bg_entry(_: *const abi::Platform) -> *const abi::Library {
    static LIB: OnceLock<abi::Library> = OnceLock::new();
    LIB.get_or_init(|| {
        exact_app::__private::library::<BgApp>(
            exact_app::__private::exports(&[
                "syncFeed",
                "syncSleep",
                "syncFile",
                "syncHang",
                "bumpActivity",
                "pressSleep",
                "pressHang",
            ]),
            &[],
        )
    })
}

unsafe extern "C" fn capture_reply(ctx: *mut c_void, ptr: *const u8, len: usize) {
    let out = &mut *(ctx as *mut Vec<u8>);
    out.clear();
    if !ptr.is_null() && len > 0 {
        out.extend_from_slice(std::slice::from_raw_parts(ptr, len));
    }
}

#[test]
fn compiled_library_answers_background_task_and_live_activity_press_without_ibex() {
    let plan = contract::compile(
        r#"component App:
  mutation synced as shape string
  mutation bumped as shape string
  action sync:
    send synced = syncFeed()
  action bump:
    send bumped = bumpActivity("act-1", "done", "ok")
  view:
    column:
      button "Sync" press=sync
      button "Bump" press=bump
"#,
    )
    .unwrap()
    .encode();

    let entries: &'static [abi::Entry] = &[bg_entry as abi::Entry];
    let libraries = AppLibraries::linked(entries, "");

    // 1. Background refresh handler through unified `exact_library_background_run`.
    let empty_args = exact_plan::Value::list(Vec::new()).to_bytes();
    let mut reply = Vec::new();
    let rc = unsafe {
        exact_library_background_run(
            plan.as_ptr(),
            plan.len(),
            &libraries,
            b"syncFeed".as_ptr(),
            b"syncFeed".len(),
            empty_args.as_ptr(),
            empty_args.len(),
            5_000,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            std::ptr::null(),
            (&mut reply as *mut Vec<u8>).cast(),
            Some(capture_reply),
        )
    };
    assert_eq!(rc, 0, "background refresh handler should succeed");
    assert_eq!(
        exact_plan::Value::from_bytes(&reply).unwrap(),
        exact_plan::Value::from("done")
    );

    // 2. Live Activity press handler with 3 string arguments.
    let press_args = exact_plan::Value::list(vec![
        exact_plan::Value::from("act-1"),
        exact_plan::Value::from("done"),
        exact_plan::Value::from("ok"),
    ])
    .to_bytes();
    reply.clear();
    let rc = unsafe {
        exact_library_background_run(
            plan.as_ptr(),
            plan.len(),
            &libraries,
            b"bumpActivity".as_ptr(),
            b"bumpActivity".len(),
            press_args.as_ptr(),
            press_args.len(),
            5_000,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            std::ptr::null(),
            (&mut reply as *mut Vec<u8>).cast(),
            Some(capture_reply),
        )
    };
    assert_eq!(rc, 0, "live activity press handler should succeed");
    assert_eq!(
        exact_plan::Value::from_bytes(&reply).unwrap(),
        exact_plan::Value::from("act-1:done:ok")
    );

    // 3. Handler not exported by compiled app code returns 2 so mixed hosts can fall back.
    reply.clear();
    let rc = unsafe {
        exact_library_background_run(
            plan.as_ptr(),
            plan.len(),
            &libraries,
            b"tsOnlyHandler".as_ptr(),
            b"tsOnlyHandler".len(),
            std::ptr::null(),
            0,
            5_000,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            std::ptr::null(),
            (&mut reply as *mut Vec<u8>).cast(),
            Some(capture_reply),
        )
    };
    assert_eq!(rc, 2, "non-compiled handler must return 2 for fallback");
    assert!(reply.is_empty());

    // 4. Timers (20 ms sleep) on both background_tasks and press handlers when enabled.
    #[cfg(exact_app_timers)]
    {
        for (handler, args, want) in [
            ("syncSleep", empty_args.as_slice(), "done"),
            ("pressSleep", press_args.as_slice(), "slept:act-1:done:ok"),
        ] {
            let t0 = Instant::now();
            reply.clear();
            let rc = unsafe {
                exact_library_background_run(
                    plan.as_ptr(),
                    plan.len(),
                    &libraries,
                    handler.as_ptr(),
                    handler.len(),
                    args.as_ptr(),
                    args.len(),
                    5_000,
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    std::ptr::null(),
                    0,
                    std::ptr::null(),
                    (&mut reply as *mut Vec<u8>).cast(),
                    Some(capture_reply),
                )
            };
            assert_eq!(rc, 0, "{handler} sleep must succeed");
            assert!(
                t0.elapsed() >= Duration::from_millis(15),
                "{handler} must actually sleep"
            );
            assert_eq!(
                exact_plan::Value::from_bytes(&reply).unwrap(),
                exact_plan::Value::from(want)
            );
        }
    }

    // 5. Files through `ExactAppleFolders` when enabled.
    #[cfg(exact_app_files)]
    {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let caches = dir.path().join("caches");
        let temp = dir.path().join("temp");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&caches).unwrap();
        std::fs::create_dir_all(&temp).unwrap();
        std::fs::write(data.join("note.txt"), "from-apple-folder").unwrap();
        let d = data.to_string_lossy().into_owned();
        let c = caches.to_string_lossy().into_owned();
        let t = temp.to_string_lossy().into_owned();
        let folders = ExactAppleFolders {
            data: d.as_ptr(),
            data_len: d.len(),
            caches: c.as_ptr(),
            caches_len: c.len(),
            temp: t.as_ptr(),
            temp_len: t.len(),
            shared: std::ptr::null(),
            shared_len: 0,
            assets: std::ptr::null(),
            assets_len: 0,
        };
        reply.clear();
        let rc = unsafe {
            exact_library_background_run(
                plan.as_ptr(),
                plan.len(),
                &libraries,
                b"syncFile".as_ptr(),
                b"syncFile".len(),
                empty_args.as_ptr(),
                empty_args.len(),
                5_000,
                std::ptr::null_mut(),
                &folders,
                std::ptr::null(),
                0,
                std::ptr::null(),
                (&mut reply as *mut Vec<u8>).cast(),
                Some(capture_reply),
            )
        };
        assert_eq!(
            rc, 0,
            "file read in headless background handler must succeed"
        );
        assert_eq!(
            exact_plan::Value::from_bytes(&reply).unwrap(),
            exact_plan::Value::from("from-apple-folder")
        );
    }

    // 6. Never-answering handler stopped at budget AND at expiration with carrier thread released.
    for (handler, args) in [
        ("syncHang", empty_args.as_slice()),
        ("pressHang", press_args.as_slice()),
    ] {
        // 6a. Stopped at budget.
        let dropped = Arc::new((Mutex::new(false), Condvar::new()));
        *DROPPED_APPS
            .get_or_init(|| Mutex::new(None))
            .lock()
            .unwrap() = Some(dropped.clone());
        let t0 = Instant::now();
        reply.clear();
        let rc = unsafe {
            exact_library_background_run(
                plan.as_ptr(),
                plan.len(),
                &libraries,
                handler.as_ptr(),
                handler.len(),
                args.as_ptr(),
                args.len(),
                40,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                std::ptr::null(),
                (&mut reply as *mut Vec<u8>).cast(),
                Some(capture_reply),
            )
        };
        assert_eq!(rc, 1, "{handler} must fail when budget expires");
        assert!(
            t0.elapsed() < Duration::from_secs(2),
            "{handler} must stop promptly at budget"
        );
        let guard = dropped.0.lock().unwrap();
        let (guard, _) = dropped
            .1
            .wait_timeout_while(guard, Duration::from_secs(2), |done| !*done)
            .unwrap();
        assert!(
            *guard,
            "{handler} carrier thread/app must be released on budget stop"
        );

        // 6b. Stopped at OS expiration via cancel handle.
        let dropped = Arc::new((Mutex::new(false), Condvar::new()));
        let started = Arc::new((Mutex::new(false), Condvar::new()));
        *DROPPED_APPS.get().unwrap().lock().unwrap() = Some(dropped.clone());
        *STARTED_HANG
            .get_or_init(|| Mutex::new(None))
            .lock()
            .unwrap() = Some(started.clone());
        let cancel_ptr = exact_library_background_cancel_new();
        let cancel_addr = cancel_ptr as usize;
        let started_t = started.clone();
        let canceller = std::thread::spawn(move || {
            let g = started_t.0.lock().unwrap();
            let (g, _) = started_t
                .1
                .wait_timeout_while(g, Duration::from_secs(2), |s| !*s)
                .unwrap();
            assert!(*g, "hanging handler did not start");
            unsafe { exact_library_background_cancel_trigger(cancel_addr as *mut c_void) };
        });
        let t0 = Instant::now();
        let rc = unsafe {
            exact_library_background_run(
                plan.as_ptr(),
                plan.len(),
                &libraries,
                handler.as_ptr(),
                handler.len(),
                args.as_ptr(),
                args.len(),
                10_000,
                cancel_ptr,
                std::ptr::null(),
                std::ptr::null(),
                0,
                std::ptr::null(),
                (&mut reply as *mut Vec<u8>).cast(),
                Some(capture_reply),
            )
        };
        canceller.join().unwrap();
        unsafe { exact_library_background_cancel_free(cancel_ptr) };
        assert_eq!(rc, 1, "{handler} must fail on expiration cancel");
        assert!(
            t0.elapsed() < Duration::from_secs(2),
            "{handler} must stop promptly on expiration"
        );
        let guard = dropped.0.lock().unwrap();
        let (guard, _) = dropped
            .1
            .wait_timeout_while(guard, Duration::from_secs(2), |done| !*done)
            .unwrap();
        assert!(
            *guard,
            "{handler} carrier thread/app must be released on expiration"
        );
    }
    *DROPPED_APPS.get().unwrap().lock().unwrap() = None;
    *STARTED_HANG.get().unwrap().lock().unwrap() = None;
}

#[cfg(exact_app_http)]
#[test]
fn compiled_live_activity_press_sends_granted_http_and_refuses_ungranted() {
    type Complete =
        unsafe extern "C" fn(*mut c_void, u64, bool, u16, *const u8, usize, *const u8, usize);
    type Release = unsafe extern "C" fn(*mut c_void);

    #[derive(Default)]
    struct HttpPressApp;

    impl App for HttpPressApp {
        fn call(self: Rc<Self>, source: &str, args: Vec<Value>, _: Vec<Table>) -> Answering {
            let source = source.to_owned();
            Box::pin(async move {
                match (source.as_str(), &args[..]) {
                    ("pressAct", [Value::Text(id), Value::Text(name), Value::Text(url)]) => {
                        let reply = exact_app::http::get(url).send().await?;
                        let body = String::from_utf8_lossy(&reply.body);
                        Ok(Answer::Value(Value::Text(format!("{id}:{name}:{body}"))))
                    }
                    _ => Err(Error::code("E_UNKNOWN", source)),
                }
            })
        }
    }

    unsafe extern "C" fn http_press_entry(_: *const abi::Platform) -> *const abi::Library {
        static LIB: OnceLock<abi::Library> = OnceLock::new();
        LIB.get_or_init(|| {
            exact_app::__private::library::<HttpPressApp>(
                exact_app::__private::exports(&["pressAct"]),
                &[],
            )
        })
    }

    struct StubPool {
        ctx: *mut c_void,
        deliver: Complete,
        done: Release,
    }
    unsafe extern "C" fn open_pool(
        ctx: *mut c_void,
        deliver: Complete,
        done: Release,
    ) -> *mut c_void {
        Box::into_raw(Box::new(StubPool { ctx, deliver, done })).cast()
    }
    unsafe extern "C" fn start_hop(
        pool: *mut c_void,
        id: u64,
        _url: *const u8,
        _url_len: usize,
        _req: *const u8,
        _req_len: usize,
        _flags: u8,
        _timeout_ms: u64,
    ) {
        let p = &*(pool as *const StubPool);
        let body = b"ok-from-press";
        let headers: &[u8] = &[];
        (p.deliver)(
            p.ctx,
            id,
            true,
            200,
            headers.as_ptr(),
            headers.len(),
            body.as_ptr(),
            body.len(),
        );
    }
    unsafe extern "C" fn cancel_hop(_pool: *mut c_void, _id: u64) {}
    unsafe extern "C" fn close_pool(pool: *mut c_void) {
        let p = Box::from_raw(pool as *mut StubPool);
        (p.done)(p.ctx);
    }

    let plan = contract::compile(
        r#"component App:
  resource r = pressAct("act-1", "done", "https://api.example.test/ping") as shape string else empty()
  view:
    text r
"#,
    )
    .unwrap()
    .encode();
    let entries: &'static [abi::Entry] = &[http_press_entry as abi::Entry];
    let libraries = AppLibraries::linked(entries, "net.fetch https://api.example.test");
    let http_hooks = ExactAppleHttpHooks {
        open: open_pool,
        start: start_hop,
        cancel: cancel_hop,
        close: close_pool,
    };

    // 1. Granted origin succeeds in a Live Activity press handler.
    let allowed_args = exact_plan::Value::list(vec![
        exact_plan::Value::from("act-1"),
        exact_plan::Value::from("done"),
        exact_plan::Value::from("https://api.example.test/ping"),
    ])
    .to_bytes();
    let mut reply = Vec::new();
    let rc = unsafe {
        exact_library_background_run(
            plan.as_ptr(),
            plan.len(),
            &libraries,
            b"pressAct".as_ptr(),
            b"pressAct".len(),
            allowed_args.as_ptr(),
            allowed_args.len(),
            5_000,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            &http_hooks,
            (&mut reply as *mut Vec<u8>).cast(),
            Some(capture_reply),
        )
    };
    assert_eq!(
        rc, 0,
        "granted HTTP request in compiled Live Activity press must succeed"
    );
    assert_eq!(
        exact_plan::Value::from_bytes(&reply).unwrap(),
        exact_plan::Value::from("act-1:done:ok-from-press")
    );

    // 2. Ungranted origin is refused by net.fetch grants.
    let denied_args = exact_plan::Value::list(vec![
        exact_plan::Value::from("act-1"),
        exact_plan::Value::from("done"),
        exact_plan::Value::from("https://denied.example.test/ping"),
    ])
    .to_bytes();
    reply.clear();
    let rc = unsafe {
        exact_library_background_run(
            plan.as_ptr(),
            plan.len(),
            &libraries,
            b"pressAct".as_ptr(),
            b"pressAct".len(),
            denied_args.as_ptr(),
            denied_args.len(),
            5_000,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            &http_hooks,
            (&mut reply as *mut Vec<u8>).cast(),
            Some(capture_reply),
        )
    };
    assert_eq!(
        rc, 1,
        "ungranted HTTP origin in compiled Live Activity press must be refused"
    );
}
