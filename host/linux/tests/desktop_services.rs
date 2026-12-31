//! Linux integration tests and direct-vs-Exact benchmarks for the five compiled app-code
//! services (`timers`, `life`, `secrets`, `files`, `background`) in Rust and C (LLP 1279 step 5d).
#![cfg(target_os = "linux")]

#[path = "desktop_services/common.rs"]
mod common;
#[path = "desktop_services/dbus_mock.rs"]
mod dbus_mock;

use common::{
    bench_files_common, build_suite_row, call_text, encode_args, median_us, open_suite_app, p95_us,
    verify_files_row, verify_secrets_roundtrip, verify_timers_row, BuiltSuiteApp,
};
use dbus_mock::{dir_contains_bytes, PrivateDbusMock};
use exact_library_build::Host as BuildHost;
use exact_linux::{
    app_code_services::{
        clean_background_schedules, linux_background, linux_files, linux_secrets, linux_tpm,
        service_files::{DirAssetBackend, FileChange, HostFileService, PickRequest, PickedBackend},
        service_secrets::native::{
            HardwareKeyStore, KeyOptions, NativeSecretStore, SecretOptions, UnlockPolicy,
        },
        service_timers::OsTimerScheduler,
    },
    Calls,
};
use exact_plan::Value;
use std::{
    ffi::{c_int, c_void, OsString},
    fs,
    os::unix::ffi::OsStringExt,
    path::PathBuf,
    ptr,
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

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
        new_v: *const Itimerspec,
        old_v: *mut Itimerspec,
    ) -> c_int;
    fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
    fn close(fd: c_int) -> c_int;
}

fn bench_linux_timers() {
    let fd = unsafe { timerfd_create(1, 0o2000000) };
    assert!(fd >= 0);
    let (tx, rx) = mpsc::channel::<(u64, Instant)>();
    let sched = OsTimerScheduler::new(move |id| {
        let _ = tx.send((id, Instant::now()));
    });
    for delay_ms in [1u64, 5, 10] {
        let delay = Duration::from_millis(delay_ms);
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
        for w in 0..3u64 {
            assert_eq!(unsafe { timerfd_settime(fd, 0, &spec, ptr::null_mut()) }, 0);
            let mut exp = 0u64;
            assert_eq!(unsafe { read(fd, (&raw mut exp).cast(), 8) }, 8);
            sched.set(w + 1, delay);
            let _ = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        }
        let (mut direct_over, mut exact_over, mut paired_delta) = (
            Vec::with_capacity(20),
            Vec::with_capacity(20),
            Vec::with_capacity(20),
        );
        for i in 0..20u64 {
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
            assert_eq!(fired, 100 + i);
            let d_us = t_direct.saturating_sub(delay).as_secs_f64() * 1e6;
            let e_us = fired_at
                .saturating_duration_since(t0)
                .saturating_sub(delay)
                .as_secs_f64()
                * 1e6;
            direct_over.push(d_us);
            exact_over.push(e_us);
            paired_delta.push(e_us - d_us);
        }
        let (d_med, d_p95, e_med, e_p95, delta) = (
            median_us(&mut direct_over),
            p95_us(&mut direct_over),
            median_us(&mut exact_over),
            p95_us(&mut exact_over),
            median_us(&mut paired_delta),
        );
        let delta_min = paired_delta.first().copied().unwrap_or(delta);
        println!("[LINUX_BENCH] timers_{delay_ms}ms direct_overshoot_med={d_med:.1}us (p95={d_p95:.1}us) exact_overshoot_med={e_med:.1}us (p95={e_p95:.1}us) paired_delta_med={delta:+.1}us paired_delta_min={delta_min:+.1}us");
        assert!(
            delta_min <= 100.0,
            "timer overhead exceeded 100us: min={delta_min:.1}us"
        );
    }
    unsafe { close(fd) };
}

fn bench_linux_life(bus_addr: &str, life_built: &BuiltSuiteApp) {
    use gio::{
        glib::{prelude::*, variant::Handle},
        prelude::*,
    };
    let mut direct_us = Vec::with_capacity(20);
    for _ in 0..20 {
        let t0 = Instant::now();
        let conn = gio::DBusConnection::for_address_sync(
            bus_addr,
            gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
            None,
            gio::Cancellable::NONE,
        )
        .unwrap();
        let (rep, fds) = conn
            .call_with_unix_fd_list_sync(
                Some("org.freedesktop.login1"),
                "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager",
                "Inhibit",
                Some(&("sleep", "bench", "bench", "delay").to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                2_000,
                gio::UnixFDList::NONE,
                gio::Cancellable::NONE,
            )
            .unwrap();
        let (Handle(idx),) = rep.get::<(Handle,)>().unwrap();
        drop(fds.unwrap().get(idx).unwrap());
        let _ = conn.close_sync(gio::Cancellable::NONE);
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
    let (d, e) = (median_us(&mut direct_us), median_us(&mut exact_us));
    println!(
        "[LINUX_BENCH] life_inhibit direct_med={d:.1}us exact_med={e:.1}us ratio={:.2}x",
        e / d.max(0.1)
    );
}

fn bench_linux_secrets() {
    use gio::prelude::*;
    use libsecret::{
        prelude::*, Collection, CollectionFlags, Item, ItemCreateFlags, Schema,
        SchemaAttributeType, SchemaFlags, Service, ServiceFlags, Value as SecValue,
    };
    let store = linux_secrets::LinuxSecretServiceStore::new("dev.exact.bench.sec".into(), false);
    let (opts, payload) = (SecretOptions::default(), vec![b'S'; 1024]);
    store.write("bench", &payload, &opts).unwrap();
    let _ = store.read("bench", &opts).unwrap();
    store.delete("bench", &opts).unwrap();

    let svc = Service::open_sync(
        Service::static_type(),
        None,
        ServiceFlags::OPEN_SESSION,
        gio::Cancellable::NONE,
    )
    .unwrap();
    let col = Collection::for_alias_sync(
        Some(&svc),
        "default",
        CollectionFlags::NONE,
        gio::Cancellable::NONE,
    )
    .unwrap()
    .unwrap();
    let schema = Schema::new(
        "org.exact3.AppSecret",
        SchemaFlags::NONE,
        std::collections::HashMap::from(
            ["application", "name"].map(|k| (k, SchemaAttributeType::String)),
        ),
    );
    let payload_str = std::str::from_utf8(&payload).unwrap();
    let mut direct_us = Vec::with_capacity(20);
    for _ in 0..20 {
        let t0 = Instant::now();
        let sv = SecValue::new(payload_str, "application/octet-stream");
        let item = Item::create_sync(
            &col,
            Some(&schema),
            std::collections::HashMap::from([
                ("application", "dev.exact.bench.direct"),
                ("name", "bench"),
            ]),
            "bench",
            &sv,
            ItemCreateFlags::REPLACE,
            gio::Cancellable::NONE,
        )
        .unwrap();
        item.load_secret_sync(gio::Cancellable::NONE).unwrap();
        item.delete_sync(gio::Cancellable::NONE).unwrap();
        direct_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    let mut exact_us = Vec::with_capacity(20);
    for _ in 0..20 {
        let t0 = Instant::now();
        store.write("bench", &payload, &opts).unwrap();
        assert_eq!(
            store.read("bench", &opts).unwrap().unwrap().len(),
            payload.len()
        );
        store.delete("bench", &opts).unwrap();
        exact_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    let (d, e) = (median_us(&mut direct_us), median_us(&mut exact_us));
    println!(
        "[LINUX_BENCH] secrets_1kb_wrd direct_med={d:.1}us exact_med={e:.1}us ratio={:.2}x",
        e / d.max(0.1)
    );
}

fn bench_linux_background(bg_built: &BuiltSuiteApp) {
    let (dir, _) = linux_background::systemd_user_dir().unwrap();
    fs::create_dir_all(&dir).unwrap();
    let (svc_p, tmr_p) = (
        dir.join("direct-bench.service"),
        dir.join("direct-bench.timer"),
    );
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
    let _ = (
        call_text(&mut app, "scheduleWork", vec![]),
        call_text(&mut app, "cancelWork", vec![]),
    );
    let mut exact_us = Vec::with_capacity(50);
    for _ in 0..50 {
        let t0 = Instant::now();
        assert!(call_text(&mut app, "scheduleWork", vec![]).starts_with("scheduled:"));
        assert_eq!(call_text(&mut app, "cancelWork", vec![]), "cancelled");
        exact_us.push(t0.elapsed().as_secs_f64() * 1e6);
    }
    let (d, e) = (median_us(&mut direct_us), median_us(&mut exact_us));
    println!(
        "[LINUX_BENCH] bg_systemd_reg_unreg direct_med={d:.1}us exact_med={e:.1}us ratio={:.2}x",
        e / d.max(0.1)
    );
}

#[test]
fn linux_five_services_rust_c_and_benchmarks() {
    let release = cfg!(not(debug_assertions));
    let mode = if release { "release" } else { "debug" };
    println!("[LINUX_SERVICES] mode={mode}");

    let mock = PrivateDbusMock::start();
    let xdg_root = tempfile::tempdir().unwrap();
    let (data_home, cache_home, runtime_dir, systemd_dir) = (
        xdg_root.path().join("data"),
        xdg_root.path().join("cache"),
        xdg_root.path().join("runtime"),
        xdg_root.path().join("systemd-user"),
    );
    for d in [&data_home, &cache_home, &runtime_dir, &systemd_dir] {
        fs::create_dir_all(d).unwrap();
    }
    unsafe {
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &mock.address);
        std::env::set_var("EXACT_LINUX_LOGIND_BUS", &mock.address);
        std::env::set_var("EXACT_LINUX_PORTAL_BUS", &mock.address);
        std::env::set_var("XDG_DATA_HOME", &data_home);
        std::env::set_var("XDG_CACHE_HOME", &cache_home);
        std::env::set_var("XDG_RUNTIME_DIR", &runtime_dir);
        std::env::set_var("EXACT_SYSTEMD_USER_DIR", &systemd_dir);
    }

    // 1. Absent org.freedesktop.secrets refuses and writes NO plain file.
    assert!(linux_secrets::probe_secret_service()
        .unwrap_err()
        .contains("org.freedesktop.secrets"));
    let secrets_rs = build_suite_row("secrets", "rust", BuildHost::Linux, "linux", release);
    {
        let mut app = open_suite_app(&secrets_rs, None);
        let err = app
            .run_source_blocking(
                "secretOp",
                &encode_args(vec![Value::from("save")]),
                Duration::from_secs(10),
            )
            .unwrap_err();
        assert!(err.contains("org.freedesktop.secrets"), "{err}");
        assert_eq!(dir_contains_bytes(xdg_root.path(), b"after-reload"), None);
    }

    // 2. Enable Secret Service + verify B.10 (unlock refusal), B.11 (locked unlock + cancel), B.12 (dev/prod isolation).
    mock.enable_secret_service();
    linux_secrets::probe_secret_service().expect("org.freedesktop.secrets live");
    linux_files::probe_desktop_portal().expect("xdg-desktop-portal live");
    {
        let prod = linux_secrets::LinuxSecretServiceStore::new("dev.exact.b11.sec".into(), false);
        let dev = linux_secrets::LinuxSecretServiceStore::new("dev.exact.b11.sec".into(), true);
        assert_eq!(
            prod.write(
                "tok",
                b"v",
                &SecretOptions {
                    unlock: UnlockPolicy::UserPresence,
                    ..Default::default()
                }
            )
            .unwrap_err()
            .code,
            "E_UNSUPPORTED"
        );
        prod.write("iso", b"prod-val", &SecretOptions::default())
            .unwrap();
        dev.write("iso", b"dev-val", &SecretOptions::default())
            .unwrap();
        assert_eq!(
            prod.read("iso", &SecretOptions::default())
                .unwrap()
                .as_deref(),
            Some(&b"prod-val"[..])
        );
        assert_eq!(
            dev.read("iso", &SecretOptions::default())
                .unwrap()
                .as_deref(),
            Some(&b"dev-val"[..])
        );

        mock.set_collection_locked(true);
        let before = mock.unlock_count();
        let locked = linux_secrets::LinuxSecretServiceStore::new("dev.exact.b11.sec".into(), false);
        assert_eq!(
            locked
                .read("iso", &SecretOptions::default())
                .unwrap()
                .as_deref(),
            Some(&b"prod-val"[..])
        );
        assert!(mock.unlock_count() > before);

        mock.set_collection_locked(true);
        mock.set_unlock_blocks(true);
        let cs = Arc::new(linux_secrets::LinuxSecretServiceStore::new(
            "dev.exact.b11.cancel".into(),
            false,
        ));
        let (cw, (tx, rx)) = (cs.clone(), mpsc::channel());
        let t = std::thread::spawn(move || {
            let _ = tx.send(cw.read(
                "iso",
                &SecretOptions {
                    scope: (77, 9),
                    ..Default::default()
                },
            ));
        });
        std::thread::sleep(Duration::from_millis(80));
        cs.cancel_request(77, 9);
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(3))
                .unwrap()
                .unwrap_err()
                .code,
            "E_CANCELLED"
        );
        t.join().unwrap();
        mock.set_unlock_blocks(false);
        mock.set_collection_locked(false);
        prod.delete("iso", &SecretOptions::default()).unwrap();
        dev.delete("iso", &SecretOptions::default()).unwrap();
    }

    let (mut rust_life_built, mut rust_bg_built) = (None, None);
    for lang in ["rust", "c"] {
        verify_timers_row(&build_suite_row(
            "timers",
            lang,
            BuildHost::Linux,
            "linux",
            release,
        ));

        let life = build_suite_row("life", lang, BuildHost::Linux, "linux", release);
        {
            let mut app = open_suite_app(&life, None);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "foreground");
            app.window_active(false);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "background");
            app.window_active(true);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "foreground");
            let before = mock.inhibit_count();
            assert_eq!(call_text(&mut app, "probeBgTask", vec![]), "life-ok");
            assert!(mock.inhibit_count() > before && mock.all_inhibitors_released());
            for (sleep, want) in [(true, "background"), (false, "foreground")] {
                mock.emit_prepare_for_sleep(sleep);
                let dl = Instant::now() + Duration::from_secs(5);
                while call_text(&mut app, "lifeStatus", vec![]) != want {
                    assert!(
                        Instant::now() < dl,
                        "PrepareForSleep({sleep}) missed for {lang}"
                    );
                    std::thread::sleep(Duration::from_millis(15));
                }
            }
            // B.8: suspend+resume while inactive must stay background.
            app.window_active(false);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "background");
            mock.emit_prepare_for_sleep(true);
            std::thread::sleep(Duration::from_millis(50));
            mock.emit_prepare_for_sleep(false);
            std::thread::sleep(Duration::from_millis(80));
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "background");
            app.window_active(true);
            assert_eq!(call_text(&mut app, "lifeStatus", vec![]), "foreground");
        }
        if lang == "rust" {
            rust_life_built = Some(life);
        }

        let secrets_c;
        let secrets = if lang == "rust" {
            &secrets_rs
        } else {
            secrets_c = build_suite_row("secrets", "c", BuildHost::Linux, "linux", release);
            &secrets_c
        };
        verify_secrets_roundtrip(secrets, linux_tpm::probe_tpm().is_ok(), || {
            assert_eq!(dir_contains_bytes(xdg_root.path(), b"after-reload"), None);
        });

        let files = build_suite_row("files", lang, BuildHost::Linux, "linux", release);
        verify_files_row(
            &files,
            Some(&data_home.join("exact/apps/dev.exact.suite.files/private/notes/hello.txt")),
        );

        let bg = build_suite_row("background", lang, BuildHost::Linux, "linux", release);
        {
            let _ = fs::remove_file(
                data_home.join("exact/apps/dev.exact.suite.background/private/bg-status.txt"),
            );
            let mut app = open_suite_app(&bg, Some(PathBuf::from("/usr/local/bin/exact-suite-bg")));
            assert_eq!(call_text(&mut app, "readWork", vec![]), "pending");
            assert!(call_text(&mut app, "scheduleWork", vec![]).starts_with("scheduled:"));
            let base = linux_background::systemd_unit_base(
                "dev.exact.suite.background",
                false,
                "sync",
                false,
            );
            let (svc_unit, tmr_unit) = (
                systemd_dir.join(format!("{base}.service")),
                systemd_dir.join(format!("{base}.timer")),
            );
            let (svc_txt, tmr_txt) = (
                fs::read_to_string(&svc_unit).unwrap(),
                fs::read_to_string(&tmr_unit).unwrap(),
            );
            assert!(
                svc_txt.contains("--background \"bgTick\"")
                    && svc_txt.contains("ConditionFileIsExecutable=/usr/local/bin/exact-suite-bg")
                    && svc_txt.contains("--require-network")
                    && !svc_txt.contains("After=network-online.target")
                    && !tmr_txt.contains("Persistent=true")
            );
            let mut headless =
                open_suite_app(&bg, Some(PathBuf::from("/usr/local/bin/exact-suite-bg")));
            assert_eq!(call_text(&mut headless, "bgTick", vec![]), "done");
            assert_eq!(call_text(&mut app, "readWork", vec![]), "bg-done");
            assert_eq!(call_text(&mut app, "cancelWork", vec![]), "cancelled");
            assert!(!svc_unit.exists() && !tmr_unit.exists());
            let _ = call_text(&mut app, "scheduleWork", vec![]);
            assert_eq!(
                clean_background_schedules("dev.exact.suite.background", false).unwrap(),
                2
            );
            assert!(!svc_unit.exists() && !tmr_unit.exists());
        }
        if lang == "rust" {
            rust_bg_built = Some(bg);
        }
        println!("[LINUX_SUITE] lang={lang} mode={mode} timers=ok life=ok secrets=ok files=ok background=ok");
    }

    // 4. Portal picker (B.15 cancel, B.16 parent, B.17 non-UTF-8, B.18 directory flag & no grants file) + 150-dir inotify.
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
            .unwrap();
        assert_eq!(
            (
                items.len(),
                items[0].path.as_deref(),
                mock.last_portal_parent().as_str(),
                mock.last_doc_add_flags() & 8
            ),
            (1, Some(picked_path.as_path()), "x11:1234abcd", 0)
        );
        assert!(!app_data.join("portal-grants.json").exists() && mock.registered_doc_count() >= 1);
        let bookmark = items[0].bookmark.clone();

        mock.set_portal_paths(vec![external_dir.path().to_path_buf()], false);
        assert!(
            picker1
                .pick(&PickRequest {
                    is_dir: true,
                    multiple: false,
                    writable: true,
                    persist: true,
                    types: vec![]
                })
                .unwrap()[0]
                .is_dir
        );
        assert_eq!(mock.last_doc_add_flags() & 8, 8);

        let non_utf8_path = external_dir
            .path()
            .join(OsString::from_vec(b"nonutf8-\xFF\xFE.bin".to_vec()));
        fs::write(&non_utf8_path, b"raw-bytes-ok").unwrap();
        mock.set_portal_paths(vec![non_utf8_path.clone()], false);
        let nu = picker1.pick(&PickRequest::default()).unwrap();
        let reopened_nu = picker1.open_picked(&nu[0].bookmark, false).unwrap();
        assert_eq!(
            fs::read(reopened_nu.path.unwrap()).unwrap(),
            b"raw-bytes-ok"
        );
        picker1.release_picked(reopened_nu.lease_id);

        mock.set_portal_blocks(true);
        let before_close = mock.portal_close_count();
        let pa = Arc::new(linux_files::LinuxPortalPicker::new_with_bus(
            "dev.exact.portal.cancel".into(),
            app_data.clone(),
            Some(mock.address.clone()),
        ));
        let (pw, (tx, rx)) = (pa.clone(), mpsc::channel());
        let t = std::thread::spawn(move || {
            let _ = tx.send(pw.pick_for(99, 7, &PickRequest::default()));
        });
        std::thread::sleep(Duration::from_millis(80));
        pa.cancel_pick(99, 7);
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(3))
                .unwrap()
                .unwrap_err()
                .code,
            "E_CANCELLED"
        );
        t.join().unwrap();
        assert!(mock.portal_close_count() > before_close);
        mock.set_portal_blocks(false);
        drop(picker1);

        let picker2 = linux_files::LinuxPortalPicker::new_with_bus(
            "dev.exact.portal.test".into(),
            app_data,
            Some(mock.address.clone()),
        );
        let reopened = picker2.open_picked(&bookmark, true).unwrap();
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
        let cb = changes.clone();
        let svc = HostFileService::new(
            folders,
            Arc::new(DirAssetBackend::new(None)),
            Arc::new(picker2),
            move |ev| cb.lock().unwrap().push(ev),
        );
        for i in 0..150 {
            svc.watch(&watch_root.join(format!("d{i:03}")), false)
                .unwrap();
        }
        fs::write(watch_root.join("d149/ping.txt"), b"hi").unwrap();
        let dl = Instant::now() + Duration::from_secs(5);
        while !changes
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.path.ends_with("ping.txt"))
        {
            assert!(Instant::now() < dl);
            std::thread::sleep(Duration::from_millis(15));
        }
        svc.unwatch_all();
        println!("[LINUX_PORTAL_INOTIFY] portal_bookmark_relaunch=ok inotify_150_dirs=ok");
    }

    if linux_tpm::probe_tpm().is_err() {
        let tpm = linux_tpm::LinuxTpmKeyStore::new(
            "dev.exact.tpm.probe".into(),
            data_home.join("tpm-probe"),
        );
        assert_eq!(
            tpm.make("k1", &KeyOptions::default()).unwrap_err().code,
            "E_UNSUPPORTED"
        );
    }

    // 5. B.6 non-blocking dispatch latency check on turn thread.
    {
        use exact_linux::app_code_services::library_session::{
            abi, services::BackgroundBackend, BgRequest, Replies, Token,
        };
        let mut bg = linux_background::LinuxSystemdBackgroundBackend::new(
            "background.sync",
            "dev.exact.b6".into(),
            true,
            Some(PathBuf::from("/bin/true")),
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
        println!("[LINUX_BENCH] b6_bg_register_turn_dispatch={dispatch_us:.1}us");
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
    }

    bench_linux_timers();
    bench_linux_life(&mock.address, rust_life_built.as_ref().unwrap());
    bench_linux_secrets();
    let bf = linux_files::xdg_app_folders("dev.exact.bench.files", false, None);
    let bp = Arc::new(linux_files::LinuxPortalPicker::new(
        "dev.exact.bench.files".into(),
        bf.data.clone(),
    ));
    bench_files_common("LINUX_BENCH", bf, bp);
    bench_linux_background(rust_bg_built.as_ref().unwrap());
}
