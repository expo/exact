//! Linux integration tests and direct-vs-Exact benchmarks for the five compiled app-code
//! services (`timers`, `life`, `secrets`, `files`, `background`) in both Rust and C
//! (LLP 1279 step 5d).
#![cfg(target_os = "linux")]

#[path = "desktop_services/dbus_ffi.rs"]
mod dbus_ffi;
#[path = "desktop_services/dbus_mock.rs"]
mod dbus_mock;

use dbus_mock::{dir_contains_bytes, PrivateDbusMock};
use exact_library_build::{build_shared, Host as BuildHost};
use exact_linux::{
    app_code::AppCode,
    app_code_services::{
        clean_background_schedules, linux_background, linux_files, linux_secrets, linux_tpm,
        service_files::{DirAssetBackend, FileChange, HostFileService, PickRequest, PickedBackend},
        service_secrets::native::{HardwareKeyStore, KeyOptions, NativeSecretStore, SecretOptions},
        service_timers::OsTimerScheduler,
        DesktopServiceConfig,
    },
    Calls,
};
use exact_plan::{Plan, Value};
use std::{
    ffi::{c_char, c_int, c_void, CString},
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
        .compile_path_ported_for_target(&app_dir.join("app.contract"), "linux")
        .expect("compile suite contract");
    let contract::PortCompiled::Ordinary(plan, _) = compiled else {
        panic!("expected ordinary plan for {row}");
    };
    let plans =
        contract::app_code_plans(&app_dir, Some(&plan), Some("linux")).expect("app_code_plans");

    let lib_name = exact_library_build::library_file(BuildHost::Linux);
    let lib_path = work_dir.join(lib_name);
    build_shared(
        &app_dir,
        &workspace_root(),
        &work_dir.join("build"),
        BuildHost::Linux,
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
        .run_source_blocking(source, &encode_args(args), Duration::from_secs(15))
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

#[repr(C)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: i64,
}

#[repr(C)]
struct Itimerspec {
    it_interval: Timespec,
    it_value: Timespec,
}

unsafe extern "C" {
    fn timerfd_create(clockid: c_int, flags: c_int) -> c_int;
    fn timerfd_settime(
        fd: c_int,
        flags: c_int,
        new_value: *const Itimerspec,
        old_value: *mut Itimerspec,
    ) -> c_int;
    fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
    fn close(fd: c_int) -> c_int;
    fn dlopen(file: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
}

fn bench_linux_timers() {
    const CLOCK_MONOTONIC: c_int = 1;
    const TFD_CLOEXEC: c_int = 0o2000000;
    let fd = unsafe { timerfd_create(CLOCK_MONOTONIC, TFD_CLOEXEC) };
    assert!(fd >= 0, "timerfd_create failed");

    let (tx, rx) = mpsc::channel::<(u64, Instant)>();
    let sched = OsTimerScheduler::new(move |id| {
        let _ = tx.send((id, Instant::now()));
    });

    for delay_ms in [1u64, 5, 10] {
        let delay = Duration::from_millis(delay_ms);
        for w in 0..3u64 {
            let spec = Itimerspec {
                it_interval: Timespec {
                    tv_sec: 0,
                    tv_nsec: 0,
                },
                it_value: Timespec {
                    tv_sec: 0,
                    tv_nsec: (delay_ms as i64) * 1_000_000,
                },
            };
            assert_eq!(unsafe { timerfd_settime(fd, 0, &spec, ptr::null_mut()) }, 0);
            let mut exp = 0u64;
            assert_eq!(unsafe { read(fd, (&raw mut exp).cast(), 8) }, 8);

            sched.set(w + 1, delay);
            let _ = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        }

        let mut direct_over = Vec::with_capacity(20);
        let mut exact_over = Vec::with_capacity(20);
        let mut paired_delta = Vec::with_capacity(20);
        for i in 0..20u64 {
            let spec = Itimerspec {
                it_interval: Timespec {
                    tv_sec: 0,
                    tv_nsec: 0,
                },
                it_value: Timespec {
                    tv_sec: 0,
                    tv_nsec: (delay_ms as i64) * 1_000_000,
                },
            };
            // Arm direct timerfd and Exact OsTimerScheduler back-to-back (alternating order) for
            // the same deadline so hypervisor timer coalescing hits both identically, isolating
            // Exact's true overhead.
            let t0 = Instant::now();
            if i % 2 == 0 {
                assert_eq!(unsafe { timerfd_settime(fd, 0, &spec, ptr::null_mut()) }, 0);
                sched.set(100 + i, delay);
            } else {
                sched.set(100 + i, delay);
                assert_eq!(unsafe { timerfd_settime(fd, 0, &spec, ptr::null_mut()) }, 0);
            }
            let mut exp = 0u64;
            assert_eq!(unsafe { read(fd, (&raw mut exp).cast(), 8) }, 8);
            let t_direct = t0.elapsed();
            let (fired, fired_at) = rx.recv_timeout(Duration::from_secs(2)).unwrap();
            let t_exact = fired_at.saturating_duration_since(t0);
            assert_eq!(fired, 100 + i);
            let d_us = t_direct.saturating_sub(delay).as_secs_f64() * 1e6;
            let e_us = t_exact.saturating_sub(delay).as_secs_f64() * 1e6;
            direct_over.push(d_us);
            exact_over.push(e_us);
            paired_delta.push(e_us - d_us);
        }
        let d_med = median_us(&mut direct_over);
        let d_p95 = p95_us(&mut direct_over);
        let e_med = median_us(&mut exact_over);
        let e_p95 = p95_us(&mut exact_over);
        let delta = median_us(&mut paired_delta);
        let delta_min = paired_delta.first().copied().unwrap_or(delta);
        println!(
            "[LINUX_BENCH] timers_{delay_ms}ms direct_overshoot_med={d_med:.1}us (p95={d_p95:.1}us) exact_overshoot_med={e_med:.1}us (p95={e_p95:.1}us) paired_delta_med={delta:+.1}us paired_delta_min={delta_min:+.1}us"
        );
        assert!(
            delta_min <= 100.0,
            "Linux timer overhead delta_min {delta_min:.1}us (med {delta:.1}us) exceeded 100us budget at {delay_ms}ms"
        );
    }
    unsafe { close(fd) };
}

fn bench_linux_life(bus_addr: &str, life_built: &BuiltSuiteApp) {
    let glib = unsafe { dlopen(c"libglib-2.0.so.0".as_ptr(), 2) };
    let gobj = unsafe { dlopen(c"libgobject-2.0.so.0".as_ptr(), 2) };
    let gio = unsafe { dlopen(c"libgio-2.0.so.0".as_ptr(), 2) };
    unsafe fn load<T: Copy>(lib: *mut c_void, name: &std::ffi::CStr) -> T {
        let p = dlsym(lib, name.as_ptr());
        assert!(!p.is_null());
        std::mem::transmute_copy(&p)
    }
    type ConnNewFn = unsafe extern "C" fn(
        *const c_char,
        u32,
        *mut c_void,
        *mut c_void,
        *mut *mut c_void,
    ) -> *mut c_void;
    type CallFdFn = unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        *const c_char,
        *const c_char,
        *const c_char,
        *mut c_void,
        *const c_void,
        u32,
        c_int,
        *mut c_void,
        *mut *mut c_void,
        *mut c_void,
        *mut *mut c_void,
    ) -> *mut c_void;
    type VarStrFn = unsafe extern "C" fn(*const c_char) -> *mut c_void;
    type VarTupFn = unsafe extern "C" fn(*const *mut c_void, usize) -> *mut c_void;
    type VarChildFn = unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void;
    type VarHandleFn = unsafe extern "C" fn(*mut c_void) -> i32;
    type UnrefFn = unsafe extern "C" fn(*mut c_void);
    type FdGetFn = unsafe extern "C" fn(*mut c_void, c_int, *mut *mut c_void) -> c_int;
    type CloseConnFn = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> c_int;

    let conn_new: ConnNewFn = unsafe { load(gio, c"g_dbus_connection_new_for_address_sync") };
    let call_fd: CallFdFn = unsafe { load(gio, c"g_dbus_connection_call_with_unix_fd_list_sync") };
    let var_str: VarStrFn = unsafe { load(glib, c"g_variant_new_string") };
    let var_tup: VarTupFn = unsafe { load(glib, c"g_variant_new_tuple") };
    let var_child: VarChildFn = unsafe { load(glib, c"g_variant_get_child_value") };
    let var_handle: VarHandleFn = unsafe { load(glib, c"g_variant_get_handle") };
    let var_unref: UnrefFn = unsafe { load(glib, c"g_variant_unref") };
    let obj_unref: UnrefFn = unsafe { load(gobj, c"g_object_unref") };
    let fd_get: FdGetFn = unsafe { load(gio, c"g_unix_fd_list_get") };
    let close_conn: CloseConnFn = unsafe { load(gio, c"g_dbus_connection_close_sync") };

    let c_addr = CString::new(bus_addr).unwrap();
    let mut direct_us = Vec::with_capacity(20);
    for _ in 0..20 {
        let t0 = Instant::now();
        unsafe {
            let conn = conn_new(
                c_addr.as_ptr(),
                1 | 8,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            );
            assert!(!conn.is_null());
            let parts = [
                var_str(c"sleep".as_ptr()),
                var_str(c"bench".as_ptr()),
                var_str(c"bench".as_ptr()),
                var_str(c"delay".as_ptr()),
            ];
            let params = var_tup(parts.as_ptr(), 4);
            let mut out_fds = ptr::null_mut();
            let rep = call_fd(
                conn,
                c"org.freedesktop.login1".as_ptr(),
                c"/org/freedesktop/login1".as_ptr(),
                c"org.freedesktop.login1.Manager".as_ptr(),
                c"Inhibit".as_ptr(),
                params,
                ptr::null(),
                0,
                2_000,
                ptr::null_mut(),
                &mut out_fds,
                ptr::null_mut(),
                ptr::null_mut(),
            );
            assert!(!rep.is_null());
            let hv = var_child(rep, 0);
            let idx = var_handle(hv);
            var_unref(hv);
            var_unref(rep);
            let fd = fd_get(out_fds, idx, ptr::null_mut());
            obj_unref(out_fds);
            close(fd);
            let _ = close_conn(conn, ptr::null_mut(), ptr::null_mut());
            obj_unref(conn);
        }
        direct_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }

    let mut app = open_suite_app(life_built, None);
    let _ = call_text(&mut app, "probeBgTask", vec![]);
    let mut exact_us = Vec::with_capacity(20);
    for _ in 0..20 {
        let t0 = Instant::now();
        assert_eq!(call_text(&mut app, "probeBgTask", vec![]), "life-ok");
        exact_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    let d_med = median_us(&mut direct_us);
    let e_med = median_us(&mut exact_us);
    println!(
        "[LINUX_BENCH] life_inhibit direct_med={d_med:.1}us exact_med={e_med:.1}us ratio={:.2}x",
        e_med / d_med.max(0.1)
    );
}

fn bench_linux_secrets() {
    let store = linux_secrets::LinuxSecretServiceStore::new("dev.exact.bench.sec".into(), false);
    let opts = SecretOptions::default();
    let payload = vec![b'S'; 1024];
    store.write("bench", &payload, &opts).unwrap();
    let _ = store.read("bench", &opts).unwrap();
    store.delete("bench", &opts).unwrap();

    let glib = unsafe { dlopen(c"libglib-2.0.so.0".as_ptr(), 2) };
    let gobj = unsafe { dlopen(c"libgobject-2.0.so.0".as_ptr(), 2) };
    let sec = unsafe { dlopen(c"libsecret-1.so.0".as_ptr(), 2) };
    unsafe fn load<T: Copy>(lib: *mut c_void, name: &std::ffi::CStr) -> T {
        let p = dlsym(lib, name.as_ptr());
        assert!(!p.is_null());
        std::mem::transmute_copy(&p)
    }
    type GetSvcFn = unsafe extern "C" fn(u32, *mut c_void, *mut *mut c_void) -> *mut c_void;
    type ColAliasFn = unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        u32,
        *mut c_void,
        *mut *mut c_void,
    ) -> *mut c_void;
    type SchemaNewFn = unsafe extern "C" fn(*const c_char, u32, ...) -> *mut c_void;
    type ValNewFn = unsafe extern "C" fn(*const c_char, isize, *const c_char) -> *mut c_void;
    type CreateFn = unsafe extern "C" fn(
        *mut c_void,
        *mut c_void,
        *mut c_void,
        *const c_char,
        *mut c_void,
        u32,
        *mut c_void,
        *mut *mut c_void,
    ) -> *mut c_void;
    type LoadFn = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> c_int;
    type DelFn = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> c_int;
    type HtNewFn = unsafe extern "C" fn(*const c_void, *const c_void) -> *mut c_void;
    type HtInsFn = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> c_int;
    type UnrefFn = unsafe extern "C" fn(*mut c_void);

    let g_str_hash = unsafe { dlsym(glib, c"g_str_hash".as_ptr()) };
    let g_str_equal = unsafe { dlsym(glib, c"g_str_equal".as_ptr()) };
    let ht_new: HtNewFn = unsafe { load(glib, c"g_hash_table_new") };
    let ht_ins: HtInsFn = unsafe { load(glib, c"g_hash_table_insert") };
    let ht_unref: UnrefFn = unsafe { load(glib, c"g_hash_table_unref") };
    let obj_unref: UnrefFn = unsafe { load(gobj, c"g_object_unref") };
    let get_svc: GetSvcFn = unsafe { load(sec, c"secret_service_get_sync") };
    let col_alias: ColAliasFn = unsafe { load(sec, c"secret_collection_for_alias_sync") };
    let schema_new: SchemaNewFn = unsafe { load(sec, c"secret_schema_new") };
    let schema_unref: UnrefFn = unsafe { load(sec, c"secret_schema_unref") };
    let val_new: ValNewFn = unsafe { load(sec, c"secret_value_new") };
    let val_unref: UnrefFn = unsafe { load(sec, c"secret_value_unref") };
    let create: CreateFn = unsafe { load(sec, c"secret_item_create_sync") };
    let load_sec: LoadFn = unsafe { load(sec, c"secret_item_load_secret_sync") };
    let del_item: DelFn = unsafe { load(sec, c"secret_item_delete_sync") };

    let svc = unsafe { get_svc(1 << 1, ptr::null_mut(), ptr::null_mut()) };
    let col = unsafe {
        col_alias(
            svc,
            c"default".as_ptr(),
            0,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    };
    let schema = unsafe {
        schema_new(
            c"org.exact3.AppSecret".as_ptr(),
            0,
            c"application".as_ptr(),
            0u32,
            c"name".as_ptr(),
            0u32,
            ptr::null::<c_char>(),
        )
    };
    let mut direct_us = Vec::with_capacity(20);
    for _ in 0..20 {
        let t0 = Instant::now();
        unsafe {
            let ht = ht_new(g_str_hash, g_str_equal);
            ht_ins(
                ht,
                c"application".as_ptr().cast_mut().cast(),
                c"dev.exact.bench.direct".as_ptr().cast_mut().cast(),
            );
            ht_ins(
                ht,
                c"name".as_ptr().cast_mut().cast(),
                c"bench".as_ptr().cast_mut().cast(),
            );
            let sv = val_new(
                payload.as_ptr().cast(),
                payload.len() as isize,
                c"application/octet-stream".as_ptr(),
            );
            let item = create(
                col,
                schema,
                ht,
                c"bench".as_ptr(),
                sv,
                1 << 1,
                ptr::null_mut(),
                ptr::null_mut(),
            );
            assert!(!item.is_null());
            assert_ne!(load_sec(item, ptr::null_mut(), ptr::null_mut()), 0);
            assert_ne!(del_item(item, ptr::null_mut(), ptr::null_mut()), 0);
            obj_unref(item);
            val_unref(sv);
            ht_unref(ht);
        }
        direct_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    unsafe {
        schema_unref(schema);
        obj_unref(col);
        obj_unref(svc);
    }

    let mut exact_us = Vec::with_capacity(20);
    for _ in 0..20 {
        let t0 = Instant::now();
        store.write("bench", &payload, &opts).unwrap();
        let got = store.read("bench", &opts).unwrap().unwrap();
        assert_eq!(got.len(), payload.len());
        store.delete("bench", &opts).unwrap();
        exact_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    let d_med = median_us(&mut direct_us);
    let e_med = median_us(&mut exact_us);
    println!(
        "[LINUX_BENCH] secrets_1kb_wrd direct_med={d_med:.1}us exact_med={e_med:.1}us ratio={:.2}x",
        e_med / d_med.max(0.1)
    );
}

fn bench_linux_files() {
    let folders = linux_files::xdg_app_folders("dev.exact.bench.files", false, None);
    let direct_path = folders.data.join("direct-bench.bin");
    let picker = Arc::new(linux_files::LinuxPortalPicker::new(
        "dev.exact.bench.files".into(),
        folders.data.clone(),
    ));
    let svc = HostFileService::new(
        folders.clone(),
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
        "[LINUX_BENCH] files_4kb_wr direct_med={d_med:.1}us exact_med={e_med:.1}us ratio={:.2}x",
        e_med / d_med.max(0.1)
    );
}

fn bench_linux_background(bg_built: &BuiltSuiteApp) {
    let (dir, _) = linux_background::systemd_user_dir().unwrap();
    fs::create_dir_all(&dir).unwrap();
    let svc_p = dir.join("direct-bench.service");
    let tmr_p = dir.join("direct-bench.timer");

    let mut direct_us = Vec::with_capacity(50);
    for _ in 0..50 {
        let t0 = Instant::now();
        fs::write(
            &svc_p,
            "[Unit]\nDescription=bench\n[Service]\nType=oneshot\nExecStart=/bin/true\n",
        )
        .unwrap();
        fs::write(&tmr_p, "[Unit]\nDescription=bench\n[Timer]\nOnActiveSec=5s\n[Install]\nWantedBy=timers.target\n").unwrap();
        fs::remove_file(&tmr_p).unwrap();
        fs::remove_file(&svc_p).unwrap();
        direct_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }

    let mut app = open_suite_app(bg_built, Some(PathBuf::from("/usr/bin/true")));
    let _ = call_text(&mut app, "scheduleWork", vec![]);
    let _ = call_text(&mut app, "cancelWork", vec![]);
    let mut exact_us = Vec::with_capacity(50);
    for _ in 0..50 {
        let t0 = Instant::now();
        assert!(call_text(&mut app, "scheduleWork", vec![]).starts_with("scheduled:"));
        assert_eq!(call_text(&mut app, "cancelWork", vec![]), "cancelled");
        exact_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    let d_med = median_us(&mut direct_us);
    let e_med = median_us(&mut exact_us);
    println!(
        "[LINUX_BENCH] bg_systemd_reg_unreg direct_med={d_med:.1}us exact_med={e_med:.1}us ratio={:.2}x",
        e_med / d_med.max(0.1)
    );
}

#[test]
fn linux_five_services_rust_c_and_benchmarks() {
    let release = cfg!(not(debug_assertions));
    let mode = if release { "release" } else { "debug" };
    println!("[LINUX_SERVICES] mode={mode}");

    let mock = PrivateDbusMock::start();
    let xdg_root = tempfile::tempdir().unwrap();
    let data_home = xdg_root.path().join("data");
    let cache_home = xdg_root.path().join("cache");
    let runtime_dir = xdg_root.path().join("runtime");
    let systemd_dir = xdg_root.path().join("systemd-user");
    fs::create_dir_all(&data_home).unwrap();
    fs::create_dir_all(&cache_home).unwrap();
    fs::create_dir_all(&runtime_dir).unwrap();
    fs::create_dir_all(&systemd_dir).unwrap();

    // SAFETY: This single integration test owns the process environment for the private D-Bus
    // session and isolated XDG / systemd directories.
    unsafe {
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &mock.address);
        std::env::set_var("EXACT_LINUX_LOGIND_BUS", &mock.address);
        std::env::set_var("EXACT_LINUX_PORTAL_BUS", &mock.address);
        std::env::set_var("XDG_DATA_HOME", &data_home);
        std::env::set_var("XDG_CACHE_HOME", &cache_home);
        std::env::set_var("XDG_RUNTIME_DIR", &runtime_dir);
        std::env::set_var("EXACT_SYSTEMD_USER_DIR", &systemd_dir);
    }

    // 1. Absent `org.freedesktop.secrets`: must return an error naming it and write NO plain file.
    let probe_err = linux_secrets::probe_secret_service()
        .expect_err("org.freedesktop.secrets must be absent before enabling");
    assert!(
        probe_err.contains("org.freedesktop.secrets"),
        "expected org.freedesktop.secrets in error, got: {probe_err}"
    );
    let secrets_rs = build_suite_row("secrets", "rust", release);
    {
        let mut app = open_suite_app(&secrets_rs, None);
        let err = app
            .run_source_blocking(
                "secretOp",
                &encode_args(vec![Value::from("save")]),
                Duration::from_secs(10),
            )
            .expect_err("writing secret without org.freedesktop.secrets must fail");
        assert!(
            err.contains("org.freedesktop.secrets"),
            "expected org.freedesktop.secrets in error, got: {err}"
        );
        assert_eq!(
            dir_contains_bytes(xdg_root.path(), b"after-reload"),
            None,
            "absent Secret Service must NEVER write any secret to a plain file"
        );
    }

    // 2. Enable `org.freedesktop.secrets` on the private session bus.
    mock.enable_secret_service();
    linux_secrets::probe_secret_service().expect("org.freedesktop.secrets now live");
    linux_files::probe_desktop_portal().expect("xdg-desktop-portal now live");

    // 2b. B.10, B.11, B.12: refuse non-None unlock policy; unlock locked keyring; cancel blocking
    // unlock; isolate dev vs prod on shared exact-secrets client.
    {
        use exact_service_secrets::native::{NativeSecretStore, UnlockPolicy};
        let prod_store =
            linux_secrets::LinuxSecretServiceStore::new("dev.exact.b11.sec".into(), false);
        let dev_store =
            linux_secrets::LinuxSecretServiceStore::new("dev.exact.b11.sec".into(), true);
        let up_err = prod_store
            .write(
                "tok",
                b"v",
                &SecretOptions {
                    unlock: UnlockPolicy::UserPresence,
                    ..SecretOptions::default()
                },
            )
            .unwrap_err();
        assert_eq!(up_err.code, "E_UNSUPPORTED");

        prod_store
            .write("iso", b"prod-val", &SecretOptions::default())
            .unwrap();
        dev_store
            .write("iso", b"dev-val", &SecretOptions::default())
            .unwrap();
        assert_eq!(
            prod_store
                .read("iso", &SecretOptions::default())
                .unwrap()
                .as_deref(),
            Some(&b"prod-val"[..])
        );
        assert_eq!(
            dev_store
                .read("iso", &SecretOptions::default())
                .unwrap()
                .as_deref(),
            Some(&b"dev-val"[..])
        );

        mock.set_collection_locked(true);
        let before_unlocks = mock.unlock_count();
        let locked_store =
            linux_secrets::LinuxSecretServiceStore::new("dev.exact.b11.sec".into(), false);
        assert_eq!(
            locked_store
                .read("iso", &SecretOptions::default())
                .unwrap()
                .as_deref(),
            Some(&b"prod-val"[..])
        );
        assert!(
            mock.unlock_count() > before_unlocks,
            "locked keyring must invoke Secret Service Unlock"
        );

        mock.set_collection_locked(true);
        mock.set_unlock_blocks(true);
        let cancel_store = std::sync::Arc::new(linux_secrets::LinuxSecretServiceStore::new(
            "dev.exact.b11.cancel".into(),
            false,
        ));
        let store_w = cancel_store.clone();
        let (done_tx, done_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let res = store_w.read(
                "iso",
                &SecretOptions {
                    scope: (77, 9),
                    ..SecretOptions::default()
                },
            );
            let _ = done_tx.send(res);
        });
        std::thread::sleep(Duration::from_millis(80));
        cancel_store.cancel_request(77, 9);
        let res = done_rx
            .recv_timeout(Duration::from_secs(3))
            .expect("cancelled unlock must return promptly");
        worker.join().unwrap();
        let err = res.expect_err("cancelled unlock must fail");
        assert_eq!(err.code, "E_CANCELLED", "got: {err:?}");
        mock.set_unlock_blocks(false);
        mock.set_collection_locked(false);
        prod_store.delete("iso", &SecretOptions::default()).unwrap();
        dev_store.delete("iso", &SecretOptions::default()).unwrap();
    }

    let mut rust_life_built = None;
    let mut rust_bg_built = None;

    // 3. Run ALL 5 canonical suite programs in BOTH Rust and C!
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

        // Row 2: life (window state + logind PrepareForSleep + Inhibit delay lock)
        let life = build_suite_row("life", lang, release);
        {
            let mut app = open_suite_app(&life, None);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "foreground");
            app.window_active(false);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "background");
            app.window_active(true);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "foreground");

            let before_inhibit = mock.inhibit_count();
            assert_eq!(call_text(&mut app, "probeBgTask", vec![]), "life-ok");
            assert!(
                mock.inhibit_count() > before_inhibit,
                "begin_background_task must call logind Inhibit"
            );
            assert!(
                mock.all_inhibitors_released(),
                "end_task must close the logind inhibitor FD"
            );

            mock.emit_prepare_for_sleep(true);
            let deadline = Instant::now() + Duration::from_secs(5);
            while call_text(&mut app, "lifeStatus", vec![]) != "background" {
                assert!(
                    Instant::now() < deadline,
                    "PrepareForSleep(true) did not reach {lang}"
                );
                std::thread::sleep(Duration::from_millis(15));
            }
            mock.emit_prepare_for_sleep(false);
            let deadline = Instant::now() + Duration::from_secs(5);
            while call_text(&mut app, "lifeStatus", vec![]) != "foreground" {
                assert!(
                    Instant::now() < deadline,
                    "PrepareForSleep(false) did not reach {lang}"
                );
                std::thread::sleep(Duration::from_millis(15));
            }
            // B.8: suspend + resume while window is inactive must keep app in background.
            app.window_active(false);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "background");
            mock.emit_prepare_for_sleep(true);
            std::thread::sleep(Duration::from_millis(50));
            mock.emit_prepare_for_sleep(false);
            std::thread::sleep(Duration::from_millis(80));
            assert_eq!(
                call_text(&mut app, "lifeStatus", vec![]),
                "background",
                "PrepareForSleep(false) while window is inactive must not send FOREGROUND ({lang})"
            );
            app.window_active(true);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "foreground");
        }
        if lang == "rust" {
            rust_life_built = Some(life);
        }

        // Row 3: secrets (Secret Service + 72 KiB payload + reload + E_DENIED + TPM E_UNSUPPORTED)
        let secrets = if lang == "rust" {
            &secrets_rs
        } else {
            // Build C secrets row
            &build_suite_row("secrets", "c", release)
        };
        {
            let mut app = open_suite_app(secrets, None);
            assert_eq!(
                call_text(&mut app, "secretOp", vec![Value::from("read")]),
                "missing"
            );
            assert_eq!(
                call_text(&mut app, "secretOp", vec![Value::from("save")]),
                "saved"
            );
            drop(app);

            let mut app2 = open_suite_app(secrets, None);
            assert_eq!(
                call_text(&mut app2, "secretOp", vec![Value::from("read")]),
                "after-reload"
            );
            assert_eq!(dir_contains_bytes(xdg_root.path(), b"after-reload"), None);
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

            let key_res = app2.run_source_blocking(
                "secretOp",
                &encode_args(vec![Value::from("keys")]),
                Duration::from_secs(10),
            );
            if linux_tpm::probe_tpm().is_ok() {
                assert_eq!(value_text(key_res.unwrap()), "keys-ok");
            } else {
                let err = key_res.expect_err("TPM keys must fail with E_UNSUPPORTED when absent");
                assert!(
                    err.contains("E_UNSUPPORTED"),
                    "expected E_UNSUPPORTED, got: {err}"
                );
                assert!(
                    err.contains("tpm") || err.contains("TPM") || err.contains("tss2"),
                    "expected TPM/tss2 reason, got: {err}"
                );
            }
        }

        // Row 4: files (XDG app folders)
        let files = build_suite_row("files", lang, release);
        {
            let mut app = open_suite_app(&files, None);
            assert_eq!(
                call_text(&mut app, "fileOp", vec![Value::from("read")]),
                "missing"
            );
            assert_eq!(
                call_text(&mut app, "fileOp", vec![Value::from("write")]),
                "wrote"
            );
            let expected_path =
                data_home.join("exact/apps/dev.exact.suite.files/private/notes/hello.txt");
            assert_eq!(fs::read_to_string(&expected_path).unwrap(), "from-files");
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

        // Row 5: background (systemd user timer units + headless source execution + cleanup)
        let bg = build_suite_row("background", lang, release);
        {
            let _ = fs::remove_file(
                data_home.join("exact/apps/dev.exact.suite.background/private/bg-status.txt"),
            );
            let mut app = open_suite_app(&bg, Some(PathBuf::from("/usr/local/bin/exact-suite-bg")));
            assert_eq!(call_text(&mut app, "readWork", vec![]), "pending");
            let sched = call_text(&mut app, "scheduleWork", vec![]);
            assert!(
                sched.starts_with("scheduled:"),
                "unexpected schedule reply: {sched}"
            );

            let base = linux_background::systemd_unit_base(
                "dev.exact.suite.background",
                false,
                "sync",
                false,
            );
            let svc_unit = systemd_dir.join(format!("{base}.service"));
            let tmr_unit = systemd_dir.join(format!("{base}.timer"));
            assert!(svc_unit.is_file(), "missing systemd .service unit");
            assert!(tmr_unit.is_file(), "missing systemd .timer unit");
            let svc_text = fs::read_to_string(&svc_unit).unwrap();
            let tmr_text = fs::read_to_string(&tmr_unit).unwrap();
            assert!(svc_text.contains("--background \"bgTick\""), "{svc_text}");
            assert!(
                svc_text.contains("ConditionFileIsExecutable=/usr/local/bin/exact-suite-bg"),
                "{svc_text}"
            );
            assert!(svc_text.contains("--require-network"), "{svc_text}");
            assert!(
                !svc_text.contains("After=network-online.target"),
                "{svc_text}"
            );
            assert!(!tmr_text.contains("Persistent=true"), "{tmr_text}");

            let mut headless =
                open_suite_app(&bg, Some(PathBuf::from("/usr/local/bin/exact-suite-bg")));
            assert_eq!(call_text(&mut headless, "bgTick", vec![]), "done");
            assert_eq!(call_text(&mut app, "readWork", vec![]), "bg-done");

            assert_eq!(call_text(&mut app, "cancelWork", vec![]), "cancelled");
            assert!(
                !svc_unit.exists() && !tmr_unit.exists(),
                "cancel must remove unit files"
            );

            let _ = call_text(&mut app, "scheduleWork", vec![]);
            assert!(svc_unit.is_file() && tmr_unit.is_file());
            let removed = clean_background_schedules("dev.exact.suite.background", false).unwrap();
            assert_eq!(removed, 2);
            assert!(!svc_unit.exists() && !tmr_unit.exists());
        }
        if lang == "rust" {
            rust_bg_built = Some(bg);
        }

        println!(
            "[LINUX_SUITE] lang={lang} mode={mode} timers=ok life=ok secrets=ok files=ok background=ok"
        );
    }

    // 4. Linux-specific: xdg-desktop-portal picker + persistent document grants across relaunch +
    //    inotify watching 150 directories without any Exact limit.
    {
        let external_dir = tempfile::tempdir().unwrap();
        let picked_path = external_dir.path().join("picked-doc.txt");
        fs::write(&picked_path, "portal-persisted-content").unwrap();
        mock.set_portal_paths(vec![picked_path.clone()], false);

        let app_data = data_home.join("exact/apps/dev.exact.portal.test");
        fs::create_dir_all(&app_data).unwrap();
        let picker1 = linux_files::LinuxPortalPicker::new_with_bus(
            "dev.exact.portal.test".into(),
            app_data.clone(),
            Some(mock.address.clone()),
        )
        .with_parent_window_override("x11:1234abcd".into());
        let items = picker1
            .pick(&PickRequest {
                is_dir: false,
                multiple: false,
                writable: true,
                persist: true,
                types: vec!["txt".into()],
            })
            .expect("portal pick");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].path.as_deref(), Some(picked_path.as_path()));
        assert!(!items[0].bookmark.is_empty());
        assert_eq!(mock.last_portal_parent(), "x11:1234abcd");
        assert_eq!(
            mock.last_doc_add_flags() & 8,
            0,
            "file grant must not set directory flag"
        );
        assert!(
            !app_data.join("portal-grants.json").exists(),
            "B.18: portal-grants.json must not be written"
        );
        assert!(
            mock.registered_doc_count() >= 1,
            "portal Documents.AddFull must be called"
        );
        let bookmark = items[0].bookmark.clone();

        // B.18: folder pick must pass directory flag (8) to Documents.AddFull.
        mock.set_portal_paths(vec![external_dir.path().to_path_buf()], false);
        let dir_items = picker1
            .pick(&PickRequest {
                is_dir: true,
                multiple: false,
                writable: true,
                persist: true,
                types: vec![],
            })
            .expect("portal folder pick");
        assert!(dir_items[0].is_dir);
        assert_eq!(
            mock.last_doc_add_flags() & 8,
            8,
            "B.18: folder grant must set AddFull directory flag (8)"
        );

        // B.17: non-UTF-8 Unix file name survives URI decode + portal bookmark round-trip.
        {
            use std::ffi::OsString;
            use std::os::unix::ffi::OsStringExt;
            let raw_name = OsString::from_vec(b"nonutf8-\xFF\xFE.bin".to_vec());
            let non_utf8_path = external_dir.path().join(raw_name);
            fs::write(&non_utf8_path, b"raw-bytes-ok").unwrap();
            mock.set_portal_paths(vec![non_utf8_path.clone()], false);
            let nu_items = picker1
                .pick(&PickRequest {
                    is_dir: false,
                    multiple: false,
                    writable: false,
                    persist: true,
                    types: vec![],
                })
                .expect("non-UTF-8 portal pick");
            assert_eq!(nu_items[0].path.as_deref(), Some(non_utf8_path.as_path()));
            let reopened_nu = picker1
                .open_picked(&nu_items[0].bookmark, false)
                .expect("reopen non-UTF-8 bookmark");
            assert_eq!(reopened_nu.path.as_deref(), Some(non_utf8_path.as_path()));
            assert_eq!(
                fs::read(reopened_nu.path.unwrap()).unwrap(),
                b"raw-bytes-ok"
            );
            picker1.release_picked(reopened_nu.lease_id);
        }

        // B.15: cancelling a live blocking portal pick sends Close, quits the worker GMainLoop,
        // and returns E_CANCELLED promptly without leaking the worker thread.
        {
            mock.set_portal_blocks(true);
            let before_close = mock.portal_close_count();
            let picker_arc = Arc::new(linux_files::LinuxPortalPicker::new_with_bus(
                "dev.exact.portal.cancel".into(),
                app_data.clone(),
                Some(mock.address.clone()),
            ));
            let p_w = picker_arc.clone();
            let (done_tx, done_rx) = mpsc::channel();
            let t = std::thread::spawn(move || {
                let r = p_w.pick_for(
                    99,
                    7,
                    &PickRequest {
                        is_dir: false,
                        multiple: false,
                        writable: false,
                        persist: false,
                        types: vec![],
                    },
                );
                let _ = done_tx.send(r);
            });
            std::thread::sleep(Duration::from_millis(80));
            picker_arc.cancel_pick(99, 7);
            let res = done_rx
                .recv_timeout(Duration::from_secs(3))
                .expect("cancelled portal pick must quit loop and join worker promptly");
            t.join().unwrap();
            assert_eq!(res.unwrap_err().code, "E_CANCELLED");
            assert!(
                mock.portal_close_count() > before_close,
                "cancel must send org.freedesktop.portal.Request.Close"
            );
            mock.set_portal_blocks(false);
        }
        drop(picker1);

        let picker2 = linux_files::LinuxPortalPicker::new_with_bus(
            "dev.exact.portal.test".into(),
            app_data.clone(),
            Some(mock.address.clone()),
        );
        let reopened = picker2
            .open_picked(&bookmark, true)
            .expect("reopen persisted portal bookmark after relaunch");
        assert_eq!(reopened.path.as_deref(), Some(picked_path.as_path()));
        assert_eq!(
            fs::read_to_string(reopened.path.unwrap()).unwrap(),
            "portal-persisted-content"
        );
        picker2.release_picked(reopened.lease_id);

        let folders = linux_files::xdg_app_folders("dev.exact.inotify.test", false, None);
        let watch_root = folders.data.join("many-dirs");
        for i in 0..150 {
            fs::create_dir_all(watch_root.join(format!("d{i:03}"))).unwrap();
        }
        let changes = Arc::new(Mutex::new(Vec::<FileChange>::new()));
        let changes_cb = changes.clone();
        let file_svc = HostFileService::new(
            folders,
            Arc::new(DirAssetBackend::new(None)),
            Arc::new(picker2),
            move |ev| {
                changes_cb.lock().unwrap().push(ev);
            },
        );
        let mut watch_ids = Vec::with_capacity(150);
        for i in 0..150 {
            watch_ids.push(
                file_svc
                    .watch(&watch_root.join(format!("d{i:03}")), false)
                    .expect("inotify watch"),
            );
        }
        let probe_file = watch_root.join("d149/ping.txt");
        fs::write(&probe_file, b"hi").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if changes
                .lock()
                .unwrap()
                .iter()
                .any(|c| c.path.ends_with("ping.txt"))
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "inotify change in d149 did not arrive"
            );
            std::thread::sleep(Duration::from_millis(15));
        }
        file_svc.unwatch_all();
        println!("[LINUX_PORTAL_INOTIFY] portal_bookmark_relaunch=ok inotify_150_dirs=ok");
    }

    // 5. Direct TPM store negative diagnostic check (verify explicit reason).
    if linux_tpm::probe_tpm().is_err() {
        let tpm = linux_tpm::LinuxTpmKeyStore::new(
            "dev.exact.tpm.probe".into(),
            data_home.join("tpm-probe"),
        );
        let err = tpm
            .make("k1", &KeyOptions::default())
            .expect_err("TPM make must fail with E_UNSUPPORTED when absent");
        assert_eq!(err.code, "E_UNSUPPORTED");
        assert!(
            err.message.contains("tpm")
                || err.message.contains("TPM")
                || err.message.contains("tss2"),
            "unexpected TPM error message: {}",
            err.message
        );
    }

    // 6. Direct-vs-Exact performance benchmarks for all 5 services.
    bench_linux_timers();
    bench_linux_life(&mock.address, rust_life_built.as_ref().unwrap());
    bench_linux_secrets();
    bench_linux_files();
    bench_linux_background(rust_bg_built.as_ref().unwrap());
}
