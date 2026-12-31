use super::{manifest, own_simulator, swiftc, APP};
use std::{fs, path::Path, process::Command};

#[test]
#[ignore = "runs the call receiver and the account scene on a simulator"]
fn account_calls_wake_prewarm_and_follow_the_mounted_reader() {
    let dir = tempfile::tempdir().unwrap();
    let calls = manifest().join("../../modules/packages/calls");
    let read = |name: &str| fs::read_to_string(calls.join(name)).unwrap();
    let receiver = read("tests/Receiver.swift");
    let mut swift =
        APP.to_owned() + &read("tests/Doubles.swift") + receiver.split_once("@main").unwrap().0;
    for source in [
        read("swift/Calls.swift"),
        fs::read_to_string(manifest().join("../intents/AccountCallSession.swift")).unwrap(),
    ] {
        for line in source
            .lines()
            .filter(|s| !s.starts_with("import ") && !s.starts_with("let exact_app_modules_"))
        {
            swift.push_str(line);
            swift.push('\n');
        }
    }
    let links = dir.path().join("Links.swift");
    fs::write(&links, swift).unwrap();
    let program = dir.path().join("AccountCalls");
    swiftc(
        dir.path(),
        &[
            "--sdk",
            "iphonesimulator",
            "swiftc",
            "-parse-as-library",
            "-target",
            "arm64-apple-ios16.0-simulator",
        ],
        &[
            links,
            manifest().join("swift/AccountOriginStartup.swift"),
            manifest().join("swift/AccountOriginHost.swift"),
            manifest().join("tests/scenes/Calls.swift"),
        ],
        &["-o", program.to_str().unwrap()],
    );
    let Some(sim) = own_simulator::create(Path::new("xcrun"), "iPhone 18 Pro") else {
        eprintln!("No iOS runtime. Only compiled the account calls scene.");
        return;
    };
    let run = Command::new("xcrun")
        .args(["simctl", "spawn", &sim.udid])
        .arg(program)
        .output()
        .unwrap();
    assert_eq!(
        run.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(String::from_utf8_lossy(&run.stdout).contains("Account calls passed"));
}
