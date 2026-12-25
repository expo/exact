//! The Apple sound player renders scheduled clips without a device (LLP 1096 D8).
#![cfg(target_os = "macos")]

use std::process::Command;

#[test]
fn scheduled_sounds_keep_time_pitch_and_silence() {
    let apple = exact_apple_tool::root().join("apple");
    let tmp = tempfile::tempdir().unwrap();
    let bin = tmp.path().join("render");
    let built = Command::new("xcrun")
        .args([
            "swiftc",
            "-swift-version",
            "5",
            "-parse-as-library",
            "-warnings-as-errors",
            "-target",
            "arm64-apple-macos15.0",
        ])
        .arg(apple.join("sound/SoundPlayer.swift"))
        .arg(apple.join("tool/tests/sound/Render.swift"))
        .arg("-o")
        .arg(&bin)
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{errors}");
    let run = Command::new(bin).arg(tmp.path()).output().unwrap();
    let errors = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{errors}");
}
