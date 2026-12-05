//! The store read while UIKit finishes launching, which the first boot takes.
use super::*;
use std::collections::BTreeMap;
use std::sync::Condvar;

/// Fresh store reads by grants: tests run in parallel, each with grants of its own.
static READS: Mutex<BTreeMap<String, usize>> = Mutex::new(BTreeMap::new());

pub(super) fn count(grants: &str, fresh: bool) {
    if fresh {
        *READS.lock().unwrap().entry(grants.to_owned()).or_default() += 1;
    }
}
fn reads(grants: &str) -> usize {
    READS.lock().unwrap().get(grants).copied().unwrap_or(0)
}

#[test]
fn the_first_boot_takes_the_early_read_unless_a_launch_write_followed_and_later_boots_read() {
    for prepared in [false, true] {
        for written in [false, true] {
            // The preload's request, and each boot's
            let server = Server::new(3);
            let source = server.source(PreloadWhen::Start, false);
            let launch = fixture();
            launch.begin(false, factory(&source));
            launch.0.set.get().unwrap().control.wait_definitions();
            launch.read_store(&source.grants, "", memory_endow);
            assert_eq!(reads(&source.grants), 1);
            if written {
                launch.store_written();
            }
            let (wake, wakes) = channel();
            let (_bridge, _) = boot(source.clone(), &plan(), prepared, wake);
            let fresh = 1 + usize::from(written);
            assert_eq!(
                reads(&source.grants),
                fresh,
                "written {written}, prepared {prepared}"
            );
            // The watch the boot took or made is its host's: a launch write wakes it
            while wakes.try_recv().is_ok() {}
            launch.store_written();
            wakes.recv_timeout(HANG).unwrap();
            let (wake, _wakes) = channel();
            let _later = boot(source.clone(), &plan(), false, wake);
            assert_eq!(reads(&source.grants), fresh + 1, "a later boot reads");
        }
    }
}

#[test]
fn a_boot_reads_for_itself_after_an_incomplete_failed_foreign_or_unmade_read() {
    fn incomplete(grants: &str, app: &str, fresh: bool) -> crate::store::Endowed {
        crate::store::Endowed {
            complete: false,
            ..memory_endow(grants, app, fresh)
        }
    }
    fn panics(_: &str, _: &str, _: bool) -> crate::store::Endowed {
        panic!("the store read failed")
    }
    let launch = LaunchPreloads::default();
    launch.read_store("storage.kv early.locked", "", incomplete);
    assert!(launch.take_store("storage.kv early.locked", "").is_none());

    let launch = LaunchPreloads::default();
    let reader = std::thread::spawn({
        let launch = launch.clone();
        move || launch.read_store("storage.kv early.panics", "", panics)
    });
    assert!(reader.join().is_err());
    assert!(launch.take_store("storage.kv early.panics", "").is_none());

    for (grants, app) in [
        ("storage.kv early.new", "app"),
        ("storage.kv early.old", "other"),
    ] {
        let launch = LaunchPreloads::default();
        launch.read_store("storage.kv early.old", "app", memory_endow);
        assert!(launch.take_store(grants, app).is_none());
    }

    let launch = LaunchPreloads::default();
    assert!(launch.take_store("storage.kv early.late", "").is_none());
    launch.read_store("storage.kv early.late", "", memory_endow);
    assert_eq!(
        reads("storage.kv early.late"),
        0,
        "a read after a boot asked"
    );
}

#[test]
fn a_boot_waits_for_the_read_in_progress_and_reads_itself_if_it_panics() {
    /// Whether the read waits at the gate, and whether the test opened it.
    static GATE: (Mutex<(bool, bool)>, Condvar) = (Mutex::new((false, false)), Condvar::new());
    fn gated(grants: &str, app: &str, fresh: bool) -> crate::store::Endowed {
        let (state, changed) = &GATE;
        let mut state = state.lock().unwrap();
        state.0 = true;
        changed.notify_all();
        while !state.1 {
            state = changed.wait_timeout(state, HANG).unwrap().0;
        }
        drop(state);
        if grants.ends_with("panics") {
            panic!("the store read failed");
        }
        memory_endow(grants, app, fresh)
    }
    for (grants, taken) in [
        ("storage.kv early.gated", true),
        ("storage.kv early.panics", false),
    ] {
        *GATE.0.lock().unwrap() = (false, false);
        let launch = LaunchPreloads::default();
        let reader = std::thread::spawn({
            let launch = launch.clone();
            move || launch.read_store(grants, "", gated)
        });
        drop(
            GATE.1
                .wait_timeout_while(GATE.0.lock().unwrap(), HANG, |s| !s.0)
                .unwrap(),
        );
        let (send, taken_by_boot) = channel();
        let boot = std::thread::spawn({
            let launch = launch.clone();
            move || send.send(launch.take_store(grants, "").is_some()).unwrap()
        });
        assert!(
            taken_by_boot
                .recv_timeout(Duration::from_millis(50))
                .is_err(),
            "the boot waits for the read"
        );
        GATE.0.lock().unwrap().1 = true;
        GATE.1.notify_all();
        assert_eq!(taken_by_boot.recv_timeout(HANG).unwrap(), taken, "{grants}");
        let _ = reader.join();
        boot.join().unwrap();
    }
}

/// A write another process announced on the app group's widget counter after
/// the read leaves the boot to read. A child, so the group's environment stays
/// off this process.
#[test]
fn a_write_announced_on_the_widget_counter_after_the_read_leaves_the_boot_to_read() {
    const CHILD: &str = "EXACT_APPLE_EARLY_STORE_GROUP_TEST";
    const APP: &str = "com.example.early";
    if std::env::var_os(CHILD).is_none() {
        let root = crate::TempDir(
            std::env::temp_dir().join(format!("exact-early-group-{}", std::process::id())),
        );
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "launch_preloads::tests::store::a_write_announced_on_the_widget_counter_after_the_read_leaves_the_boot_to_read",
            ])
            .env(CHILD, "1")
            .env("EXACT_APP_GROUP_APP", APP)
            .env("EXACT_APP_GROUP_ROOT", &*root)
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&root);
        let out = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && out.contains("1 passed"),
            "{out}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let counter = std::path::PathBuf::from(std::env::var_os("EXACT_APP_GROUP_ROOT").unwrap())
        .join("widget-store-generation");
    for announced in [false, true] {
        std::fs::write(&counter, "1").unwrap();
        let launch = LaunchPreloads::default();
        launch.read_store("storage.kv early.group", APP, memory_endow);
        if announced {
            std::fs::write(&counter, "2").unwrap();
        }
        let taken = launch.take_store("storage.kv early.group", APP).is_some();
        assert_eq!(taken, !announced, "announced {announced}");
    }
}
