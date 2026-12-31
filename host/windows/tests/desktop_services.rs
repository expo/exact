//! Windows headless integration tests and direct-vs-Exact benchmarks for the five compiled
//! app-code services (`timers`, `life`, `secrets`, `files`, `background`) in Rust and C
//! (LLP 1279 step 5d). Opens ZERO visible windows on the signed-in desktop (LLP 1197.001).
#![cfg(windows)]

use display as exact_linux;
#[path = "../../linux/tests/desktop_services/common.rs"]
mod common;

use common::{
    bench_files_common, build_suite_row, call_text, median_us, open_suite_app, p95_us,
    verify_b6_bg_dispatch, verify_files_row, verify_life_focus, verify_secrets_roundtrip,
    verify_timers_row, wait_for_watch_hit, BuiltSuiteApp,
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
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    ptr,
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};
use windows::{
    core::{w, PCWSTR, PWSTR},
    Win32::{
        Foundation::{CloseHandle, LocalFree, HLOCAL, LPARAM, WPARAM},
        Security::{
            Credentials::{
                CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW,
                CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
            },
            Cryptography::{
                CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
            },
        },
        System::{
            Power::{
                PowerClearRequest, PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest,
            },
            Threading::{
                CreateWaitableTimerExW, SetWaitableTimerEx, WaitForSingleObject,
                POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
            },
        },
        UI::WindowsAndMessaging::{
            FindWindowExW, SendMessageW, HWND_MESSAGE, PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND,
            WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
        },
    },
};

fn bench_windows_timers() {
    let timer = unsafe { CreateWaitableTimerExW(None, None, 0x3, 0x001F_0003) }.unwrap();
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
            assert!(unsafe { SetWaitableTimerEx(timer, &due, 0, None, None, None, 0) }.as_bool());
            unsafe { WaitForSingleObject(timer, 2_000) };
            sched.set(w + 1, delay);
            let _ = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        }
        let (mut d_over, mut e_over) = (Vec::with_capacity(20), Vec::with_capacity(20));
        for i in 0..20u64 {
            let t0 = Instant::now();
            assert!(unsafe { SetWaitableTimerEx(timer, &due, 0, None, None, None, 0) }.as_bool());
            unsafe { WaitForSingleObject(timer, 2_000) };
            d_over.push(t0.elapsed().saturating_sub(delay).as_secs_f64() * 1e6);

            let t1 = Instant::now();
            sched.set(100 + i, delay);
            assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), 100 + i);
            e_over.push(t1.elapsed().saturating_sub(delay).as_secs_f64() * 1e6);
        }
        let (dm, dp, em, ep) = (
            median_us(&mut d_over),
            p95_us(&mut d_over),
            median_us(&mut e_over),
            p95_us(&mut e_over),
        );
        println!("[WIN_BENCH] timers_{delay_ms}ms direct_overshoot_med={dm:.1}us (p95={dp:.1}us) exact_overshoot_med={em:.1}us (p95={ep:.1}us) delta={:+.1}us", em - dm);
    }
    let _ = unsafe { CloseHandle(timer) };
}

fn bench_windows_life(life_built: &BuiltSuiteApp) {
    let mut reason: Vec<u16> = "bench\0".encode_utf16().collect();
    let (mut direct_us, mut exact_us) = (Vec::with_capacity(50), Vec::with_capacity(50));
    for _ in 0..50 {
        let t0 = Instant::now();
        let ctx = REASON_CONTEXT {
            Version: 0,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: PWSTR(reason.as_mut_ptr()),
            },
        };
        unsafe {
            let h = PowerCreateRequest(&ctx).unwrap();
            let _ = PowerSetRequest(h, PowerRequestSystemRequired);
            let _ = PowerClearRequest(h, PowerRequestSystemRequired);
            let _ = CloseHandle(h);
        }
        direct_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    let mut app = open_suite_app(life_built, None);
    let _ = call_text(&mut app, "probeBgTask", vec![]);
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
    let (mut target, mut payload) = (
        "exact:dev.exact.bench.direct:k\0"
            .encode_utf16()
            .collect::<Vec<_>>(),
        vec![b'C'; 256],
    );
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        CredentialBlobSize: payload.len() as u32,
        CredentialBlob: payload.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    let use_cred = unsafe { CredWriteW(&cred, 0) }.is_ok();
    if use_cred {
        let _ = unsafe { CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None) };
    }

    let (mut direct_us, df) = (Vec::with_capacity(20), dpapi_dir.join("direct-bench.dpapi"));
    for _ in 0..20 {
        let t0 = Instant::now();
        unsafe {
            if use_cred {
                CredWriteW(&cred, 0).unwrap();
                let mut out = ptr::null_mut();
                CredReadW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None, &mut out).unwrap();
                CredFree(out.cast());
                CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None).unwrap();
            } else {
                let ib = CRYPT_INTEGER_BLOB {
                    cbData: payload.len() as u32,
                    pbData: payload.as_mut_ptr(),
                };
                let mut ob = CRYPT_INTEGER_BLOB::default();
                CryptProtectData(
                    &ib,
                    PCWSTR(target.as_ptr()),
                    None,
                    None,
                    None,
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut ob,
                )
                .unwrap();
                fs::write(
                    &df,
                    std::slice::from_raw_parts(ob.pbData, ob.cbData as usize),
                )
                .unwrap();
                let _ = LocalFree(Some(HLOCAL(ob.pbData.cast())));
                let mut enc = fs::read(&df).unwrap();
                let di = CRYPT_INTEGER_BLOB {
                    cbData: enc.len() as u32,
                    pbData: enc.as_mut_ptr(),
                };
                let mut do_ = CRYPT_INTEGER_BLOB::default();
                CryptUnprotectData(
                    &di,
                    None,
                    None,
                    None,
                    None,
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut do_,
                )
                .unwrap();
                let _ = LocalFree(Some(HLOCAL(do_.pbData.cast())));
                let _ = fs::remove_file(&df);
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
        if use_cred { "credman" } else { "dpapi" },
        e / d.max(0.1)
    );
}

fn bench_windows_background(bg_built: &BuiltSuiteApp) {
    let run_sch = |args: &[&str]| {
        assert!(Command::new("schtasks")
            .creation_flags(0x0800_0000)
            .args(args)
            .output()
            .unwrap()
            .status
            .success());
    };
    let (mut direct_us, mut exact_us) = (Vec::with_capacity(5), Vec::with_capacity(5));
    for _ in 0..5 {
        let t0 = Instant::now();
        run_sch(&[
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
        ]);
        run_sch(&[
            "/Delete",
            "/TN",
            r"\Exact\dev.exact.bench.direct\sync",
            "/F",
        ]);
        direct_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    let mut app = open_suite_app(
        bg_built,
        Some(PathBuf::from(r"C:\Windows\System32\cmd.exe")),
    );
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

    let (tpm_probe, hello_probe) = (
        windows_secrets::probe_windows_tpm(),
        windows_secrets::probe_windows_hello(),
    );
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
            let mut app = open_suite_app(&life, None);
            verify_life_focus(&mut app);
            let hwnd = unsafe {
                FindWindowExW(
                    Some(HWND_MESSAGE),
                    None,
                    w!("ExactWinLifeMessageWindow"),
                    PCWSTR::null(),
                )
            }
            .unwrap();
            let msgs = [
                (WM_POWERBROADCAST, PBT_APMSUSPEND as usize, "background"),
                (
                    WM_POWERBROADCAST,
                    PBT_APMRESUMEAUTOMATIC as usize,
                    "foreground",
                ),
                (
                    WM_WTSSESSION_CHANGE,
                    WTS_SESSION_LOCK as usize,
                    "background",
                ),
                (
                    WM_WTSSESSION_CHANGE,
                    WTS_SESSION_UNLOCK as usize,
                    "foreground",
                ),
            ];
            for (msg, wp, want) in msgs {
                unsafe { SendMessageW(hwnd, msg, Some(WPARAM(wp)), Some(LPARAM(0))) };
                assert_eq!(call_text(&mut app, "lifeStatus", vec![]), want);
            }
            app.window_active(false);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "background");
            for (msg, wp, _) in msgs {
                unsafe { SendMessageW(hwnd, msg, Some(WPARAM(wp)), Some(LPARAM(0))) };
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
            let bg_f =
                windows_files::windows_app_folders("dev.exact.suite.background", false, None);
            let _ = fs::remove_file(bg_f.data.join("private/bg-status.txt"));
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
        assert_eq!(
            fs::read_to_string(picker2.open_picked(&bm, true).unwrap().path.unwrap()).unwrap(),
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
        wait_for_watch_hit(&changes, "changed.txt");
        svc.unwatch_all();
        println!("[WIN_NATIVE_HOOKS] hwnd_message_power_session=ok bookmark_relaunch=ok read_directory_changes_w=ok");
    }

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

    {
        let mut bg = windows_background::WindowsTaskSchedulerBackend::new(
            "background.sync",
            "dev.exact.b6".into(),
            true,
            Some(PathBuf::from(r"C:\Windows\System32\cmd.exe")),
        );
        verify_b6_bg_dispatch("WIN_BENCH", &mut bg);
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
