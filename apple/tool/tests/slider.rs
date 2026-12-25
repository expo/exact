#![cfg(target_os = "macos")]

use exact_apple_tool::build::{build_app_core_from, Options};
use std::{fs, path::Path, process::Command};

#[test]
#[ignore = "links two release apps with the iOS Simulator SDK"]
fn only_the_range_product_links_a_slider() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("app.contract");
    fs::write(
        dir.path().join("app.json"),
        r#"{"app":{"id":"org.exact.level","name":"Level"}}"#,
    )
    .unwrap();
    for (name, control, selected) in [
        (
            "slider-range",
            r#"input type="range" min=2 max=9 step=2 bind=level aria-label="Level""#,
            true,
        ),
        (
            "slider-select",
            "select aria-label=\"Level\":\n      option \"Two\" value=\"2\"",
            false,
        ),
    ] {
        fs::write(
            &source,
            format!("component App:\n  state level = 4\n  view:\n    {control}\n"),
        )
        .unwrap();
        let product = build_app_core_from(
            Options {
                simulator: true,
                development: false,
                reference: false,
            },
            name,
            &source,
        )
        .unwrap();
        let symbols =
            fs::read_to_string(product.bundle.parent().unwrap().join("symbols.txt")).unwrap();
        for token in ["SceneSlider", "UISlider"] {
            assert_eq!(
                symbols.contains(token),
                selected,
                "{name} linked {token} unexpectedly or omitted it"
            );
        }
        assert_eq!(symbols.contains("SceneSelect"), !selected);
    }
}

#[test]
#[ignore = "runs the production UISlider on an iOS Simulator"]
fn slider_delivers_snapped_input_then_one_change() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    fs::write(path.join("Scene.h"), exact_scene::NATIVE_C_HEADER).unwrap();
    fs::write(path.join("Scene.swift"), exact_scene::NATIVE_SWIFT).unwrap();
    let slider = Path::new(env!("CARGO_MANIFEST_DIR")).join("../swift/Slider.swift");
    let borrowed = std::env::var("EXACT_TEST_BOOTED_SIMULATOR").ok();
    let sim = borrowed
        .is_none()
        .then(|| exact_apple_tool::simulator::Simulator::create().unwrap());
    let id = borrowed
        .as_deref()
        .unwrap_or_else(|| &sim.as_ref().unwrap().id);
    let source = fs::read_to_string(slider).unwrap();
    let seed = |from: &str, to: &str, code: i32| {
        assert!(source.contains(from));
        (source.replace(from, to), code)
    };
    let fill = "    if linksSliderNeutral(), #available(iOS 26, *) { slider.fill(form) }\n";
    let value = "    slider.value = form.value\n";
    for (swift, expected) in [
        (source.clone(), 0),
        seed("send(.controlchange)", "send(.controlinput)", 42),
        seed(&format!("{fill}{value}"), &format!("{value}{fill}"), 43),
        seed("slider.fill(form)", "", 43),
    ] {
        let slider = path.join("Slider.swift");
        fs::write(&slider, swift).unwrap();
        let probe = path.join("slider");
        let compile = Command::new("xcrun")
            .args([
                "--sdk",
                "iphonesimulator",
                "swiftc",
                "-parse-as-library",
                "-target",
                "arm64-apple-ios16.0-simulator",
                "-import-objc-header",
            ])
            .arg(path.join("Scene.h"))
            .arg(path.join("Scene.swift"))
            .arg(slider)
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/slider/Probe.swift"))
            .arg("-o")
            .arg(&probe)
            .output()
            .unwrap();
        assert!(
            compile.status.success(),
            "{}",
            String::from_utf8_lossy(&compile.stderr)
        );
        let result = Command::new("xcrun")
            .args(["simctl", "spawn", id])
            .arg(probe)
            .output()
            .unwrap();
        assert_eq!(
            result.status.code(),
            Some(expected),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
}
