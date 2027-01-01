//! Builds standalone release iOS apps (`dev.exact.appcode`) from `app-library/phone-check-swift` —
//! both for the iOS Simulator (`target/phone-check/ios/PhoneCheckSwift.app`) and unsigned for
//! physical iPhones (`--sdk device --unsigned --release`,
//! `target/phone-check/ios-device/PhoneCheckSwift.app`) — with direct functions
//! (`Table`/record/`Void`/`String`/`DirectError`) called from `app.ts`, a SwiftPM package
//! (resources + C++), Apple system frameworks (`CryptoKit`, `Accelerate`, `UIKit`), concurrent
//! HTTP, 4,096-row tables, Step 5a services (`timers`, `life`, `secrets` + hardware keys, `files`
//! + `blocking` + `watch`, `background`), Step 5b networking (`http_stream`, `http_upload`,
//! `http_transfer`, `websocket`, `tcp_udp`), and Step 5c services (`packages`, `platform`,
//! `streams`, `refresh`). Verifies all 20 `PHONE <check> OK:` lines on a freshly created and
//! deleted iOS Simulator.

#![cfg(target_os = "macos")]

#[allow(dead_code)]
#[path = "support/automation.rs"]
mod automation;

use exact_apple_tool::build;
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("canonical repo root")
}

fn copy_bundle(src: &Path, dst: &Path) {
    if dst.exists() {
        fs::remove_dir_all(dst).expect("remove previous bundle");
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).expect("create parent dir");
    }
    let status = Command::new("/usr/bin/ditto")
        .arg(src)
        .arg(dst)
        .status()
        .expect("run ditto");
    assert!(
        status.success(),
        "ditto {} -> {} failed",
        src.display(),
        dst.display()
    );
}

#[test]
#[ignore = "builds standalone release Swift iOS Simulator + unsigned Device apps (dev.exact.appcode) in target/phone-check/ and verifies all 20 checks on a fresh Simulator"]
fn swift_standalone_release_phone_check_on_ios_simulator() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("phone-check-swift");
    copy_bundle(&repo_root().join("app-library/phone-check-swift"), &app);

    std::env::set_var("EXACT_PHONE_CHECK_SWIFT_KEY", "swift-env-key-ok");
    let sim_product = build::build_simulator_app("phone-check-swift", &app.join("app.contract"))
        .expect("build standalone release iOS Simulator app for Swift");
    let dev_product = build::build_path(
        build::Options {
            simulator: false,
            development: false,
            reference: false,
        },
        "phone-check-swift-device",
        &app.join("app.contract"),
        true,
    )
    .expect("build standalone unsigned release iOS device app for Swift");
    std::env::remove_var("EXACT_PHONE_CHECK_SWIFT_KEY");

    let staging = std::env::var_os("EXACT_HOURLY_PRODUCTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo_root().join("target"))
        .join("phone-check");
    let dest_sim = staging.join("ios/PhoneCheckSwift.app");
    copy_bundle(&sim_product.bundle, &dest_sim);
    let plutil_sim = Command::new("/usr/bin/plutil")
        .args(["-lint", "-s"])
        .arg(dest_sim.join("Info.plist"))
        .status()
        .expect("run plutil -lint (simulator)");
    assert!(plutil_sim.success(), "Simulator Info.plist failed plutil");
    eprintln!(
        "staged release iOS Simulator bundle at {}",
        dest_sim.display()
    );

    let dest_dev = staging.join("ios-device/PhoneCheckSwift.app");
    copy_bundle(&dev_product.bundle, &dest_dev);
    if let Some(ent) = dev_product
        .bundle
        .parent()
        .map(|p| p.join("entitlements.plist"))
        .filter(|p| p.is_file())
    {
        fs::copy(&ent, staging.join("ios-device/entitlements.plist"))
            .expect("copy device entitlements.plist");
    }
    let plutil_dev = Command::new("/usr/bin/plutil")
        .args(["-lint", "-s"])
        .arg(dest_dev.join("Info.plist"))
        .status()
        .expect("run plutil -lint (device)");
    assert!(plutil_dev.success(), "Device Info.plist failed plutil");
    let exec_name = dev_product
        .executable
        .file_name()
        .expect("device executable filename");
    let otool = Command::new("xcrun")
        .args(["otool", "-l"])
        .arg(dest_dev.join(exec_name))
        .output()
        .expect("otool -l device binary");
    let otool_text = String::from_utf8_lossy(&otool.stdout);
    assert!(
        otool.status.success()
            && (otool_text.contains("platform 2") || otool_text.contains("platform IOS")),
        "expected iOS device platform (2/IOS) in {}:\n{otool_text}",
        dest_dev.display()
    );
    eprintln!(
        "staged unsigned release iOS Device bundle at {} ({} bytes)",
        dest_dev.display(),
        dev_product.executable_bytes
    );

    let expected_checks = [
        "tables",
        "concurrent",
        "direct",
        "package",
        "framework",
        "timers",
        "life",
        "secret",
        "enclave",
        "files",
        "background",
        "http_stream",
        "http_upload",
        "http_transfer",
        "websocket",
        "tcp_udp",
        "packages",
        "platform",
        "streams",
        "refresh",
    ];
    let results = automation::with_simulator("swift-phone-check", |device| {
        let mut results: BTreeMap<String, String> = BTreeMap::new();
        let install = Command::new("xcrun")
            .args(["simctl", "install", &device.id, dest_sim.to_str().unwrap()])
            .output()
            .expect("simctl install");
        assert!(
            install.status.success(),
            "simctl install failed:\n{}",
            String::from_utf8_lossy(&install.stderr)
        );

        let mut child = Command::new("xcrun")
            .args([
                "simctl",
                "launch",
                "--console-pty",
                &device.id,
                "dev.exact.appcode",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("simctl launch dev.exact.appcode");

        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let (tx, rx) = mpsc::channel::<String>();
        let tx2 = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
        });
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let _ = tx2.send(line);
            }
        });

        let deadline = Instant::now() + Duration::from_secs(120);
        let mut all_lines = Vec::new();
        let mut done = false;
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(line) => {
                    if let Some(pos) = line.find("PHONE ") {
                        let clean = line[pos..].trim().to_owned();
                        println!("{clean}");
                        let parts: Vec<&str> = clean.split_whitespace().collect();
                        if parts.len() >= 3 {
                            if parts[1] == "ALL_DONE" {
                                done = true;
                                break;
                            }
                            results.insert(parts[1].to_owned(), clean.clone());
                        }
                    }
                    all_lines.push(line);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        let _ = Command::new("xcrun")
            .args(["simctl", "terminate", &device.id, "dev.exact.appcode"])
            .status();
        let _ = child.kill();
        let _ = child.wait();

        assert!(
            done,
            "did not observe PHONE ALL_DONE on Simulator; captured:\n{}",
            all_lines.join("\n")
        );
        results
    });

    for check in expected_checks {
        let line = results
            .get(check)
            .unwrap_or_else(|| panic!("missing PHONE {check} line; got: {results:?}"));
        assert!(
            line.starts_with(&format!("PHONE {check} OK:")),
            "check {check} failed on iOS Simulator: {line}"
        );
    }
}
