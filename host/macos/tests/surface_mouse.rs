//! What the view of a drawn canvas passes on from the mouse and the trackpad (LLP 1009).
#![cfg(target_os = "macos")]
use std::{fs, process::Command};

#[test]
fn a_surface_hears_the_mouse_the_wheel_and_a_pinch() {
    let source = include_str!("../../../apple/surface/swift/MouseInput.swift");
    let variants = [
        ("SurfaceView", "", ""),
        ("MiddleForRight", "button == 1 ? 2", "button == 1 ? 1"),
        ("SecondButton", "guard !pressed else { return }", ""),
        (
            "LostRelease",
            "guard !pressed else",
            "guard input.button == nil else",
        ),
        (
            "AnyRelease",
            "guard input.button == event.buttonNumber",
            "guard input.button != nil",
        ),
        (
            "HoverOutside",
            "!pressed, bounds.contains(at(event))",
            "!pressed",
        ),
        (
            "EveryScroll",
            "input.scrolls = !leaves(delta)",
            "input.scrolls = true",
        ),
        (
            "MomentumAlone",
            "if steps || event.phase == .began",
            "if steps || momentum || event.phase == .began",
        ),
        (
            "StepsWithPhase",
            "let phase = steps ? 255 :",
            "let phase = steps ? 1 :",
        ),
        (
            "Growth",
            "Float(1 + event.magnification)",
            "Float(event.magnification)",
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    let mut compiler = Command::new("xcrun");
    compiler.args(["swiftc", "-swift-version", "5"]);
    let mut add = |name: &str, text: &str| {
        let path = dir.path().join(format!("{name}.swift"));
        fs::write(&path, text).unwrap();
        compiler.arg(path);
    };
    let mut names = String::new();
    for (name, from, to) in variants {
        assert!(source.contains(from), "{from}");
        let seeded = source
            .replacen(from, to, 1)
            .replace("NSEvent.pressedMouseButtons", "buttonsDown")
            .replace("SurfaceView", name)
            .replace("SurfaceInput", &format!("{name}Input"));
        add(
            name,
            &format!("{seeded}\nfinal class {name}: Recorder {{ let input = {name}Input() }}\n"),
        );
        names += &format!("{name}(), ");
    }
    add("WheelDelta", include_str!("../swift/WheelDelta.swift"));
    let views = format!("let views: [Recorder] = [{names}]\n");
    add("main", &(views + include_str!("SurfaceMouse.swift")));
    let binary = dir.path().join("mouse");
    assert!(compiler.arg("-o").arg(&binary).status().unwrap().success());
    assert!(Command::new(binary).status().unwrap().success());
}
