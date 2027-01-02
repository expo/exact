//! Fatal signals of an app that the Swift host launched, in a process of its own.

use super::*;
use std::ffi::{c_char, c_int, c_void, CString};
use std::os::unix::process::ExitStatusExt;
use std::process::Command;

// The Swift host finds this function in the test program.
#[used]
static LINKED: unsafe extern "C" fn(*const c_void) =
    exact_apple_delivery::exact_delivery_catch_crashes;

/// Names the library to launch the app with and how the app ends.
const APP: &str = "EXACT_CRASHING_APP";

const APP_SOURCE: &str = r#"
// A crash reporter of the app, there before the host: it reports and lets the signal end the app.
func installReporter() {
  var action = sigaction()
  action.sa_flags = SA_SIGINFO
  action.__sigaction_u.__sa_sigaction = { signal, info, _ in
    let known = signal == SIGABRT || Int(bitPattern: info!.pointee.si_addr) == 64
    let text: StaticString = known ? "reported\n" : "fault lost\n"
    write(1, text.utf8Start, text.utf8CodeUnitCount)
    Darwin.signal(signal, SIG_DFL)
  }
  sigaction(SIGSEGV, &action, nil)
  sigaction(SIGABRT, &action, nil)
}

func overflow(_ depth: Int) -> Int { overflow(depth + 1) + depth }

// The threads of the test program have a signal stack. Like the main thread of an app, a new
// one has none.
@_cdecl("exact_crashing_app")
public func crashingApp(_ end: Int32) {
  Thread {
    if end >= 6 { installReporter() }
    guard let host = DeliveryHost.launchBundled() else { _exit(1) }
    // Reading the host after the report waits until the first pixel is on record.
    host.notifyFirstPixelAndScheduleHealth()
    print("release \(host.runsStaged ? "update" : "embedded")")
    fflush(stdout)
    switch end {
    case 1: abort()
    case 2: print(overflow(0))
    case 3: fatalError()
    case 4: raise(SIGTRAP)
    case 5:
      // A crash inside `malloc` leaves the heap locked.
      let heap = malloc_default_zone()!
      heap.pointee.introspect.pointee.force_lock(heap)
      abort()
    case 6: UnsafeMutablePointer<Int>(bitPattern: 64)!.pointee = 1
    case 7: abort()
    default: _exit(0)
    }
  }.start()
  sleep(60)
}
"#;

#[test]
fn an_update_that_crashes_after_its_first_pixel_twice_is_left() {
    if let Some(app) = std::env::var_os(APP) {
        let app = app.into_string().unwrap();
        let (end, library) = app.split_once(' ').unwrap();
        return unsafe { run_app(library, end.parse().unwrap()) };
    }
    let tmp = tempfile::tempdir().unwrap();
    let contents = tmp.path().join("Crash.app/Contents");
    let resources = contents.join("Resources");
    fs::create_dir_all(contents.join("MacOS")).unwrap();
    fs::create_dir_all(&resources).unwrap();
    fs::write(contents.join("Info.plist"), INFO).unwrap();
    let program = contents.join("MacOS/Crash");
    fs::copy(std::env::current_exe().unwrap(), &program).unwrap();

    let keys = Keys::generate();
    let base = current_unix_secs() - 120;
    let config = make_config(tmp.path(), &resources, &keys, base, b"embedded");
    let config: HostConfig = serde_json::from_slice(&config).unwrap();
    let bootstrap = DeliveryBootstrap {
        domain: config.bootstrap.domain,
        channel: config.bootstrap.channel,
        origin: "http://127.0.0.1:9/updates".into(),
        root_version: 1,
        root_text: config.bootstrap.root_text,
        targets_seq_floor: 0,
        time_floor: base,
        target: TARGET.into(),
        runtime_abi: 1,
        plan_format: 1,
        schema_version: 1,
        grants: BTreeSet::new(),
        linked_capabilities: BTreeSet::new(),
        min_schema_version: Some(1),
        embedded_bundle_id: Some("crash".into()),
    };
    let bootstrap = serde_json::to_vec(&bootstrap).unwrap();
    let assets = serde_json::to_vec(&config.embedded_assets).unwrap();
    fs::write(resources.join("delivery.json"), &bootstrap).unwrap();
    fs::write(resources.join("delivery-assets.json"), &assets).unwrap();
    let update = build_signed_bundle(&keys, 2, base + 100, b"update");
    let update = serde_json::to_vec(&update).unwrap();
    let library = build_library(tmp.path());
    let resources = resources.to_str().unwrap();
    for [first, second, third] in [[1, 2, 0], [3, 4, 5], [6, 7, 0]] {
        let home = tmp.path().join(format!("home-{first}"));
        let store = home.join("Library/Application Support/app.exact.crash/ExactDelivery");
        fs::create_dir_all(&store).unwrap();
        let store = store.to_str().unwrap();
        unsafe {
            let h = exact_delivery_open_bootstrap(
                bootstrap.as_ptr(),
                bootstrap.len(),
                store.as_ptr(),
                store.len(),
                resources.as_ptr(),
                resources.len(),
                assets.as_ptr(),
                assets.len(),
                0,
            );
            assert!(
                exact_delivery_apply_update(h, update.as_ptr(), update.len(), base + 101),
                "{}",
                last_error_string(h)
            );
            exact_delivery_close(h);
        }
        // The third launch runs the release before the update.
        for (end, release) in [(first, "update"), (second, "update"), (third, "embedded")] {
            let out = Command::new(&program)
                .args([
                    "crash::an_update_that_crashes_after_its_first_pixel_twice_is_left",
                    "--exact",
                    "--nocapture",
                ])
                .env(APP, format!("{end} {library}"))
                .env("CFFIXED_USER_HOME", &home)
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
            let signal = match end {
                0 => None,
                1 | 5 | 7 => Some(libc::SIGABRT),
                2 => Some(libc::SIGBUS),
                6 => Some(libc::SIGSEGV),
                _ => Some(libc::SIGTRAP),
            };
            assert_eq!(out.status.signal(), signal, "end {end}: {text}");
            assert!(text.contains(&format!("release {release}")), "{text}");
            // The action that was there before the host gets the same fault, once.
            let reports = text.matches("reported\n").count();
            assert_eq!(reports, usize::from(end >= 6), "end {end}: {text}");
        }
    }
}

const INFO: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>app.exact.crash</string>
<key>CFBundleExecutable</key><string>Crash</string>
<key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>
"#;

fn build_library(dir: &Path) -> String {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = dir.join("App.swift");
    fs::write(&source, format!("import Foundation\n{APP_SOURCE}")).unwrap();
    let library = dir.join("app.dylib").display().to_string();
    let out = Command::new("xcrun")
        .args(["swiftc", "-emit-library", "-parse-as-library"])
        .args(["-module-name", "CrashingApp", "-o", &library])
        .args(["-Xlinker", "-undefined", "-Xlinker", "dynamic_lookup"])
        .arg("-import-objc-header")
        .arg(manifest.join("include/exact_delivery.h"))
        .arg("-module-cache-path")
        .arg(manifest.join("../../target/swift-cache"))
        .arg(manifest.join("swift/DeliveryHost.swift"))
        .arg(&source)
        .output()
        .expect("xcrun swiftc runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    library
}

unsafe fn run_app(library: &str, end: c_int) {
    extern "C" {
        fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    let library = CString::new(library).unwrap();
    let handle = dlopen(library.as_ptr(), 2);
    assert!(!handle.is_null(), "the app's library loads");
    let run = dlsym(handle, c"exact_crashing_app".as_ptr());
    assert!(!run.is_null(), "the app's library has its entry point");
    std::mem::transmute::<*mut c_void, extern "C" fn(c_int)>(run)(end);
}
