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

fn signing_bundle(unsigned: &Path, out: &Path) -> PathBuf {
    let bundle = out.join(unsigned.file_name().unwrap());
    resident::copy_dir(unsigned, &bundle, false).unwrap();
    bundle
}

#[test]
fn actor_signing_leaves_the_unsigned_bundle_reusable() {
    let build = tempfile::tempdir().unwrap();
    let unsigned = build.path().join("Actor.app");
    fs::create_dir(&unsigned).unwrap();
    fs::write(unsigned.join("Actor"), b"unsigned").unwrap();
    for _ in 0..2 {
        let out = tempfile::tempdir().unwrap();
        let bundle = signing_bundle(&unsigned, out.path());
        assert_eq!(fs::read(bundle.join("Actor")).unwrap(), b"unsigned");
        fs::File::create_new(bundle.join("embedded.mobileprovision")).unwrap();
        assert!(!unsigned.join("embedded.mobileprovision").exists());
    }
}

fn sign_phone(product: &Product, app: &Path, device: &str, out: &Path) -> PathBuf {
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
        "out": out, "unsigned": product.bundle,
        "identity": required("EXACT_SIGN_IDENTITY"),
        "profiles": [required("EXACT_PROVISIONING_PROFILE")],
        "device": device, "required": needs, "extensions": {}
    }));
    let bundle = signing_bundle(&product.bundle, out);
    assert_eq!(
        driver(json!({"bundle":bundle,"frameworks":[],"snapshot":snapshot})),
        true
    );
    bundle
}

fn run(bundle: &Path, identifier: &str, device: &str, simulator: bool) -> String {
    let mut install = Command::new("xcrun");
    let mut launch = Command::new("xcrun");
    if simulator {
        install.args(["simctl", "install", device]);
        launch.args(["simctl", "launch", "--console", device]);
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
    assert!(install.arg(bundle).status().unwrap().success());
    let log = tempfile::NamedTempFile::new().unwrap();
    let mut child = launch
        .arg(identifier)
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

fn readings(log: &str) -> Option<[f64; 5]> {
    let mut mark = None;
    let mut turns = Vec::new();
    let mut longest_pause = 0;
    let mut peak = 0;
    let mut resets = 0;
    for line in log.lines() {
        let parts = line.split_whitespace().collect::<Vec<_>>();
        match parts.as_slice() {
            ["exact-launch-mark", size, ms] if mark.is_none() => {
                mark = Some((size.parse::<u64>().ok()?, ms.parse().ok()?));
            }
            ["actor-ns", elapsed, pause] => {
                turns.push(elapsed.parse::<u64>().ok()?);
                longest_pause = longest_pause.max(pause.parse::<u64>().ok()?);
            }
            ["actor-footprint", epoch, bytes, high] => {
                let current = bytes.parse::<u64>().ok()?;
                let high = high.parse::<u64>().ok()?;
                if epoch.parse::<usize>().ok()? != resets
                    || turns.len() != 16 * resets + 1
                    || current == 0
                    || high < current.max(peak)
                {
                    return None;
                }
                peak = high;
                eprintln!("After {resets} resets: {current} bytes");
                resets += 1;
            }
            ["exact-launch-mark" | "actor-ns" | "actor-footprint", ..] => return None,
            _ => {}
        }
    }
    if (resets, turns.len()) != (5, 65) {
        return None;
    }
    let (size, frame) = mark?;
    turns.sort_unstable();
    let p95 = turns[(turns.len() * 95).div_ceil(100) - 1];
    Some([
        size as f64,
        frame,
        p95 as f64 / 1e6,
        longest_pause as f64 / 1e6,
        peak as f64,
    ])
}

#[test]
fn actor_readings_require_one_complete_run() {
    let mark = "exact-launch-mark 4096 100.5\n";
    let mut log = format!("  Device connected  \r\n  {mark}");
    for i in 0..65 {
        let n = 65 - i;
        log.push_str(&format!("actor-ns {n}000000 {n}00000\n"));
        if i % 16 == 0 {
            let epoch = i / 16;
            log.push_str(&format!("actor-footprint {epoch} 100 20{epoch}\n"));
        }
    }
    assert_eq!(readings(&log), Some([4096., 100.5, 62., 6.5, 204.]));
    for (from, to) in [
        (mark, ""),
        ("actor-ns 65000000 6500000", ""),
        ("actor-footprint 2", "actor-footprint 3"),
        ("100 202", "100 200"),
        ("100 202", "205 202"),
        ("actor-footprint 4 100 204", "actor-footprint 4"),
    ] {
        assert!(readings(&log.replace(from, to)).is_none(), "{from} -> {to}");
    }
    let early = log.replace("actor-footprint 0 100 200\n", "");
    assert!(readings(&format!("actor-footprint 0 100 200\n{early}")).is_none());
    for extra in [
        mark,
        "exact-launch-mark 4096",
        "actor-ns 1",
        "actor-footprint",
    ] {
        assert!(readings(&format!("{log}{extra}")).is_none(), "{extra}");
    }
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
    let stage;
    let bundle = if simulator {
        product.bundle
    } else {
        stage = tempfile::tempdir().unwrap();
        sign_phone(&product, &app, &device, stage.path())
    };
    let log = run(&bundle, &product.identifier, &device, simulator);
    let sample = readings(&log).unwrap_or_else(|| panic!("Incomplete actor run\n{log}"));
    assert!(passed(sample));
}
