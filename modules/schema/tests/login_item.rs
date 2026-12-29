#![cfg(target_os = "macos")]

use std::{fs, process::Command};

#[test]
fn login_item_reports_the_service_status_and_follows_activation() {
    let dir = tempfile::tempdir().unwrap();
    let provider = dir.path().join("LoginItem.swift");
    let binary = dir.path().join("probe");
    let source = include_str!("../../packages/login-item/swift/LoginItem.swift")
        .replace("import ExactAppModules", "")
        .replace("import ExactModules", "");
    fs::write(&provider, source).unwrap();
    assert!(Command::new("swiftc")
        .args(["-swift-version", "6"])
        .arg(provider)
        .arg("../packages/login-item/tests/Probe.swift")
        .arg("-o")
        .arg(&binary)
        .status()
        .unwrap()
        .success());
    assert!(Command::new(binary).status().unwrap().success());
}
