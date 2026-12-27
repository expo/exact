#![cfg(target_os = "macos")]

use exact_apple_tool::{root, sdk_tool, simulator::Simulator, strings};
use std::process::Command;

#[test]
#[ignore = "uses UIKit in the iOS simulator"]
fn a_sheet_attaches_siblings_together_until_their_order_changes() {
    let sdk = sdk_tool(
        "xcrun",
        &strings(&["--sdk", "iphonesimulator", "--show-sdk-path"]),
    )
    .unwrap();
    let target = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("sheet-rows");
    let output = Command::new("xcrun")
        .args(["swiftc", "-parse-as-library", "-sdk", &sdk, "-target"])
        .arg(format!("{target}-apple-ios16.0-simulator"))
        .arg(root().join("apple/page/SheetRows.swift"))
        .arg(root().join("apple/tool/tests/navigation/SheetRowChecks.swift"))
        .arg("-o")
        .arg(&bin)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let sim = Simulator::named("sheet-rows").unwrap();
    let output = sim.run_probe(&bin).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
