//! Windows headless integration tests and direct-vs-Exact benchmarks for the five compiled
//! app-code services (`timers`, `life`, `secrets`, `files`, `background`) in Rust and C
//! (LLP 1279 step 5d). Opens ZERO visible windows on the signed-in desktop (LLP 1197.001).
#![cfg(windows)]

use display as exact_linux;
#[path = "../../linux/tests/desktop_services/common.rs"]
mod common;

use common::{
    bench_files_common, build_suite_row, call_text, median_us, open_suite_app, p95_us,
    verify_files_row, verify_secrets_roundtrip, verify_timers_row, BuiltSuiteApp,
};
use exact_library_build::Host as BuildHost;
use exact_linux::{
    app_code_services::{
        clean_background_schedules,
        service_files::{DirAssetBackend, FileChange, HostFileService, PickedBackend},
        service_secrets::native::{HardwareKeyStore, KeyOptions, NativeSecretStore, SecretOptions},
        service_timers::OsTimerScheduler,
        windows_background, windows_files, windows_secrets,
    },
    Calls,
};
use exact_plan::Value;
use std::{
    ffi::c_void,
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    ptr,
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

fn bench_windows_timers() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateWaitableTimerExW(a: *const c_void, n: *const u16, f: u32, acc: u32)
            -> *mut c_void;
        fn SetWaitableTimerEx(
            t: *mut c_void,
            d: *const i64,
            p: i32,
            r: *const c_void,
            arg: *mut c_void,
            w: *const c_void,
            tol: u32,
        ) -> i32;
        fn WaitForSingleObject(h: *mut c_void, ms: u32) -> u32;
        fn CloseHandle(h: *mut c_void) -> i32;
    }
    let timer = unsafe { CreateWaitableTimerExW(ptr::null(), ptr::null(), 0x3, 0x001F_0003) };
    assert!(!timer.is_null());
    let (tx, rx) = mpsc::channel::<u64>();
    let sched = OsTimerScheduler::new(move |id| {
        let _ = tx.send(id);
    });
    assert!(sched.is_high_resolution());
    for delay_ms in [2u64, 5, 10] {
        let (delay, due) = (
            Duration::from_millis(delay_ms),
            -((delay_ms as i64) * 10_000),
        );
        for w in 0..3u64 {
            assert_ne!(
                unsafe {
                    SetWaitableTimerEx(timer, &due, 0, ptr::null(), ptr::null_mut(), ptr::null(), 0)
                },
                0
            );
            unsafe { WaitForSingleObject(timer, 2_000) };
            sched.set(w + 1, delay);
            let _ = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        }
        let (mut direct_over, mut exact_over) = (Vec::with_capacity(20), Vec::with_capacity(20));
        for i in 0..20u64 {
            let t0 = Instant::now();
            assert_ne!(
                unsafe {
                    SetWaitableTimerEx(timer, &due, 0, ptr::null(), ptr::null_mut(), ptr::null(), 0)
                },
                0
            );
            unsafe { WaitForSingleObject(timer, 2_000) };
            direct_over.push(t0.elapsed().saturating_sub(delay).as_secs_f64() * 1e6);

            let t1 = Instant::now();
            sched.set(100 + i, delay);
            assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), 100 + i);
            exact_over.push(t1.elapsed().saturating_sub(delay).as_secs_f64() * 1e6);
        }
        let (dm, dp, em, ep) = (
            median_us(&mut direct_over),
            p95_us(&mut direct_over),
            median_us(&mut exact_over),
            p95_us(&mut exact_over),
        );
        println!("[WIN_BENCH] timers_{delay_ms}ms direct_overshoot_med={dm:.1}us (p95={dp:.1}us) exact_overshoot_med={em:.1}us (p95={ep:.1}us) delta={:+.1}us", em - dm);
    }
    unsafe { CloseHandle(timer) };
}

fn bench_windows_life(life_built: &BuiltSuiteApp) {
    #[repr(C)]
    struct ReasonContext {
        version: u32,
        flags: u32,
        reason: *const u16,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn PowerCreateRequest(ctx: *const ReasonContext) -> *mut c_void;
        fn PowerSetRequest(req: *mut c_void, kind: i32) -> i32;
        fn PowerClearRequest(req: *mut c_void, kind: i32) -> i32;
        fn CloseHandle(h: *mut c_void) -> i32;
    }
    let reason: Vec<u16> = "bench\0".encode_utf16().collect();
    let mut direct_us = Vec::with_capacity(50);
    for _ in 0..50 {
        let t0 = Instant::now();
        let ctx = ReasonContext {
            version: 0,
            flags: 1,
            reason: reason.as_ptr(),
        };
        unsafe {
            let h = PowerCreateRequest(&ctx);
            assert!(!h.is_null());
            let _ = PowerSetRequest(h, 1);
            let _ = PowerClearRequest(h, 1);
            CloseHandle(h);
        }
        direct_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    let mut app = open_suite_app(life_built, None);
    let _ = call_text(&mut app, "probeBgTask", vec![]);
    let mut exact_us = Vec::with_capacity(50);
    for _ in 0..50 {
        let t0 = Instant::now();
        assert_eq!(call_text(&mut app, "probeBgTask", vec![]), "life-ok");
        exact_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    let (d, e) = (median_us(&mut direct_us), median_us(&mut exact_us));
    println!(
        "[WIN_BENCH] life_power_request direct_med={d:.1}us exact_med={e:.1}us ratio={:.2}x",
        e / d.max(0.1)
    );
}

fn bench_windows_secrets(dpapi_dir: &Path) {
    #[repr(C)]
    struct CredentialW {
        flags: u32,
        ty: u32,
        target: *mut u16,
        comment: *mut u16,
        written: u64,
        size: u32,
        blob: *mut u8,
        persist: u32,
        ac: u32,
        attrs: *mut c_void,
        alias: *mut u16,
        user: *mut u16,
    }
    #[repr(C)]
    struct DataBlob {
        cb: u32,
        pb: *mut u8,
    }
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn CredWriteW(c: *const CredentialW, f: u32) -> i32;
        fn CredReadW(t: *const u16, ty: u32, f: u32, out: *mut *mut CredentialW) -> i32;
        fn CredDeleteW(t: *const u16, ty: u32, f: u32) -> i32;
        fn CredFree(b: *mut c_void);
    }
    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            i: *mut DataBlob,
            d: *const u16,
            e: *mut DataBlob,
            r: *mut c_void,
            p: *mut c_void,
            f: u32,
            o: *mut DataBlob,
        ) -> i32;
        fn CryptUnprotectData(
            i: *mut DataBlob,
            d: *mut *mut u16,
            e: *mut DataBlob,
            r: *mut c_void,
            p: *mut c_void,
            f: u32,
            o: *mut DataBlob,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(p: *mut c_void) -> *mut c_void;
    }

    let mut target: Vec<u16> = "exact:dev.exact.bench.direct:k\0".encode_utf16().collect();
    let mut payload = vec![b'C'; 256];
    let mk = |t: &mut Vec<u16>, p: &mut Vec<u8>| CredentialW {
        flags: 0,
        ty: 1,
        target: t.as_mut_ptr(),
        comment: ptr::null_mut(),
        written: 0,
        size: p.len() as u32,
        blob: p.as_mut_ptr(),
        persist: 2,
        ac: 0,
        attrs: ptr::null_mut(),
        alias: ptr::null_mut(),
        user: ptr::null_mut(),
    };
    let use_credman = unsafe { CredWriteW(&mk(&mut target, &mut payload), 0) != 0 };
    if use_credman {
        unsafe { CredDeleteW(target.as_ptr(), 1, 0) };
    }

    let (mut direct_us, direct_file) =
        (Vec::with_capacity(20), dpapi_dir.join("direct-bench.dpapi"));
    for _ in 0..20 {
        let t0 = Instant::now();
        unsafe {
            if use_credman {
                let c = mk(&mut target, &mut payload);
                assert_ne!(CredWriteW(&c, 0), 0);
                let mut out = ptr::null_mut();
                assert_ne!(CredReadW(target.as_ptr(), 1, 0, &mut out), 0);
                CredFree(out.cast());
                assert_ne!(CredDeleteW(target.as_ptr(), 1, 0), 0);
            } else {
                let (mut ib, mut ob) = (
                    DataBlob {
                        cb: payload.len() as u32,
                        pb: payload.as_mut_ptr(),
                    },
                    DataBlob {
                        cb: 0,
                        pb: ptr::null_mut(),
                    },
                );
                assert_ne!(
                    CryptProtectData(
                        &mut ib,
                        target.as_ptr(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                        1,
                        &mut ob
                    ),
                    0
                );
                fs::write(
                    &direct_file,
                    std::slice::from_raw_parts(ob.pb, ob.cb as usize),
                )
                .unwrap();
                LocalFree(ob.pb.cast());
                let mut enc = fs::read(&direct_file).unwrap();
                let (mut di, mut do_) = (
                    DataBlob {
                        cb: enc.len() as u32,
                        pb: enc.as_mut_ptr(),
                    },
                    DataBlob {
                        cb: 0,
                        pb: ptr::null_mut(),
                    },
                );
                assert_ne!(
                    CryptUnprotectData(
                        &mut di,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                        1,
                        &mut do_
                    ),
                    0
                );
                LocalFree(do_.pb.cast());
                let _ = fs::remove_file(&direct_file);
            }
        }
        direct_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }

    let store = windows_secrets::WindowsSecretStore::new(
        "dev.exact.bench.sec".into(),
        false,
        dpapi_dir.to_path_buf(),
    );
    let (opts, mut exact_us) = (SecretOptions::default(), Vec::with_capacity(20));
    for _ in 0..20 {
        let t0 = Instant::now();
        store.write("k", &payload, &opts).unwrap();
        assert_eq!(
            store.read("k", &opts).unwrap().unwrap().len(),
            payload.len()
        );
        store.delete("k", &opts).unwrap();
        exact_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    let (d, e) = (median_us(&mut direct_us), median_us(&mut exact_us));
    println!(
        "[WIN_BENCH] secrets_256b_{} direct_med={d:.1}us exact_med={e:.1}us ratio={:.2}x",
        if use_credman { "credman" } else { "dpapi" },
        e / d.max(0.1)
    );
}

fn bench_windows_background(bg_built: &BuiltSuiteApp) {
    let mut direct_us = Vec::with_capacity(5);
    for _ in 0..5 {
        let t0 = Instant::now();
        assert!(Command::new("schtasks")
            .creation_flags(0x0800_0000)
            .args([
                "/Create",
                "/TN",
                r"\Exact\dev.exact.bench.direct\sync",
                "/TR",
                r"C:\Windows\System32\cmd.exe /c exit 0",
                "/SC",
                "ONCE",
                "/ST",
                "23:59",
                "/F"
            ])
            .output()
            .unwrap()
            .status
            .success());
        assert!(Command::new("schtasks")
            .creation_flags(0x0800_0000)
            .args([
                "/Delete",
                "/TN",
                r"\Exact\dev.exact.bench.direct\sync",
                "/F"
            ])
            .output()
            .unwrap()
            .status
            .success());
        direct_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    let mut app = open_suite_app(
        bg_built,
        Some(PathBuf::from(r"C:\Windows\System32\cmd.exe")),
    );
    let mut exact_us = Vec::with_capacity(5);
    for _ in 0..5 {
        let t0 = Instant::now();
        assert!(call_text(&mut app, "scheduleWork", vec![]).starts_with("scheduled:"));
        assert_eq!(call_text(&mut app, "cancelWork", vec![]), "cancelled");
        exact_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    let _ = clean_background_schedules("dev.exact.suite.background", false);
    let (d, e) = (median_us(&mut direct_us), median_us(&mut exact_us));
    println!(
        "[WIN_BENCH] bg_schtasks_reg_unreg direct_med={d:.1}us exact_med={e:.1}us ratio={:.2}x",
        e / d.max(0.1)
    );
}

#[test]
fn windows_five_services_rust_c_and_benchmarks() {
    let release = cfg!(not(debug_assertions));
    let mode = if release { "release" } else { "debug" };
    println!("[WIN_SERVICES] mode={mode}");
    let _ = clean_background_schedules("dev.exact.suite.background", false);

    let tpm_probe = windows_secrets::probe_windows_tpm();
    let hello_probe = windows_secrets::probe_windows_hello();
    println!("[WIN_PROBES] tpm={tpm_probe:?} hello={hello_probe:?}");

    let (mut rust_life_built, mut rust_bg_built) = (None, None);
    for lang in ["rust", "c"] {
        verify_timers_row(&build_suite_row(
            "timers",
            lang,
            BuildHost::Windows,
            "windows",
            release,
        ));

        let life = build_suite_row("life", lang, BuildHost::Windows, "windows", release);
        {
            #[link(name = "user32")]
            unsafe extern "system" {
                fn FindWindowExW(p: isize, c: isize, cls: *const u16, name: *const u16) -> isize;
                fn SendMessageW(h: isize, msg: u32, wp: usize, lp: isize) -> isize;
            }
            let mut app = open_suite_app(&life, None);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "foreground");
            app.window_active(false);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "background");
            app.window_active(true);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "foreground");
            assert_eq!(call_text(&mut app, "probeBgTask", vec![]), "life-ok");

            let cls: Vec<u16> = "ExactWinLifeMessageWindow\0".encode_utf16().collect();
            let hwnd = unsafe { FindWindowExW(-3, 0, cls.as_ptr(), ptr::null()) };
            assert_ne!(hwnd, 0);
            for (msg, wp, want) in [
                (0x0218u32, 0x0004usize, "background"),
                (0x0218, 0x0012, "foreground"),
                (0x02B1, 0x7, "background"),
                (0x02B1, 0x8, "foreground"),
            ] {
                unsafe { SendMessageW(hwnd, msg, wp, 0) };
                assert_eq!(call_text(&mut app, "lifeStatus", vec![]), want);
            }
            // B.8: suspend+resume and lock+unlock while inactive must stay background.
            app.window_active(false);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "background");
            for (msg, wp) in [
                (0x0218u32, 0x0004usize),
                (0x0218, 0x0012),
                (0x02B1, 0x7),
                (0x02B1, 0x8),
            ] {
                unsafe { SendMessageW(hwnd, msg, wp, 0) };
            }
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "background");
            app.window_active(true);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "foreground");
        }
        if lang == "rust" {
            rust_life_built = Some(life);
        }

        verify_secrets_roundtrip(
            &build_suite_row("secrets", lang, BuildHost::Windows, "windows", release),
            tpm_probe.is_ok(),
            || {},
        );
        verify_files_row(
            &build_suite_row("files", lang, BuildHost::Windows, "windows", release),
            None,
        );

        let bg = build_suite_row("background", lang, BuildHost::Windows, "windows", release);
        {
            let bg_folders =
                windows_files::windows_app_folders("dev.exact.suite.background", false, None);
            let _ = fs::remove_file(bg_folders.data.join("private/bg-status.txt"));
            let mut app = open_suite_app(&bg, Some(PathBuf::from(r"C:\Windows\System32\cmd.exe")));
            assert_eq!(call_text(&mut app, "readWork", vec![]), "pending");
            assert!(call_text(&mut app, "scheduleWork", vec![]).starts_with("scheduled:"));
            assert!(windows_background::list_app_scheduled_tasks(
                "dev.exact.suite.background",
                false
            )
            .unwrap()
            .iter()
            .any(|t| t.contains("sync")));
            let mut headless = open_suite_app(&bg, None);
            assert_eq!(call_text(&mut headless, "bgTick", vec![]), "done");
            assert_eq!(call_text(&mut app, "readWork", vec![]), "bg-done");
            assert_eq!(call_text(&mut app, "cancelWork", vec![]), "cancelled");
            assert!(windows_background::list_app_scheduled_tasks(
                "dev.exact.suite.background",
                false
            )
            .unwrap_or_default()
            .is_empty());
            let _ = call_text(&mut app, "scheduleWork", vec![]);
            assert!(clean_background_schedules("dev.exact.suite.background", false).unwrap() >= 1);
            assert!(windows_background::list_app_scheduled_tasks(
                "dev.exact.suite.background",
                false
            )
            .unwrap_or_default()
            .is_empty());
        }
        if lang == "rust" {
            rust_bg_built = Some(bg);
        }
        println!("[WIN_SUITE] lang={lang} mode={mode} timers=ok life=ok secrets=ok files=ok background=ok");
    }

    // 2. Bookmarks + ReadDirectoryChangesW.
    {
        let tmp = tempfile::tempdir().unwrap();
        let target_file = tmp.path().join("picked-win.txt");
        fs::write(&target_file, "win-bookmark-ok").unwrap();
        let picker1 = windows_files::WindowsFilePicker::new(tmp.path().to_path_buf());
        let bm = picker1
            .make_bookmark_for_path(&target_file, true, false)
            .unwrap();
        drop(picker1);
        let picker2 = windows_files::WindowsFilePicker::new(tmp.path().to_path_buf());
        let reopened = picker2.open_picked(&bm, true).unwrap();
        assert_eq!(
            fs::read_to_string(reopened.path.unwrap()).unwrap(),
            "win-bookmark-ok"
        );

        let folders = windows_files::windows_app_folders("dev.exact.win.watch", false, None);
        let watch_dir = folders.data.join("watch-dir");
        fs::create_dir_all(&watch_dir).unwrap();
        let changes = Arc::new(Mutex::new(Vec::<FileChange>::new()));
        let cb = changes.clone();
        let svc = HostFileService::new(
            folders,
            Arc::new(DirAssetBackend::new(None)),
            Arc::new(picker2),
            move |ev| cb.lock().unwrap().push(ev),
        );
        let _wid = svc.watch(&watch_dir, true).unwrap();
        fs::write(watch_dir.join("changed.txt"), b"hello-win").unwrap();
        let dl = Instant::now() + Duration::from_secs(5);
        while !changes
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.path.ends_with("changed.txt"))
        {
            assert!(Instant::now() < dl);
            std::thread::sleep(Duration::from_millis(15));
        }
        svc.unwatch_all();
        println!("[WIN_NATIVE_HOOKS] hwnd_message_power_session=ok bookmark_relaunch=ok read_directory_changes_w=ok");
    }

    // 3. Direct TPM 2.0 PCP test.
    if tpm_probe.is_ok() {
        let tpm =
            windows_secrets::WindowsTpmKeyStore::new("dev.exact.win.tpm.direct".into(), false);
        let opts = KeyOptions::default();
        let _ = (tpm.delete("k1", &opts), tpm.delete("k2", &opts));
        let (k1, k2) = (
            tpm.make("k1", &opts).unwrap(),
            tpm.make("k2", &opts).unwrap(),
        );
        assert_eq!(k1.public_key.len(), 65);
        assert!(!tpm.sign("k1", b"tpm-challenge", &opts).unwrap().is_empty());
        let s1 = tpm.agree("k1", &k2.public_key, &opts).unwrap();
        assert_eq!(s1, tpm.agree("k2", &k1.public_key, &opts).unwrap());
        assert_eq!(s1.len(), 32);
        tpm.delete("k1", &opts).unwrap();
        tpm.delete("k2", &opts).unwrap();
        println!("[WIN_TPM] pcp_p256_sign_and_ecdh=ok");
    }

    // 4. B.6 non-blocking dispatch latency check on turn thread.
    {
        use exact_linux::app_code_services::library_session::{
            abi, services::BackgroundBackend, BgRequest, Replies, Token,
        };
        let mut bg = windows_background::WindowsTaskSchedulerBackend::new(
            "background.sync",
            "dev.exact.b6".into(),
            true,
            Some(PathBuf::from(r"C:\Windows\System32\cmd.exe")),
        );
        let replies = Replies::new(Arc::new(|| {}));
        let extra = Value::list(vec![
            Value::str("refresh"),
            Value::str("bgTick"),
            Value::Option(Some(Box::new(Value::Number(60_000.0)))),
            Value::Bool(false),
            Value::Bool(false),
        ])
        .to_bytes();
        let t0 = Instant::now();
        bg.handle(
            Token::new(1, 1),
            BgRequest {
                action: abi::bg_action::REGISTER,
                task_id: "t".into(),
                extra,
            },
            &replies,
        );
        let dispatch_us = t0.elapsed().as_secs_f64() * 1e6;
        println!("[WIN_BENCH] b6_bg_register_turn_dispatch={dispatch_us:.1}us");
        assert!(
            dispatch_us < 10_000.0,
            "register blocked turn thread: {dispatch_us:.1}us"
        );
        bg.handle(
            Token::new(1, 2),
            BgRequest {
                action: abi::bg_action::UNREGISTER,
                task_id: "t".into(),
                extra: Vec::new(),
            },
            &replies,
        );
        drop(bg);
        let _ = clean_background_schedules("dev.exact.b6", true);
    }

    let bench_dpapi = tempfile::tempdir().unwrap();
    bench_windows_timers();
    bench_windows_life(rust_life_built.as_ref().unwrap());
    bench_windows_secrets(bench_dpapi.path());
    let wf = windows_files::windows_app_folders("dev.exact.bench.files", false, None);
    let wp = Arc::new(windows_files::WindowsFilePicker::new(wf.data.clone()));
    bench_files_common("WIN_BENCH", wf, wp);
    bench_windows_background(rust_bg_built.as_ref().unwrap());
}
