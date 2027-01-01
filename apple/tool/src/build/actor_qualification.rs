//! LLP 1209.001 D1. Only this test links the display reader and times a full
//! collection after each actor turn. Use a development profile for dev.exact.actor.
//!
//! EXACT_PHONE="$udid" EXACT_SIGN_IDENTITY="$fingerprint" EXACT_PROVISIONING_PROFILE="$profile" \
//!   cargo test -p exact-apple-tool --lib qualify_ios_actor -- --ignored --nocapture
//!
//! For a rehearsal, set EXACT_SIMULATOR to a booted simulator UDID instead.
use super::*;
use crate::sign;
use exact_apple_stamp::{plist::Entitlements, SdkTarget};
use serde_json::json;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn required(key: &str) -> String {
    std::env::var(key)
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| panic!("Set {key}"))
}

fn sign_phone(product: &Product, app: &Path, device: &str) {
    let out = tempfile::tempdir().unwrap();
    let manifest = contract::Manifest::read(app).unwrap();
    let needs = Entitlements::new(
        &manifest,
        &product.identifier,
        SdkTarget::Device,
        true,
        false,
        false,
    );
    let driver = |input| sign::run_driver(sign::development_driver(), input).unwrap();
    let snapshot = driver(json!({
        "out": out.path(), "unsigned": product.bundle,
        "identity": required("EXACT_SIGN_IDENTITY"),
        "profiles": [required("EXACT_PROVISIONING_PROFILE")],
        "device": device, "required": needs, "extensions": {}
    }));
    assert_eq!(
        driver(json!({"bundle":product.bundle,"frameworks":[],"snapshot":snapshot})),
        true
    );
}

fn run(product: &Product, device: &str, simulator: bool) -> String {
    let mut install = Command::new("xcrun");
    let mut launch = Command::new("xcrun");
    if simulator {
        install.args(["simctl", "install", device]);
        launch.args(["simctl", "launch", "--console-pty", device]);
    } else {
        install.args(["devicectl", "device", "install", "app", "--device", device]);
        launch.args([
            "devicectl",
            "device",
            "process",
            "launch",
            "--device",
            device,
            "--terminate-existing",
            "--console",
        ]);
    }
    assert!(install.arg(&product.bundle).status().unwrap().success());
    let log = tempfile::NamedTempFile::new().unwrap();
    let mut child = launch
        .arg(&product.identifier)
        .stdin(Stdio::null())
        .stdout(log.as_file().try_clone().unwrap())
        .stderr(log.as_file().try_clone().unwrap())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(120);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("No final actor reading before the console timeout");
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let text = fs::read_to_string(log.path()).unwrap();
    assert!(status.success(), "{text}");
    text
}

fn readings(log: &str) -> [f64; 5] {
    let mut mark = None;
    let mut turns = Vec::new();
    let mut pauses = Vec::new();
    let mut peak = 0;
    let mut resets = 0;
    for line in log.lines() {
        let parts = line.split_whitespace().collect::<Vec<_>>();
        match parts.as_slice() {
            ["exact-launch-mark", size, ms] => {
                assert!(mark
                    .replace((size.parse().unwrap(), ms.parse().unwrap()))
                    .is_none());
            }
            ["actor-ns", elapsed, pause] => {
                turns.push(elapsed.parse::<u64>().unwrap());
                pauses.push(pause.parse::<u64>().unwrap());
            }
            ["actor-footprint", epoch, bytes, high] => {
                assert_eq!(epoch.parse::<u32>().unwrap(), resets);
                let current = bytes.parse::<u64>().unwrap();
                let high = high.parse::<u64>().unwrap();
                assert!(current > 0 && high >= current && high >= peak);
                peak = high;
                eprintln!("After {resets} resets: {current} bytes");
                resets += 1;
            }
            _ => {}
        }
    }
    assert_eq!((resets, turns.len()), (5, 65), "{log}");
    let (size, frame) = mark.expect("missing first display-link reading");
    turns.sort_unstable();
    let p95 = turns[(turns.len() * 95).div_ceil(100) - 1];
    [
        size,
        frame,
        p95 as f64 / 1e6,
        *pauses.iter().max().unwrap() as f64 / 1e6,
        peak as f64,
    ]
}

fn passed(sample: [f64; 5]) -> bool {
    // The same list used 13,672,816 bytes in development and 6,728,704 on
    // release macOS. Round the larger of development and twice macOS up to MiB.
    // Allow 4x the development simulator launch (506 ms), 16x the worker
    // readings (91 and 146 µs) and 2x the footprint (17,746,176 bytes),
    // rounded up to 250 ms, 1 ms and 4 MiB respectively for the oldest phone.
    let limits = [
        ("stripped bytes", 14_680_064.0),
        ("first frame proxy ms", 2250.0),
        ("turn p95 ms", 2.0),
        ("major GC max ms", 3.0),
        ("peak footprint bytes", 37_748_736.0),
    ];
    let mut good = true;
    for ((name, limit), value) in limits.into_iter().zip(sample) {
        let ok = value > 0.0 && value <= limit;
        eprintln!(
            "{name}: {value:.3} / {limit:.3} {}",
            if ok { "PASS" } else { "FAIL" }
        );
        good &= ok;
    }
    good
}

#[test]
fn actor_limits_reject_missing_or_excessive_values() {
    let valid = [1024., 100., 1., 1., 1024.];
    assert!(passed(valid));
    for i in 0..5 {
        for value in [0., f64::MAX] {
            let mut bad = valid;
            bad[i] = value;
            assert!(!passed(bad));
        }
    }
}

#[test]
#[ignore = "installs and runs the actor reading on the named iOS device"]
fn qualify_ios_actor() {
    let simulator = std::env::var_os("EXACT_SIMULATOR").is_some();
    assert_ne!(
        simulator,
        std::env::var_os("EXACT_PHONE").is_some(),
        "Set exactly one of EXACT_PHONE and EXACT_SIMULATOR"
    );
    let device = required(if simulator {
        "EXACT_SIMULATOR"
    } else {
        "EXACT_PHONE"
    });
    if simulator {
        eprintln!("Simulator rehearsal only");
    }
    let app = root().join("apple/tool/tests/actor");
    let options = if simulator && std::env::var_os("EXACT_ACTOR_DEVELOPMENT").is_some() {
        Options::development(true)
    } else {
        Options::release(simulator)
    };
    let product = options
        .link_standalone(
            "actor-reading",
            &app.join("app.contract"),
            BuildAction::ActorProbe,
        )
        .unwrap();
    eprintln!(
        "{} ({} bytes)",
        product.bundle.display(),
        product.executable_bytes
    );
    if !simulator {
        sign_phone(&product, &app, &device);
    }
    let log = run(&product, &device, simulator);
    assert!(passed(readings(&log)));
}
