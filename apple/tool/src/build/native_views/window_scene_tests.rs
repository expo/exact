use super::*;

#[cfg(target_os = "macos")]
#[test]
fn scene_refusal_belongs_to_the_latest_request() {
    let provider = provider_source("scenes").replace("import UIKit", "");
    run_provider(include_str!("../../../tests/ScenesTest.swift"), &provider);
}

#[cfg(target_os = "macos")]
#[test]
fn window_resize_reports_only_the_calling_windows_drag_edges() {
    let fixture = include_str!("../../../tests/WindowResizeTest.swift");
    let provider = provider_source("window-resize");
    // A KVO scene double sends geometry changes between and outside the two edges.
    let ios = provider
        .replace("#if os(macOS)", "#if false")
        .replace("import UIKit", "");
    for source in [&provider, &ios] {
        run_provider(fixture, source);
    }
    let seeds = [
        (&provider, "object: window", "object: nil"),
        (&provider, "NSWindow.didEndLiveResizeNotification,", ""),
        (&provider, "update(window.inLiveResize)", ""),
        (&ios, "[.initial, .new]", "[.new]"),
        (
            &ios,
            "scene.effectiveGeometry.isInteractivelyResizing",
            "false",
        ),
        (&ios, "guard now != active else { return }", ""),
        (&ios, "if self.readers.isEmpty { self.disconnect() }", ""),
    ];
    std::thread::scope(|scope| {
        for (source, from, to) in seeds {
            assert_eq!(source.matches(from).count(), 1, "{from}");
            let source = source.replace(from, to);
            scope.spawn(move || {
                let (_dir, mut program) = build_provider(fixture, &source);
                let result = program.output().unwrap();
                assert!(!result.status.success(), "{from} went unnoticed");
            });
        }
    });
}

#[cfg(target_os = "macos")]
#[test]
fn window_scene_belongs_to_the_live_page_also_when_a_screen_covers_it() {
    let root = root();
    let dir = tempfile::tempdir().unwrap();
    let output = |command: &mut std::process::Command| {
        let result = command.output().unwrap();
        assert!(result.status.success(), "{result:?}");
        String::from_utf8(result.stdout).unwrap()
    };
    let sdk =
        output(std::process::Command::new("xcrun").args(["--sdk", "macosx", "--show-sdk-path"]));
    let support = format!("{}/System/iOSSupport", sdk.trim());
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    let swift = || {
        let mut command = std::process::Command::new("xcrun");
        command
            .current_dir(dir.path())
            .args(["--sdk", "macosx", "swiftc", "-target"])
            .arg(format!("{arch}-apple-ios17.0-macabi"))
            .args(["-Fsystem", &format!("{support}/System/Library/Frameworks")])
            .args(["-L", &format!("{support}/usr/lib")])
            .args(["-swift-version", "6", "-parse-as-library", "-I", "."]);
        command
    };
    let runtime = root.join("modules/apple-runtime");
    output(
        swift()
            .args(["-emit-module", "-emit-object", "-module-name"])
            .args(["ExactModules", "-o", "ExactModules.o"])
            .arg(runtime.join("ExactModules.swift")),
    );
    let source = fs::read_to_string(runtime.join("ExactSDK.swift")).unwrap();
    let covered = r"next: \.presentedViewController";
    assert_eq!(source.matches(covered).count(), 1);
    let own_only = source.replace(covered, "next: { _ in nil }");
    let strong = source.replace(
        "weak var scene: UIWindowScene?",
        "var scene: UIWindowScene?",
    );
    let reserved = source.replace(
        "perform(scene)",
        "host.requests[call.requestId]?.presenting = true\n      perform(scene)",
    );
    // Exercise the context sent to providers before the SDK reserves a presenter.
    let calls = fs::read_to_string(root.join("apple/native-views/NativeCalls.swift")).unwrap();
    let (_, body) = calls.split_once("MainActor.assumeIsolated {").unwrap();
    let (context, _) = body.split_once("view.startNativeRequest(").unwrap();
    let press = fs::read_to_string(root.join("apple/tool/tests/WindowSceneTest.swift"))
        .unwrap()
        .replace(
            "// Insert the call context from NativeCalls.swift.",
            context,
        );
    let background = press.replace(
        "window?.windowScene?.activationState == .foregroundActive",
        "window != nil",
    );
    assert_ne!(background, press);
    for (name, source, test, passes) in [
        ("sdk", &source, &press, true),
        ("background", &source, &background, false),
        ("own", &own_only, &press, false),
        ("strong", &strong, &press, false),
        ("reserved", &reserved, &press, false),
    ] {
        fs::write(dir.path().join("ExactSDK.swift"), source).unwrap();
        fs::write(dir.path().join("Press.swift"), test).unwrap();
        output(
            swift()
                .args(["-D", "NAVIGATION", "ExactModules.o", "ExactSDK.swift"])
                .args(["Press.swift", "-o", name])
                .args(
                    [
                        "ExactAppModules",
                        "ExactTemporaryFiles",
                        "ExactFileSnapshot",
                        "ExactPickedFiles",
                    ]
                    .map(|file| runtime.join(format!("{file}.swift"))),
                )
                .arg(root.join("apple/image-pipeline/ExactAppFiles.swift"))
                .arg(root.join("apple/scene/PickedFiles.swift")),
        );
        let result = std::process::Command::new(dir.path().join(name))
            .output()
            .unwrap();
        assert_eq!(result.status.success(), passes, "{name}: {result:?}");
    }
}
