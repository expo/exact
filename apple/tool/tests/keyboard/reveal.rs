//! A list kept at its end travels with the field while the keyboard of a simulator opens.
use super::sim_target;
use exact_apple_tool::{
    build::{self, Options},
    root, sdk_tool,
    simulator::Simulator,
    strings,
};
use serde_json::Value;
use std::{fs, process::Command};

/// The largest distance between the list's end and the field in a step, less the one at rest.
fn drift(rows: &[Value], step: u64) -> f64 {
    let gaps = rows.iter().filter(|row| row["step"] == step);
    let gaps: Vec<f64> = gaps.map(|row| row["gap"].as_f64().unwrap()).collect();
    assert!(gaps.len() > 2, "step {step} was not sampled: {gaps:?}");
    let rest = rows.last().unwrap()["gap"].as_f64().unwrap();
    gaps.iter()
        .map(|gap| (gap - rest).abs())
        .fold(0.0, f64::max)
}

#[test]
#[ignore = "opens the keyboard of a dedicated iOS simulator"]
fn a_list_kept_at_its_end_travels_with_the_keyboard() {
    let source = root().join("apple/tool/tests/keyboard/reveal.contract");
    let options = Options {
        simulator: true,
        development: false,
        reference: false,
    };
    let product = build::build_app_from(options, "keyboard-reveal", &source).unwrap();
    let sdk = strings(&["--sdk", "iphonesimulator", "--show-sdk-path"]);
    let sdk = sdk_tool("xcrun", &sdk).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let probe = dir.path().join("reveal.dylib");
    let out = Command::new("xcrun")
        .args(["clang", "-dynamiclib", "-fobjc-arc", "-fmodules"])
        .args(["-isysroot", &sdk, "-target", &sim_target()])
        .arg(root().join("apple/tool/tests/keyboard/Reveal.m"))
        .arg("-o")
        .arg(&probe)
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{error}");

    let mut sim = Simulator::fresh_named("keyboard-reveal").expect("owned simulator");
    sim.install(&product).unwrap();
    let documents = sim.documents(&product).unwrap();
    let mut run = |fault: &str| {
        let report = documents.join("reveal.json");
        if report.exists() {
            fs::remove_file(&report).unwrap();
        }
        let out = Command::new("xcrun")
            .args(["simctl", "launch", "--terminate-running-process", &sim.id])
            .args([product.identifier.as_str(), fault])
            .env("SIMCTL_CHILD_DYLD_INSERT_LIBRARIES", &probe)
            .output()
            .unwrap();
        let answer = String::from_utf8_lossy(&out.stdout);
        let pid = answer.trim().rsplit(' ').next().unwrap().parse();
        let pid = pid.unwrap_or_else(|_| panic!("{answer}{out:?}"));
        sim.adopt(pid);
        let rows = sim.tree_in(&documents, "reveal.json", pid).unwrap();
        rows.as_array().unwrap().clone()
    };
    let rows = run("--clean");
    for (step, motion) in [
        (1, "opening"),
        (2, "closing"),
        (3, "opening again"),
        (4, "closing before it was open"),
    ] {
        let drift = drift(&rows, step);
        eprintln!("{motion}: {drift:.1} points");
        assert!(drift < 40.0, "{motion}: the list was {drift} points off");
    }
    // A mask of the list's new size would cut the rows that still leave.
    assert!(rows.iter().all(|row| row["masked"] == false));

    let jump = drift(&run("--drop"), 1);
    assert!(jump > 100.0, "a jump went unnoticed: {jump}");
    let cut = drift(&run("--hide"), 4);
    assert!(cut > 40.0, "an interrupted jump went unnoticed: {cut}");
    eprintln!("seeded faults: {jump:.1} and {cut:.1} points");
    sim.delete().unwrap();
}
