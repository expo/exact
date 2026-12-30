use std::{fs, path::Path, process::Command};

/// AppKit measures and lays out the switch without a window.
#[test]
fn a_mac_switch_warns_when_its_box_is_too_narrow() {
    let host = Path::new(env!("CARGO_MANIFEST_DIR"));
    let controls = include_str!("../../swift/FormControls.swift");
    let class = &controls[controls.find("final class SceneSwitchView").unwrap()..];
    let class = &class[..class.find("@MainActor protocol MacRangeControl").unwrap()];
    let check = "widthWarning.check(nodeId, allocated: bounds.width, native: size.width)";
    let dir = tempfile::tempdir().unwrap();
    // Returns the expected widths, the size of the state, the warnings and the executable.
    let run = |name: &str, development: bool, without: &str| {
        assert!(class.contains(without), "{name}");
        let file = dir.path().join(format!("{name}.swift"));
        let source = format!("import AppKit\n{}", class.replace(without, ""));
        fs::write(&file, source).unwrap();
        let binary = dir.path().join(name);
        let built = Command::new("xcrun")
            .args(["--sdk", "macosx", "swiftc", "-parse-as-library"])
            .args(["-swift-version", "5"])
            .args(if development {
                ["-Onone", "-DDEVELOPMENT"].as_slice()
            } else {
                &["-Osize"]
            })
            .arg(host.join("../../apple/controls/SwitchWidth.swift"))
            .arg(host.join("tests/select/SwitchWidthProbe.swift"))
            .arg(&file)
            .arg("-o")
            .arg(&binary)
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&built.stderr);
        assert!(built.status.success(), "{name}: {error}");
        let run = Command::new(&binary).output().unwrap();
        let error = String::from_utf8(run.stderr).unwrap();
        assert!(run.status.success(), "{name}: {error}");
        let output = String::from_utf8(run.stdout).unwrap();
        let (widths, state) = output.trim_end().split_once("\nstate ").unwrap();
        let executable = fs::read(&binary).unwrap();
        let text = b"Remove the explicit size";
        let has_text = executable.windows(text.len()).any(|part| part == text);
        (widths.to_owned(), state != "0", error, has_text)
    };

    let (widths, state, error, text) = run("development", true, "");
    // One for the first row, one for the row that recycles its switch.
    assert_eq!(error.matches(&widths).count(), 2, "{error}");
    assert_eq!(error.lines().count(), 2, "{error}");
    assert!(state && text);

    let (_, state, error, text) = run("release", false, "");
    assert_eq!((state, error.as_str(), text), (false, "", false));

    let (_, _, error, _) = run("unchecked", true, check);
    assert_eq!(error, "");
    let (_, _, error, _) = run("recycled", true, "needsLayout = true");
    assert_eq!(error.lines().count(), 1, "{error}");
}
