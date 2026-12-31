//! Windows headless integration tests and direct-vs-Exact benchmarks for the five compiled
//! app-code services (`timers`, `life`, `secrets`, `files`, `background`) in both Rust and C
//! (LLP 1279 step 5d). Opens ZERO visible windows on the signed-in desktop (LLP 1197.001).
#![cfg(windows)]

use display as exact_linux;
use exact_library_build::{build_shared, Host as BuildHost};
use exact_linux::{
    app_code::AppCode,
    app_code_services::{
        clean_background_schedules,
        service_files::{DirAssetBackend, FileChange, HostFileService, PickedBackend},
        service_secrets::native::{HardwareKeyStore, KeyOptions, NativeSecretStore, SecretOptions},
        service_timers::OsTimerScheduler,
        windows_background, windows_files, windows_secrets, DesktopServiceConfig,
    },
    Calls,
};
use exact_plan::{Plan, Value};
use std::{
    ffi::c_void,
    fs,
    path::{Path, PathBuf},
    ptr,
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn suite_dir(row: &str) -> PathBuf {
    workspace_root().join("app-library/suite").join(row)
}

fn encode_args(args: Vec<Value>) -> Vec<u8> {
    Value::list(args).to_bytes()
}

fn value_text(v: Value) -> String {
    v.text().to_owned()
}

struct BuiltSuiteApp {
    _dir: tempfile::TempDir,
    lib_path: PathBuf,
    plan: Plan,
    app_id: String,
}

fn build_suite_row(row: &str, lang: &str, release: bool) -> BuiltSuiteApp {
    let src = suite_dir(row);
    let tmp = tempfile::tempdir().expect("suite temp dir");
    let app_dir = tmp.path().join("app");
    let work_dir = tmp.path().join("work");
    fs::create_dir_all(&app_dir).unwrap();
    fs::create_dir_all(&work_dir).unwrap();

    fs::copy(src.join("app.contract"), app_dir.join("app.contract")).unwrap();
    fs::copy(src.join("app.json"), app_dir.join("app.json")).unwrap();
    let code_file = match lang {
        "rust" => "app.rs",
        "c" => "app.c",
        other => panic!("unsupported lang {other}"),
    };
    fs::copy(src.join(code_file), app_dir.join(code_file)).unwrap();

    let manifest_raw = fs::read_to_string(app_dir.join("app.json")).unwrap();
    let manifest_json: serde_json::Value = serde_json::from_str(&manifest_raw).unwrap();
    let app_id = manifest_json["app"]["id"]
        .as_str()
        .unwrap_or("dev.exact.suite")
        .to_owned();

    let compiled = contract::CompileSession::new()
        .compile_path_ported_for_target(&app_dir.join("app.contract"), "windows")
        .expect("compile suite contract");
    let contract::PortCompiled::Ordinary(plan, _) = compiled else {
        panic!("expected ordinary plan for {row}");
    };
    let plans =
        contract::app_code_plans(&app_dir, Some(&plan), Some("windows")).expect("app_code_plans");

    let lib_name = exact_library_build::library_file(BuildHost::Windows);
    let lib_path = work_dir.join(lib_name);
    build_shared(
        &app_dir,
        &workspace_root(),
        &work_dir.join("build"),
        BuildHost::Windows,
        exact_toolchain_api::TARGET,
        &manifest_json,
        Some(&plans),
        release,
        &lib_path,
    )
    .unwrap_or_else(|e| panic!("build_shared {row}/{lang} failed: {e}"));

    BuiltSuiteApp {
        _dir: tmp,
        lib_path,
        plan,
        app_id,
    }
}

fn open_suite_app(built: &BuiltSuiteApp, exe_path: Option<PathBuf>) -> AppCode {
    let mut cfg = DesktopServiceConfig::new(exact_linux::app_code::AppIdentity::new(
        built.app_id.clone(),
        false,
    ));
    if let Some(exe) = exe_path {
        cfg = cfg.with_exe(exe);
    }
    AppCode::open_file(&built.lib_path, None, &built.plan, false, cfg)
        .unwrap_or_else(|e| panic!("open {} failed: {e}", built.app_id))
}

fn call_text(app: &mut AppCode, source: &str, args: Vec<Value>) -> String {
    let raw = app
        .run_source_blocking(source, &encode_args(args), Duration::from_secs(20))
        .unwrap_or_else(|e| panic!("{source} failed: {e}"));
    value_text(raw)
}

fn median_us(samples: &mut [f64]) -> f64 {
    samples.sort_by(f64::total_cmp);
    samples[samples.len() / 2]
}

fn p95_us(samples: &mut [f64]) -> f64 {
    samples.sort_by(f64::total_cmp);
    let idx = ((samples.len() as f64) * 0.95).floor() as usize;
    samples[idx.min(samples.len() - 1)]
}

fn bench_windows_timers() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateWaitableTimerExW(
            attrs: *const c_void,
            name: *const u16,
            flags: u32,
            access: u32,
        ) -> *mut c_void;
        fn SetWaitableTimerEx(
            timer: *mut c_void,
            due: *const i64,
            period: i32,
            routine: *const c_void,
            arg: *mut c_void,
            wake: *const c_void,
            tol: u32,
        ) -> i32;
        fn WaitForSingleObject(handle: *mut c_void, ms: u32) -> u32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    const CREATE_WAITABLE_TIMER_MANUAL_RESET: u32 = 0x0000_0001;
    const CREATE_WAITABLE_TIMER_HIGH_RESOLUTION: u32 = 0x0000_0002;
    const TIMER_ALL_ACCESS: u32 = 0x001F_0003;

    let timer = unsafe {
        CreateWaitableTimerExW(
            ptr::null(),
            ptr::null(),
            CREATE_WAITABLE_TIMER_MANUAL_RESET | CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS,
        )
    };
    assert!(
        !timer.is_null(),
        "high-resolution waitable timer creation failed"
    );

    let (tx, rx) = mpsc::channel::<u64>();
    let sched = OsTimerScheduler::new(move |id| {
        let _ = tx.send(id);
    });
    assert!(
        sched.is_high_resolution(),
        "Windows OsTimerScheduler must use CREATE_WAITABLE_TIMER_HIGH_RESOLUTION"
    );

    for delay_ms in [2u64, 5, 10] {
        let delay = Duration::from_millis(delay_ms);
        let due_100ns = -((delay_ms as i64) * 10_000);
        for w in 0..3u64 {
            assert_ne!(
                unsafe {
                    SetWaitableTimerEx(
                        timer,
                        &due_100ns,
                        0,
                        ptr::null(),
                        ptr::null_mut(),
                        ptr::null(),
                        0,
                    )
                },
                0
            );
            unsafe { WaitForSingleObject(timer, 2_000) };
            sched.set(w + 1, delay);
            let _ = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        }
        let mut direct_over = Vec::with_capacity(20);
        let mut exact_over = Vec::with_capacity(20);
        for i in 0..20u64 {
            let t0 = Instant::now();
            assert_ne!(
                unsafe {
                    SetWaitableTimerEx(
                        timer,
                        &due_100ns,
                        0,
                        ptr::null(),
                        ptr::null_mut(),
                        ptr::null(),
                        0,
                    )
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
        let d_med = median_us(&mut direct_over);
        let d_p95 = p95_us(&mut direct_over);
        let e_med = median_us(&mut exact_over);
        let e_p95 = p95_us(&mut exact_over);
        println!(
            "[WIN_BENCH] timers_{delay_ms}ms direct_overshoot_med={d_med:.1}us (p95={d_p95:.1}us) exact_overshoot_med={e_med:.1}us (p95={e_p95:.1}us) delta={:+.1}us",
            e_med - d_med
        );
    }
    unsafe { CloseHandle(timer) };
}

fn bench_windows_life(life_built: &BuiltSuiteApp) {
    #[repr(C)]
    struct ReasonContext {
        version: u32,
        flags: u32,
        simple_reason_string: *const u16,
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
            simple_reason_string: reason.as_ptr(),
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
    let d_med = median_us(&mut direct_us);
    let e_med = median_us(&mut exact_us);
    println!(
        "[WIN_BENCH] life_power_request direct_med={d_med:.1}us exact_med={e_med:.1}us ratio={:.2}x",
        e_med / d_med.max(0.1)
    );
}

fn bench_windows_secrets(dpapi_dir: &Path) {
    #[repr(C)]
    struct CredentialW {
        flags: u32,
        ty: u32,
        target_name: *mut u16,
        comment: *mut u16,
        last_written: u64,
        credential_blob_size: u32,
        credential_blob: *mut u8,
        persist: u32,
        attribute_count: u32,
        attributes: *mut c_void,
        target_alias: *mut u16,
        user_name: *mut u16,
    }
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn CredWriteW(cred: *const CredentialW, flags: u32) -> i32;
        fn CredReadW(target: *const u16, ty: u32, flags: u32, out: *mut *mut CredentialW) -> i32;
        fn CredDeleteW(target: *const u16, ty: u32, flags: u32) -> i32;
        fn CredFree(buf: *mut c_void);
    }
    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }
    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            in_blob: *mut DataBlob,
            desc: *const u16,
            entropy: *mut DataBlob,
            reserved: *mut c_void,
            prompt: *mut c_void,
            flags: u32,
            out_blob: *mut DataBlob,
        ) -> i32;
        fn CryptUnprotectData(
            in_blob: *mut DataBlob,
            desc: *mut *mut u16,
            entropy: *mut DataBlob,
            reserved: *mut c_void,
            prompt: *mut c_void,
            flags: u32,
            out_blob: *mut DataBlob,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(ptr: *mut c_void) -> *mut c_void;
    }

    let mut target: Vec<u16> = "exact:dev.exact.bench.direct:k\0".encode_utf16().collect();
    let mut payload = vec![b'C'; 256];
    let probe_cred = CredentialW {
        flags: 0,
        ty: 1,
        target_name: target.as_mut_ptr(),
        comment: ptr::null_mut(),
        last_written: 0,
        credential_blob_size: payload.len() as u32,
        credential_blob: payload.as_mut_ptr(),
        persist: 2,
        attribute_count: 0,
        attributes: ptr::null_mut(),
        target_alias: ptr::null_mut(),
        user_name: ptr::null_mut(),
    };
    let use_credman = unsafe { CredWriteW(&probe_cred, 0) != 0 };
    if use_credman {
        unsafe { CredDeleteW(target.as_ptr(), 1, 0) };
    }

    let mut direct_us = Vec::with_capacity(20);
    let direct_file = dpapi_dir.join("direct-bench.dpapi");
    for _ in 0..20 {
        let t0 = Instant::now();
        if use_credman {
            let cred = CredentialW {
                flags: 0,
                ty: 1,
                target_name: target.as_mut_ptr(),
                comment: ptr::null_mut(),
                last_written: 0,
                credential_blob_size: payload.len() as u32,
                credential_blob: payload.as_mut_ptr(),
                persist: 2,
                attribute_count: 0,
                attributes: ptr::null_mut(),
                target_alias: ptr::null_mut(),
                user_name: ptr::null_mut(),
            };
            unsafe {
                assert_ne!(CredWriteW(&cred, 0), 0);
                let mut out = ptr::null_mut();
                assert_ne!(CredReadW(target.as_ptr(), 1, 0, &mut out), 0);
                CredFree(out.cast());
                assert_ne!(CredDeleteW(target.as_ptr(), 1, 0), 0);
            }
        } else {
            let mut in_b = DataBlob {
                cb_data: payload.len() as u32,
                pb_data: payload.as_mut_ptr(),
            };
            let mut out_b = DataBlob {
                cb_data: 0,
                pb_data: ptr::null_mut(),
            };
            unsafe {
                assert_ne!(
                    CryptProtectData(
                        &mut in_b,
                        target.as_ptr(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                        0x1,
                        &mut out_b,
                    ),
                    0
                );
                let enc =
                    std::slice::from_raw_parts(out_b.pb_data, out_b.cb_data as usize).to_vec();
                LocalFree(out_b.pb_data.cast());
                fs::write(&direct_file, &enc).unwrap();
                let mut read_enc = fs::read(&direct_file).unwrap();
                let mut dec_in = DataBlob {
                    cb_data: read_enc.len() as u32,
                    pb_data: read_enc.as_mut_ptr(),
                };
                let mut dec_out = DataBlob {
                    cb_data: 0,
                    pb_data: ptr::null_mut(),
                };
                assert_ne!(
                    CryptUnprotectData(
                        &mut dec_in,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                        0x1,
                        &mut dec_out,
                    ),
                    0
                );
                LocalFree(dec_out.pb_data.cast());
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
    let opts = SecretOptions::default();
    let mut exact_us = Vec::with_capacity(20);
    for _ in 0..20 {
        let t0 = Instant::now();
        store.write("k", &payload, &opts).unwrap();
        let got = store.read("k", &opts).unwrap().unwrap();
        assert_eq!(got.len(), payload.len());
        store.delete("k", &opts).unwrap();
        exact_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    let d_med = median_us(&mut direct_us);
    let e_med = median_us(&mut exact_us);
    let kind = if use_credman { "credman" } else { "dpapi" };
    println!(
        "[WIN_BENCH] secrets_256b_{kind} direct_med={d_med:.1}us exact_med={e_med:.1}us ratio={:.2}x",
        e_med / d_med.max(0.1)
    );
}

fn bench_windows_files() {
    let folders = windows_files::windows_app_folders("dev.exact.bench.files", false, None);
    let direct_path = folders.data.join("direct-bench.bin");
    let picker = Arc::new(windows_files::WindowsFilePicker::new(folders.data.clone()));
    let svc = HostFileService::new(
        folders,
        Arc::new(DirAssetBackend::new(None)),
        picker,
        |_: FileChange| {},
    );
    let data = vec![b'F'; 4096];
    let mut direct_us = Vec::with_capacity(100);
    let mut exact_us = Vec::with_capacity(100);
    for _ in 0..100 {
        let t0 = Instant::now();
        fs::write(&direct_path, &data).unwrap();
        let got = fs::read(&direct_path).unwrap();
        assert_eq!(got.len(), data.len());
        direct_us.push(t0.elapsed().as_secs_f64() * 1e6);

        let t1 = Instant::now();
        svc.private_write("exact-bench.bin", &data).unwrap();
        let got_e = svc.private_read("exact-bench.bin").unwrap().unwrap();
        assert_eq!(got_e.len(), data.len());
        exact_us.push(t1.elapsed().as_secs_f64() * 1e6);
    }
    let _ = fs::remove_file(&direct_path);
    let _ = svc.private_remove("exact-bench.bin");
    let d_med = median_us(&mut direct_us);
    let e_med = median_us(&mut exact_us);
    println!(
        "[WIN_BENCH] files_4kb_wr direct_med={d_med:.1}us exact_med={e_med:.1}us ratio={:.2}x",
        e_med / d_med.max(0.1)
    );
}

fn bench_windows_background(bg_built: &BuiltSuiteApp) {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut direct_us = Vec::with_capacity(5);
    for _ in 0..5 {
        let t0 = Instant::now();
        let out = Command::new("schtasks")
            .creation_flags(CREATE_NO_WINDOW)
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
                "/F",
            ])
            .output()
            .expect("direct schtasks create");
        assert!(out.status.success());
        let out2 = Command::new("schtasks")
            .creation_flags(CREATE_NO_WINDOW)
            .args([
                "/Delete",
                "/TN",
                r"\Exact\dev.exact.bench.direct\sync",
                "/F",
            ])
            .output()
            .expect("direct schtasks delete");
        assert!(out2.status.success());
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
    let d_med = median_us(&mut direct_us);
    let e_med = median_us(&mut exact_us);
    println!(
        "[WIN_BENCH] bg_schtasks_reg_unreg direct_med={d_med:.1}us exact_med={e_med:.1}us ratio={:.2}x",
        e_med / d_med.max(0.1)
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

    let mut rust_life_built = None;
    let mut rust_bg_built = None;

    // 1. Run ALL 5 canonical suite programs in BOTH Rust and C headlessly (zero windows!).
    for lang in ["rust", "c"] {
        // Row 1: timers
        let timers = build_suite_row("timers", lang, release);
        {
            let mut app = open_suite_app(&timers, None);
            assert_eq!(
                call_text(&mut app, "waitFor", vec![Value::Number(25.0)]),
                "slept:25"
            );
            assert_eq!(call_text(&mut app, "raceTimeout", vec![]), "timed-out");
            assert_eq!(call_text(&mut app, "checkClock", vec![]), "clock-ok");
        }

        // Row 2: life (window state + PowerCreateRequest + invisible HWND_MESSAGE session/power)
        let life = build_suite_row("life", lang, release);
        {
            #[link(name = "user32")]
            unsafe extern "system" {
                fn FindWindowExW(
                    parent: isize,
                    child_after: isize,
                    class_name: *const u16,
                    window_name: *const u16,
                ) -> isize;
                fn SendMessageW(hwnd: isize, msg: u32, wp: usize, lp: isize) -> isize;
            }
            const HWND_MESSAGE: isize = -3;
            const WM_POWERBROADCAST: u32 = 0x0218;
            const PBT_APMSUSPEND: usize = 0x0004;
            const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
            const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
            const WTS_SESSION_LOCK: usize = 0x7;
            const WTS_SESSION_UNLOCK: usize = 0x8;

            let mut app = open_suite_app(&life, None);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "foreground");
            app.window_active(false);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "background");
            app.window_active(true);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "foreground");
            assert_eq!(call_text(&mut app, "probeBgTask", vec![]), "life-ok");

            // Deliver real Win32 power & WTS session messages to our invisible HWND_MESSAGE monitor.
            let cls: Vec<u16> = "ExactWinLifeMessageWindow\0".encode_utf16().collect();
            let hwnd = unsafe { FindWindowExW(HWND_MESSAGE, 0, cls.as_ptr(), ptr::null()) };
            assert_ne!(hwnd, 0, "invisible HWND_MESSAGE monitor window must exist");
            unsafe { SendMessageW(hwnd, WM_POWERBROADCAST, PBT_APMSUSPEND, 0) };
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "background");
            unsafe { SendMessageW(hwnd, WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC, 0) };
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "foreground");
            unsafe { SendMessageW(hwnd, WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK, 0) };
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "background");
            unsafe { SendMessageW(hwnd, WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK, 0) };
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "foreground");

            // B.8: suspend+resume and lock+unlock while window is inactive must keep background.
            app.window_active(false);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "background");
            unsafe { SendMessageW(hwnd, WM_POWERBROADCAST, PBT_APMSUSPEND, 0) };
            unsafe { SendMessageW(hwnd, WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC, 0) };
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "background");
            unsafe { SendMessageW(hwnd, WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK, 0) };
            unsafe { SendMessageW(hwnd, WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK, 0) };
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "background");
            app.window_active(true);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "foreground");
        }
        if lang == "rust" {
            rust_life_built = Some(life);
        }

        // Row 3: secrets (Credential Manager <= 2560B + DPAPI 72 KiB + real TPM 2.0 PCP keys!)
        let secrets = build_suite_row("secrets", lang, release);
        {
            let mut app = open_suite_app(&secrets, None);
            let _ = call_text(&mut app, "secretOp", vec![Value::from("delete")]);
            assert_eq!(
                call_text(&mut app, "secretOp", vec![Value::from("read")]),
                "missing"
            );
            assert_eq!(
                call_text(&mut app, "secretOp", vec![Value::from("save")]),
                "saved"
            );
            drop(app);

            let mut app2 = open_suite_app(&secrets, None);
            assert_eq!(
                call_text(&mut app2, "secretOp", vec![Value::from("read")]),
                "after-reload"
            );
            assert_eq!(
                call_text(&mut app2, "secretOp", vec![Value::from("big")]),
                "big:73728"
            );
            assert_eq!(
                call_text(&mut app2, "secretOp", vec![Value::from("denied")]),
                "denied"
            );
            assert_eq!(
                call_text(&mut app2, "secretOp", vec![Value::from("delete")]),
                "deleted"
            );
            assert_eq!(
                call_text(&mut app2, "secretOp", vec![Value::from("read")]),
                "missing"
            );

            let keys_res = app2.run_source_blocking(
                "secretOp",
                &encode_args(vec![Value::from("keys")]),
                Duration::from_secs(20),
            );
            if tpm_probe.is_ok() {
                assert_eq!(value_text(keys_res.expect("TPM PCP keys")), "keys-ok");
            } else {
                let err = keys_res.expect_err("TPM absent must fail with E_UNSUPPORTED");
                assert!(
                    err.contains("E_UNSUPPORTED"),
                    "expected E_UNSUPPORTED, got: {err}"
                );
            }
        }

        // Row 4: files (SHGetKnownFolderPath LocalAppData folders)
        let files = build_suite_row("files", lang, release);
        {
            let mut app = open_suite_app(&files, None);
            let _ = call_text(&mut app, "fileOp", vec![Value::from("remove")]);
            assert_eq!(
                call_text(&mut app, "fileOp", vec![Value::from("read")]),
                "missing"
            );
            assert_eq!(
                call_text(&mut app, "fileOp", vec![Value::from("write")]),
                "wrote"
            );
            assert_eq!(
                call_text(&mut app, "fileOp", vec![Value::from("read")]),
                "from-files"
            );
            assert_eq!(
                call_text(&mut app, "fileOp", vec![Value::from("list")]),
                "hello.txt"
            );
            assert_eq!(
                call_text(&mut app, "fileOp", vec![Value::from("remove")]),
                "removed"
            );
            assert_eq!(
                call_text(&mut app, "fileOp", vec![Value::from("read")]),
                "missing"
            );
        }

        // Row 5: background (real Windows Task Scheduler \Exact\<app_id>\<task_id> + cleanup)
        let bg = build_suite_row("background", lang, release);
        {
            let bg_folders =
                windows_files::windows_app_folders("dev.exact.suite.background", false, None);
            let _ = fs::remove_file(bg_folders.data.join("private/bg-status.txt"));
            let mut app = open_suite_app(&bg, Some(PathBuf::from(r"C:\Windows\System32\cmd.exe")));
            assert_eq!(call_text(&mut app, "readWork", vec![]), "pending");
            let sched = call_text(&mut app, "scheduleWork", vec![]);
            assert!(
                sched.starts_with("scheduled:"),
                "unexpected schedule reply: {sched}"
            );

            let listed =
                windows_background::list_app_scheduled_tasks("dev.exact.suite.background", false)
                    .expect("query Task Scheduler");
            assert!(
                listed.iter().any(|t| t.contains("sync")),
                "expected registered Task Scheduler entry, got: {listed:?}"
            );

            let mut headless = open_suite_app(&bg, None);
            assert_eq!(call_text(&mut headless, "bgTick", vec![]), "done");
            assert_eq!(call_text(&mut app, "readWork", vec![]), "bg-done");

            assert_eq!(call_text(&mut app, "cancelWork", vec![]), "cancelled");
            let after_cancel =
                windows_background::list_app_scheduled_tasks("dev.exact.suite.background", false)
                    .unwrap_or_default();
            assert!(
                after_cancel.is_empty(),
                "cancelWork must delete Task Scheduler task, remaining: {after_cancel:?}"
            );

            let _ = call_text(&mut app, "scheduleWork", vec![]);
            let removed = clean_background_schedules("dev.exact.suite.background", false).unwrap();
            assert!(removed >= 1);
            let after_clean =
                windows_background::list_app_scheduled_tasks("dev.exact.suite.background", false)
                    .unwrap_or_default();
            assert!(
                after_clean.is_empty(),
                "clean must leave zero scheduled tasks, remaining: {after_clean:?}"
            );
        }
        if lang == "rust" {
            rust_bg_built = Some(bg);
        }

        println!(
            "[WIN_SUITE] lang={lang} mode={mode} timers=ok life=ok secrets=ok files=ok background=ok"
        );
    }

    // 2. Windows-specific: persistent file bookmarks across relaunch + ReadDirectoryChangesW.
    {
        let tmp_dir = tempfile::tempdir().unwrap();
        let target_file = tmp_dir.path().join("picked-win.txt");
        fs::write(&target_file, "win-bookmark-ok").unwrap();
        let data_dir = tmp_dir.path().join("app-data");
        fs::create_dir_all(&data_dir).unwrap();
        let picker1 = windows_files::WindowsFilePicker::new(data_dir.clone());
        let bm = picker1
            .make_bookmark_for_path(&target_file, true, false)
            .expect("make windows bookmark");
        drop(picker1);

        let picker2 = windows_files::WindowsFilePicker::new(data_dir.clone());
        let reopened = picker2
            .open_picked(&bm, true)
            .expect("reopen persisted bookmark after relaunch");
        assert_eq!(reopened.path.as_deref(), Some(target_file.as_path()));
        assert_eq!(
            fs::read_to_string(reopened.path.unwrap()).unwrap(),
            "win-bookmark-ok"
        );

        let folders = windows_files::windows_app_folders("dev.exact.win.watch", false, None);
        let watch_dir = folders.data.join("watch-dir");
        fs::create_dir_all(&watch_dir).unwrap();
        let changes = Arc::new(Mutex::new(Vec::<FileChange>::new()));
        let changes_cb = changes.clone();
        let svc = HostFileService::new(
            folders,
            Arc::new(DirAssetBackend::new(None)),
            Arc::new(picker2),
            move |ev| changes_cb.lock().unwrap().push(ev),
        );
        let _wid = svc
            .watch(&watch_dir, true)
            .expect("ReadDirectoryChangesW watch");
        fs::write(watch_dir.join("changed.txt"), b"hello-win").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if changes
                .lock()
                .unwrap()
                .iter()
                .any(|c| c.path.ends_with("changed.txt"))
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "ReadDirectoryChangesW event did not arrive"
            );
            std::thread::sleep(Duration::from_millis(15));
        }
        svc.unwatch_all();
        println!(
            "[WIN_NATIVE_HOOKS] hwnd_message_power_session=ok bookmark_relaunch=ok read_directory_changes_w=ok"
        );
    }

    // 3. Direct TPM 2.0 PCP test (ECDSA + ECDH round-trip) when hardware TPM is present.
    if tpm_probe.is_ok() {
        let tpm =
            windows_secrets::WindowsTpmKeyStore::new("dev.exact.win.tpm.direct".into(), false);
        let opts = KeyOptions::default();
        let _ = tpm.delete("k1", &opts);
        let _ = tpm.delete("k2", &opts);
        let k1 = tpm.make("k1", &opts).expect("TPM make k1");
        let k2 = tpm.make("k2", &opts).expect("TPM make k2");
        assert_eq!(k1.public_key.len(), 65);
        let sig = tpm.sign("k1", b"tpm-challenge", &opts).expect("TPM sign");
        assert!(!sig.is_empty());
        let s1 = tpm
            .agree("k1", &k2.public_key, &opts)
            .expect("TPM agree k1->k2");
        let s2 = tpm
            .agree("k2", &k1.public_key, &opts)
            .expect("TPM agree k2->k1");
        assert_eq!(s1, s2);
        assert_eq!(s1.len(), 32);
        tpm.delete("k1", &opts).unwrap();
        tpm.delete("k2", &opts).unwrap();
        println!("[WIN_TPM] pcp_p256_sign_and_ecdh=ok");
    }

    // 4. Direct-vs-Exact performance benchmarks for all 5 services.
    let bench_dpapi = tempfile::tempdir().unwrap();
    bench_windows_timers();
    bench_windows_life(rust_life_built.as_ref().unwrap());
    bench_windows_secrets(bench_dpapi.path());
    bench_windows_files();
    bench_windows_background(rust_bg_built.as_ref().unwrap());
}
