//! Several drawn canvases in one session, each with what is its own (LLP 1009).
#![cfg(target_os = "macos")]
use exact_macos::build::{emit_links, SelectedPlan};
use std::{fs, process::Command};

/// A function that the host's build writes.
fn hook<'a>(links: &'a str, name: &str) -> &'a str {
    let from = &links[links.find(&format!("@MainActor func {name}")).unwrap()..];
    &from[..from.find("\n}\n").unwrap() + 3]
}

#[test]
fn canvases_of_one_name_are_apart_and_a_fifth_is_refused() {
    let mut plan = SelectedPlan::default();
    (plan.worlds, plan.surfaces, plan.shaders) = (true, true, true);
    plan.surface_colours = true;
    let links = emit_links(&plan).1;
    let (_, members) = links
        .split_once("typealias SurfaceBase = MacWorldView")
        .unwrap();
    let (picture, _) = members.split_once("var takesSurfaceEvents").unwrap();
    let hooks = [
        "turnMacSurfaces",
        "drainMacWorldCommands",
        "forwardMacWorldKey",
    ];
    let world = include_str!("../swift/WorldView.swift");
    let between =
        |start: &str, end: &str| &world[world.find(start).unwrap()..world.find(end).unwrap()];
    let methods = [
        between(
            "  override var acceptsFirstResponder",
            "  override func makeBackingLayer",
        ),
        between(
            "  private func drawablePixels",
            "  private var windowVisible",
        ),
        between("  var pictureScale", "  override func viewDidHide"),
        between(
            "  private func wakeAfterDisplayChange",
            "  private func removeLifecycleObservers",
        ),
    ]
    .concat();
    let source = [
        include_str!("../../../apple/surface/swift/SurfaceView.swift"),
        include_str!("../../../apple/surface/swift/MouseReader.swift"),
        &hooks.map(|name| hook(&links, name)).concat(),
        include_str!("SurfacePanes.swift"),
        "extension SessionView {",
        picture,
        "}",
    ]
    .join("\n")
    .replace("  // World view methods", &methods)
    .replace("NSAccessibility.post(", "note(");
    // Each is the source with one fault, under names of its own.
    let variants = [
        ("Whole", "", ""),
        (
            "LightOnly",
            "let dark = macViewIsDark(view)",
            "let dark = false",
        ),
        (
            "NoAccent",
            "case .rgba: return UInt64(dark ? scope.dark : scope.light)",
            "case .rgba: return .max",
        ),
        (
            "Once",
            "reader.rows = rows",
            "if reader.text != nil { return }\n    reader.rows = rows",
        ),
        (
            "ArgumentsOfTheFirst",
            "surface_args(session, node,",
            "surface_args(session, 1,",
        ),
        (
            "MessagesOfTheFirst",
            "postSurfaceEvent(node, message",
            "postSurfaceEvent(1, message",
        ),
        (
            "PostsToOne",
            "wv.sendCommand(msg)",
            "wv.sendCommand(msg); break",
        ),
        (
            "AnyNumber",
            "running < Self.most",
            "running < Self.most + 1",
        ),
        ("FullSize", "scale = max", "scale = 1 + 0 * max"),
        (
            "FullSizeOnWake",
            "if visible { updateDrawable(force: true) }",
            "if visible { exact_world_resize(handle, 200, 100, 1) }",
        ),
        (
            "ReadTwice",
            "if isShader { bindArguments() }",
            "bindArguments()",
        ),
        ("TrackPictures", "if !isShader { listen() }", "listen()"),
        (
            "InterceptWheel",
            "isShader && hit === self ? nil : hit",
            "hit",
        ),
        ("SkipChildren", "isShader && hit === self", "isShader"),
        ("UntypedAlpha", r#", type.elementsEqual("string".utf8)"#, ""),
        ("OutOfRange", "ratio <= 1", "ratio <= 2"),
        ("CountsTheEnded", "?.handle != nil }", " != nil }"),
        ("KeysToTheLast", "$0.key < $1.key", "$0.key > $1.key"),
    ];
    let dir = tempfile::tempdir().unwrap();
    let mut compiler = Command::new("xcrun");
    compiler.args(["swiftc", "-swift-version", "5"]);
    let mut add = |name: &str, text: &str| {
        let path = dir.path().join(format!("{name}.swift"));
        fs::write(&path, text).unwrap();
        compiler.arg(path);
    };
    let mut runs =
        String::from("import AppKit\nMainActor.assumeIsolated {\n  _ = NSApplication.shared\n");
    for (name, from, to) in variants {
        assert!(source.contains(from), "{from}");
        let mut seeded = source.replacen(from, to, 1);
        let own = [
            "SurfaceView",
            "SurfaceInput",
            "SurfaceReader",
            "SessionView",
            "MacWorldView",
        ];
        for word in own.into_iter().chain(hooks).chain(["panesAreApart"]) {
            seeded = seeded.replace(word, &format!("{word}{name}"));
        }
        add(name, &seeded);
        let right = name == "Whole";
        runs += &format!("  precondition(panesAreApart{name}() == {right}, \"{name}\")\n");
    }
    let drawing = include_str!("../swift/Text.swift");
    let appearance = &drawing[drawing.find("func macViewAppearance(").unwrap()
        ..drawing.find("class SceneDrawingView:").unwrap()];
    add(
        "SurfacePanesC",
        &format!("{}\n{appearance}", include_str!("SurfacePanesC.swift")),
    );
    add("main", &(runs + "}\n"));
    let binary = dir.path().join("panes");
    assert!(compiler.arg("-o").arg(&binary).status().unwrap().success());
    assert!(Command::new(binary).status().unwrap().success());
}

#[test]
fn canvas_png_keeps_alpha_and_answers_in_command_order() {
    let dir = tempfile::tempdir().unwrap();
    let binary = dir.path().join("capture");
    let status = Command::new("xcrun")
        .args([
            "swiftc",
            "-swift-version",
            "5",
            "../../apple/image-pipeline/ExactAppFiles.swift",
            "../../apple/surface/swift/CanvasCapture.swift",
            "tests/CanvasCaptureTest.swift",
            "-o",
        ])
        .arg(&binary)
        .status()
        .unwrap();
    assert!(status.success());
    assert!(Command::new(binary)
        .arg(dir.path())
        .status()
        .unwrap()
        .success());
}
