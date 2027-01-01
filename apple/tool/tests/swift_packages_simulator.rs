//! End-to-end iOS Simulator release test proving `app.swift` builds, links, bundles, signs, and
//! executes all four SwiftPM package kinds on a freshly created and deleted iOS Simulator:
//! 1. Package with resources read through `Bundle.module` (with a custom target `path:`)
//! 2. Package with a multi-slice `.xcframework` binary target (dynamic `.framework`)
//! 3. Package with C and C++ sources (`std::vector` / `std::string`, linking `-lc++`)
//! 4. Package with a Swift macro compiler plugin (`LLP 1279 D6`).

#![cfg(target_os = "macos")]

#[allow(dead_code)]
#[path = "support/automation.rs"]
mod automation;

use exact_apple_tool::build;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn run_checked(program: &str, args: &[&str], cwd: &Path) {
    let out = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap_or_else(|e| panic!("spawn {program}: {e}"));
    assert!(
        out.status.success(),
        "{program} {:?} failed ({}):\nstdout:\n{}\nstderr:\n{}",
        args,
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
}

fn build_tiles_xcframework(scratch: &Path, output_xcf: &Path) {
    let c_src = scratch.join("tiles.c");
    fs::write(&c_src, "int tiles_value(void) { return 77; }\n").unwrap();

    let mut create_args: Vec<String> = vec!["-create-xcframework".into()];
    for (sdk, triple) in [
        ("iphonesimulator", "arm64-apple-ios16.0-simulator"),
        ("iphoneos", "arm64-apple-ios16.0"),
    ] {
        let fw = scratch.join(sdk).join("Tiles.framework");
        fs::create_dir_all(fw.join("Headers")).unwrap();
        fs::create_dir_all(fw.join("Modules")).unwrap();
        fs::write(fw.join("Headers/Tiles.h"), "int tiles_value(void);\n").unwrap();
        fs::write(
            fw.join("Modules/module.modulemap"),
            "framework module Tiles { header \"Tiles.h\" export * }\n",
        )
        .unwrap();
        fs::write(
            fw.join("Info.plist"),
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleExecutable</key><string>Tiles</string>
  <key>CFBundleIdentifier</key><string>dev.exact.tiles</string>
  <key>CFBundlePackageType</key><string>FMWK</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>CFBundleShortVersionString</key><string>1.0</string>
</dict></plist>
"#,
        )
        .unwrap();
        run_checked(
            "xcrun",
            &[
                "--sdk",
                sdk,
                "clang",
                "-target",
                triple,
                "-dynamiclib",
                "-install_name",
                "@rpath/Tiles.framework/Tiles",
                c_src.to_str().unwrap(),
                "-o",
                fw.join("Tiles").to_str().unwrap(),
            ],
            scratch,
        );
        create_args.push("-framework".into());
        create_args.push(fw.display().to_string());
    }
    create_args.push("-output".into());
    create_args.push(output_xcf.display().to_string());
    let arg_refs: Vec<&str> = create_args.iter().map(String::as_str).collect();
    run_checked("xcodebuild", &arg_refs, scratch);
}

#[test]
#[ignore = "builds a release iOS Simulator app with 4 SwiftPM package kinds and runs it on a fresh Simulator"]
fn swift_four_package_kinds_run_in_release_app_on_ios_simulator() {
    let dir = tempfile::tempdir().expect("create tempdir");
    let root = dir.path().canonicalize().unwrap();
    let app = root.join("app");
    fs::create_dir_all(&app).unwrap();

    // 1. Resource package with custom target path + Bundle.module.
    let res_pkg = app.join("Packages/ResKit");
    fs::create_dir_all(res_pkg.join("CustomSrc/Assets")).unwrap();
    fs::write(
        res_pkg.join("Package.swift"),
        r#"// swift-tools-version: 6.0
import PackageDescription
let package = Package(
  name: "ResKit",
  platforms: [.iOS(.v16)],
  products: [.library(name: "ResKit", targets: ["ResKit"])],
  targets: [
    .target(name: "ResKit", path: "CustomSrc", resources: [.copy("Assets")])
  ]
)
"#,
    )
    .unwrap();
    fs::write(
        res_pkg.join("CustomSrc/Assets/greeting.txt"),
        "hello-from-bundle\n",
    )
    .unwrap();
    fs::write(
        res_pkg.join("CustomSrc/ResKit.swift"),
        r#"import Foundation
public func bundledGreeting() -> String {
    guard let url = Bundle.module.url(forResource: "greeting", withExtension: "txt", subdirectory: "Assets"),
          let text = try? String(contentsOf: url, encoding: .utf8)
    else { return "missing" }
    return text.trimmingCharacters(in: .whitespacesAndNewlines)
}
"#,
    )
    .unwrap();

    // 2. Binary target (.xcframework with dynamic Tiles.framework slices).
    let bin_pkg = app.join("Packages/BinKit");
    fs::create_dir_all(bin_pkg.join("Sources/BinKit")).unwrap();
    let xcf_scratch = root.join("xcf-scratch");
    fs::create_dir_all(&xcf_scratch).unwrap();
    build_tiles_xcframework(&xcf_scratch, &bin_pkg.join("Tiles.xcframework"));
    fs::write(
        bin_pkg.join("Package.swift"),
        r#"// swift-tools-version: 6.0
import PackageDescription
let package = Package(
  name: "BinKit",
  platforms: [.iOS(.v16)],
  products: [.library(name: "BinKit", targets: ["BinKit"])],
  targets: [
    .binaryTarget(name: "Tiles", path: "Tiles.xcframework"),
    .target(name: "BinKit", dependencies: ["Tiles"])
  ]
)
"#,
    )
    .unwrap();
    fs::write(
        bin_pkg.join("Sources/BinKit/BinKit.swift"),
        "import Tiles\npublic func binValue() -> Int32 { tiles_value() }\n",
    )
    .unwrap();

    // 3. C and C++ sources package (requires `-lc++`).
    let cxx_pkg = app.join("Packages/CxxKit");
    fs::create_dir_all(cxx_pkg.join("Sources/CCore/include")).unwrap();
    fs::create_dir_all(cxx_pkg.join("Sources/CxxCore/include")).unwrap();
    fs::create_dir_all(cxx_pkg.join("Sources/CxxKit")).unwrap();
    fs::write(
        cxx_pkg.join("Package.swift"),
        r#"// swift-tools-version: 6.0
import PackageDescription
let package = Package(
  name: "CxxKit",
  platforms: [.iOS(.v16)],
  products: [.library(name: "CxxKit", targets: ["CxxKit"])],
  targets: [
    .target(name: "CCore", publicHeadersPath: "include"),
    .target(name: "CxxCore", publicHeadersPath: "include"),
    .target(name: "CxxKit", dependencies: ["CCore", "CxxCore"])
  ]
)
"#,
    )
    .unwrap();
    fs::write(
        cxx_pkg.join("Sources/CCore/include/ccore.h"),
        "int c_add(int a, int b);\n",
    )
    .unwrap();
    fs::write(
        cxx_pkg.join("Sources/CCore/ccore.c"),
        "#include \"ccore.h\"\nint c_add(int a, int b) { return a + b; }\n",
    )
    .unwrap();
    fs::write(
        cxx_pkg.join("Sources/CxxCore/include/cxxcore.h"),
        "#ifdef __cplusplus\nextern \"C\" {\n#endif\nint cxx_sorted_sum(int a, int b, int c);\n#ifdef __cplusplus\n}\n#endif\n",
    )
    .unwrap();
    fs::write(
        cxx_pkg.join("Sources/CxxCore/cxxcore.cpp"),
        r#"#include "cxxcore.h"
#include <algorithm>
#include <string>
#include <vector>

extern "C" int cxx_sorted_sum(int a, int b, int c) {
    std::vector<int> v = {a, b, c};
    std::sort(v.begin(), v.end());
    std::string label = "sum=" + std::to_string(v[0] + v[2]);
    return (int)label.size() * 100 + v[0] + v[2];
}
"#,
    )
    .unwrap();
    fs::write(
        cxx_pkg.join("Sources/CxxKit/CxxKit.swift"),
        "import CCore\nimport CxxCore\npublic func cAndCxx() -> String { \"c=\\(c_add(19, 23)) cxx=\\(cxx_sorted_sum(9, 2, 5))\" }\n",
    )
    .unwrap();

    // 4. Swift macro package (zero-network compiler plugin).
    let macro_pkg = app.join("Packages/MacroKit");
    fs::create_dir_all(macro_pkg.join("Sources/AnswerMacro")).unwrap();
    fs::create_dir_all(macro_pkg.join("Sources/MacroKit")).unwrap();
    fs::write(
        macro_pkg.join("Package.swift"),
        r#"// swift-tools-version: 6.0
import PackageDescription
import CompilerPluginSupport
let package = Package(
  name: "MacroKit",
  platforms: [.iOS(.v16)],
  products: [.library(name: "MacroKit", targets: ["MacroKit"])],
  targets: [
    .macro(name: "AnswerMacro"),
    .target(name: "MacroKit", dependencies: ["AnswerMacro"])
  ]
)
"#,
    )
    .unwrap();
    fs::write(
        macro_pkg.join("Sources/AnswerMacro/main.swift"),
        include_str!("native_views/WordMacro.swift"),
    )
    .unwrap();
    fs::write(
        macro_pkg.join("Sources/MacroKit/MacroKit.swift"),
        "@freestanding(expression)\npublic macro answer() -> Int = #externalMacro(module: \"AnswerMacro\", type: \"Word\")\n",
    )
    .unwrap();

    fs::write(
        app.join("app.json"),
        r#"{
  "name": "SwiftPkgs",
  "app": { "id": "dev.exact.swiftpkgs", "name": "SwiftPkgs" },
  "host": { "ios": { "minimumOS": "18.0" } },
  "code": {
    "swift": {
      "packages": [
        "Packages/ResKit",
        "Packages/BinKit",
        "Packages/CxxKit",
        "Packages/MacroKit"
      ]
    }
  }
}"#,
    )
    .unwrap();
    fs::write(
        app.join("app.contract"),
        "component App:\n  resource summary = verifyPackages() as shape string else empty()\n  view:\n    column padding=16:\n      text summary testId=\"summary\"\n",
    )
    .unwrap();
    fs::write(
        app.join("app.swift"),
        r#"import Darwin
import ExactApp
import ResKit
import BinKit
import CxxKit
import MacroKit

final class App {
    func verifyPackages() -> String {
        let line = "SWIFT_PKGS_ALL_OK: res=\(bundledGreeting()) xcf=\(binValue()) \(cAndCxx()) macro=\(#answer())"
        fputs(line + "\n", stderr)
        fflush(stderr)
        return line
    }
}

let exactApp = exactExport(App.self, "verifyPackages")
"#,
    )
    .unwrap();

    let product = build::build_simulator_app("swift-pkgs", &app.join("app.contract"))
        .expect("build release iOS Simulator app with 4 SwiftPM packages");

    // Verify bundle layout, embedded framework, codesign, and dynamic link table.
    assert!(
        product
            .bundle
            .join("ResKit_ResKit.bundle/Assets/greeting.txt")
            .is_file(),
        "missing copied resource bundle in {}",
        product.bundle.display()
    );
    let embedded_fw = product.bundle.join("Frameworks/Tiles.framework");
    assert!(
        embedded_fw.join("Tiles").is_file(),
        "missing embedded dynamic Tiles.framework in {}",
        product.bundle.display()
    );
    run_checked(
        "/usr/bin/codesign",
        &["--verify", "--strict", embedded_fw.to_str().unwrap()],
        &root,
    );
    let otool = Command::new("xcrun")
        .args(["otool", "-L", product.executable.to_str().unwrap()])
        .output()
        .unwrap();
    let otool_txt = String::from_utf8_lossy(&otool.stdout);
    assert!(
        otool_txt.contains("@rpath/Tiles.framework/Tiles"),
        "executable does not link @rpath/Tiles.framework/Tiles:\n{otool_txt}"
    );
    assert!(
        otool_txt.contains("libc++"),
        "executable with C++ package should link libc++:\n{otool_txt}"
    );

    let expected = "SWIFT_PKGS_ALL_OK: res=hello-from-bundle xcf=77 c=42 cxx=611 macro=42";
    automation::with_simulator("swift-pkgs", |device| {
        device.install(&product).expect("install SwiftPkgs.app");

        let mut child = Command::new("xcrun")
            .args([
                "simctl",
                "launch",
                "--console-pty",
                &device.id,
                "dev.exact.swiftpkgs",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("launch SwiftPkgs on Simulator");

        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let (tx, rx) = mpsc::channel::<String>();
        let tx2 = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
        });
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let _ = tx2.send(line);
            }
        });

        let deadline = Instant::now() + Duration::from_secs(45);
        let mut seen = Vec::new();
        let mut matched = false;
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(line) => {
                    eprintln!("SIM: {line}");
                    if line.contains(expected) {
                        matched = true;
                        break;
                    }
                    seen.push(line);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        let _ = Command::new("xcrun")
            .args(["simctl", "terminate", &device.id, "dev.exact.swiftpkgs"])
            .status();
        let _ = child.kill();
        let _ = child.wait();
        assert!(
            matched,
            "did not observe `{expected}` on iOS Simulator; captured:\n{}",
            seen.join("\n")
        );
    });
}
