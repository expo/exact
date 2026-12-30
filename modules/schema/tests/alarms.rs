#![cfg(target_os = "macos")]

use std::{fs, process::Command};

#[test]
fn alarms_follow_authorization_and_system_countdown_changes() {
    assert_eq!(probe(false), 0);
}

#[test]
fn seeded_stale_foreground_flag_allows_background_scheduling() {
    assert_eq!(probe(true), 1);
}

fn probe(seed: bool) -> i32 {
    let dir = tempfile::tempdir().unwrap();
    let provider = dir.path().join("Provider.swift");
    let binary = dir.path().join("probe");
    // The Mac double accepts a duration in place of the iOS button and presentation configuration.
    let source = include_str!("../src/local/install/alarms/Provider.swift");
    let start = source.find("let tint =").unwrap();
    let end = source.rfind("let id = UUID()").unwrap();
    let source = format!(
        "{}let configuration = duration\n{}",
        &source[..start],
        &source[end..]
    );
    let source = source
        .lines()
        .filter(|line| !line.starts_with("import "))
        .collect::<Vec<_>>()
        .join("\n");
    let source = if seed {
        source.replace(
            "UIApplication.shared.applicationState != .background",
            "true",
        )
    } else {
        source
    };
    fs::write(&provider, format!("import Foundation\n{source}")).unwrap();
    assert!(Command::new("swiftc")
        .args(["-swift-version", "6"])
        .arg(provider)
        .arg("tests/Alarms.swift")
        .arg("-o")
        .arg(&binary)
        .status()
        .unwrap()
        .success());
    Command::new(binary).status().unwrap().code().unwrap()
}
