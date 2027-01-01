//! Tests proving `app.swift` supports sibling `.swift` files, local & remote SwiftPM packages
//! (via `code.swift.packages` or `<app>/Package.swift` with `Package.resolved` lock enforcement),
//! and Apple system frameworks (`Accelerate`, `CryptoKit`, `UIKit`, `CoreML`, `HealthKit`) on
//! macOS and iOS Simulator (LLP 1279 D6).

#![cfg(target_os = "macos")]

use crate::{codegen::ContractPlans, host_target, run, CrateType, Language, Package};
use exact_plan::builder::PlanBuilder;
use exact_plan::TypeKind;
use std::fs;
use std::path::Path;
use std::process::Command;

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
}

fn simple_string_plans(sources: &[&str]) -> ContractPlans {
    let mut b = PlanBuilder::new(0, 0);
    let str_ty = b.primitive(TypeKind::String);
    for &name in sources {
        b.source(name, &[], str_ty);
    }
    ContractPlans::from_plan(b.finish().unwrap())
}

fn write_local_swift_package(dir: &Path, name: &str, body: &str) {
    fs::create_dir_all(dir.join("Sources").join(name)).unwrap();
    fs::write(
        dir.join("Package.swift"),
        format!(
            "// swift-tools-version: 6.0\n\
             import PackageDescription\n\
             let package = Package(\n\
             \x20 name: \"{name}\",\n\
             \x20 platforms: [.macOS(.v14), .iOS(.v16)],\n\
             \x20 products: [.library(name: \"{name}\", targets: [\"{name}\"])],\n\
             \x20 targets: [.target(name: \"{name}\")]\n\
             )\n"
        ),
    )
    .unwrap();
    fs::write(
        dir.join("Sources").join(name).join(format!("{name}.swift")),
        body,
    )
    .unwrap();
}

#[test]
fn swift_sibling_files_local_packages_and_system_frameworks_build_on_macos_and_ios() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    fs::create_dir_all(app.join("sub")).unwrap();
    write_local_swift_package(
        &app.join("Packages/MathKit"),
        "MathKit",
        "public func mathDouble(_ x: Int) -> Int { x * 2 }\n",
    );

    // 1. Sibling `.swift` files (auto-discovered + explicit `code.swift.sources`), local package
    //    declared in `code.swift.packages`, and system frameworks (`Accelerate`, `CryptoKit`) on
    //    macOS, verified end-to-end by loading the built Cdylib and executing the source!
    fs::write(
        app.join("app.json"),
        r#"{
            "app": {"id": "dev.exact.swiftpkg", "name": "SwiftPkg"},
            "code": {
                "swift": {
                    "sources": ["sub/Extra.swift"],
                    "packages": ["Packages/MathKit"],
                    "frameworks": ["Accelerate", "CryptoKit"],
                    "infoPlist": {"NSHealthShareUsageDescription": "Read health samples"},
                    "entitlements": {"com.apple.developer.healthkit": true}
                }
            }
        }"#,
    )
    .unwrap();
    fs::write(
        app.join("app.contract"),
        "component App:\n  resource info = info() as shape string\n  view:\n    text info\n",
    )
    .unwrap();
    fs::write(
        app.join("Helper.swift"),
        r#"import Accelerate
import CryptoKit
import Foundation
import MathKit

func computeDigestAndNorm() -> String {
    var values: [Double] = [3.0, 4.0]
    var sumSq: Double = 0.0
    vDSP_svesqD(&values, 1, &sumSq, vDSP_Length(values.count))
    let digest = SHA256.hash(data: Data("exact".utf8))
    let hex2 = digest.prefix(2).map { String(format: "%02x", $0) }.joined()
    return "n=\(Int(sumSq.squareRoot())),m=\(mathDouble(21)),h=\(hex2),e=\(extraTag())"
}
"#,
    )
    .unwrap();
    fs::write(
        app.join("sub/Extra.swift"),
        "func extraTag() -> String { \"ok\" }\n",
    )
    .unwrap();
    fs::write(
        app.join("app.swift"),
        r#"import ExactApp

final class PkgApp {
    func info() -> String { computeDigestAndNorm() }
}

let exactApp = exactExport(PkgApp.self, "info")
"#,
    )
    .unwrap();

    let plans = simple_string_plans(&["info"]);
    let work = dir.path().join("work");
    let target = host_target();
    let pkg = Package {
        app: &app,
        root: repo_root(),
        work: &work,
        target: &target,
        crate_type: CrateType::Cdylib,
        env: &[],
        plans: Some(&plans),
    };
    pkg.check_all(false).unwrap();
    let built = pkg.build_lang(Language::Swift, false).unwrap();
    assert!(built.library.is_file());
    assert!(built.link_flags.contains(&"-framework".to_owned()));
    assert!(built.link_flags.contains(&"Accelerate".to_owned()));
    assert!(built.link_flags.contains(&"CryptoKit".to_owned()));
    let helper_canon = app.join("Helper.swift").canonicalize().unwrap();
    let extra_canon = app.join("sub/Extra.swift").canonicalize().unwrap();
    assert!(built.files.contains(&helper_canon), "{:?}", built.files);
    assert!(built.files.contains(&extra_canon), "{:?}", built.files);

    // Execute the built Swift dylib via a tiny C dlopen driver to prove MathKit + Accelerate +
    // CryptoKit + sibling `.swift` files all linked and run cleanly!
    let driver_c = dir.path().join("swift_pkg_driver.c");
    fs::write(
        &driver_c,
        r#"#include "exact_library.h"
#include <dlfcn.h>
#include <stdio.h>
#include <string.h>

static void wake_noop(void *c, uint64_t o) { (void)c; (void)o; }
static size_t put_u32(uint8_t *b, size_t n, uint32_t v) {
    b[n]=v&0xff; b[n+1]=(v>>8)&0xff; b[n+2]=(v>>16)&0xff; b[n+3]=(v>>24)&0xff; return n+4;
}
static size_t put_f64(uint8_t *b, size_t n, double v) {
    uint64_t u; memcpy(&u, &v, 8);
    for (int i=0;i<8;i++) b[n+i]=(uint8_t)(u>>(i*8));
    return n+8;
}
static size_t put_text(uint8_t *b, size_t n, const char *s) {
    size_t len = strlen(s);
    b[n++] = EXACT_TEXT; n = put_u32(b, n, (uint32_t)len);
    memcpy(b + n, s, len); return n + len;
}

int main(int argc, char **argv) {
    void *dl = dlopen(argv[1], RTLD_NOW);
    if (!dl) { fprintf(stderr, "dlopen: %s\n", dlerror()); return 2; }
    typedef const exact_library *(*entry_fn)(const exact_platform *);
    entry_fn fn = (entry_fn)dlsym(dl, "exact_library_swift");
    if (!fn) return 3;
    const exact_library *lib = fn(NULL);
    if (!lib) return 4;
    exact_host host = { 1, NULL, wake_noop };
    void *app = lib->open(&host);
    if (!app) return 5;
    uint8_t ev[256]; size_t n = 0;
    ev[n++] = EXACT_LIST; n = put_u32(ev, n, 2);
    ev[n++] = EXACT_LIST; n = put_u32(ev, n, 2);
    ev[n++] = EXACT_NUMBER; n = put_f64(ev, n, (double)EXACT_OPENED);
    ev[n++] = EXACT_BOOL; ev[n++] = 0;
    ev[n++] = EXACT_LIST; n = put_u32(ev, n, 5);
    ev[n++] = EXACT_NUMBER; n = put_f64(ev, n, (double)EXACT_CALL);
    ev[n++] = EXACT_NUMBER; n = put_f64(ev, n, 1.0);
    n = put_text(ev, n, "info");
    ev[n++] = EXACT_LIST; n = put_u32(ev, n, 0);
    ev[n++] = EXACT_LIST; n = put_u32(ev, n, 0);
    exact_batch in = { { ev, n }, NULL, 0 };
    exact_batch out = { { NULL, 0 }, NULL, 0 };
    if (lib->turn(app, &in, &out) != 0) return 6;
    const char *want = "n=5,m=42,h=";
    int found = 0;
    for (size_t i = 0; out.records.data && i + strlen(want) <= out.records.length; i++) {
        if (memcmp(out.records.data + i, want, strlen(want)) == 0) { found = 1; break; }
    }
    lib->release(app);
    lib->close(app);
    if (!found) { fprintf(stderr, "missing expected output\n"); return 7; }
    printf("SWIFT_PKG_OK\n");
    return 0;
}
"#,
    )
    .unwrap();
    let driver_bin = dir.path().join("swift_pkg_driver");
    let mut cc = Command::new("xcrun");
    cc.args(["clang", "-std=c11", "-I"])
        .arg(repo_root().join("app-library/abi/include"))
        .arg(&driver_c)
        .args(["-o"])
        .arg(&driver_bin);
    run(cc, "compile Swift package driver").unwrap();
    let out = Command::new(&driver_bin)
        .arg(&built.library)
        .output()
        .unwrap();
    assert!(
        out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "SWIFT_PKG_OK",
        "driver failed: status={:?}\nstdout={}\nstderr={}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );

    // 2. Sibling `Package.swift` beside `app.swift` + iOS Simulator system frameworks
    //    (`UIKit`, `CoreML`, `HealthKit`) compile cleanly on `aarch64-apple-ios-sim`.
    let ios_app = dir.path().join("ios-app");
    fs::create_dir_all(&ios_app).unwrap();
    write_local_swift_package(
        &ios_app.join("LocalDep"),
        "LocalDep",
        "public func depAnswer() -> String { \"dep-ok\" }\n",
    );
    fs::write(
        ios_app.join("app.json"),
        r#"{
            "app": {"id": "dev.exact.iosfw", "name": "IosFw"},
            "code": {
                "swift": {
                    "ios": {
                        "frameworks": ["UIKit", "CoreML", "HealthKit"],
                        "infoPlist": {"NSHealthShareUsageDescription": "Read steps"},
                        "entitlements": {"com.apple.developer.healthkit": true}
                    }
                }
            }
        }"#,
    )
    .unwrap();
    fs::write(
        ios_app.join("Package.swift"),
        r#"// swift-tools-version: 6.0
import PackageDescription
let package = Package(
  name: "IosFwApp",
  platforms: [.iOS(.v16)],
  dependencies: [.package(path: "LocalDep")],
  targets: [.target(name: "App", dependencies: [.product(name: "LocalDep", package: "LocalDep")])]
)
"#,
    )
    .unwrap();
    fs::write(
        ios_app.join("app.contract"),
        "component App:\n  resource info = info() as shape string\n  view:\n    text info\n",
    )
    .unwrap();
    fs::write(
        ios_app.join("app.swift"),
        r#"import ExactApp
import CoreML
import HealthKit
import LocalDep
import UIKit

final class IosApp {
    func info() -> String {
        let cfg = MLModelConfiguration()
        let hk = HKHealthStore.isHealthDataAvailable()
        let color = UIColor.systemBlue
        return "\(depAnswer()):\(cfg.computeUnits.rawValue):\(hk):\(color.description.isEmpty)"
    }
}

let exactApp = exactExport(IosApp.self, "info")
"#,
    )
    .unwrap();
    let ios_pkg = Package {
        app: &ios_app,
        root: repo_root(),
        work: &work,
        target: "aarch64-apple-ios-sim",
        crate_type: CrateType::StaticLib,
        env: &[],
        plans: Some(&plans),
    };
    ios_pkg.check_all(false).unwrap();
    let ios_built = ios_pkg.build_lang(Language::Swift, false).unwrap();
    assert!(ios_built.library.is_file());
    assert!(ios_built.link_flags.contains(&"HealthKit".to_owned()));
    assert!(ios_built.link_flags.contains(&"CoreML".to_owned()));
    assert!(ios_built.link_flags.contains(&"UIKit".to_owned()));

    // 3. Release build with a remote Swift package without `Package.resolved` is refused (W1).
    let remote_app = dir.path().join("remote-app");
    fs::create_dir_all(&remote_app).unwrap();
    fs::write(
        remote_app.join("app.json"),
        r#"{
            "app": {"id": "dev.exact.remote", "name": "Remote"},
            "code": {
                "swift": {
                    "packages": [
                        {"url": "https://example.invalid/pkg.git", "from": "1.0.0", "products": ["Pkg"]}
                    ]
                }
            }
        }"#,
    )
    .unwrap();
    fs::write(
        remote_app.join("app.contract"),
        "component App:\n  resource info = info() as shape string\n  view:\n    text info\n",
    )
    .unwrap();
    fs::write(
        remote_app.join("app.swift"),
        "import ExactApp\nfinal class R { func info() -> String { \"ok\" } }\nlet exactApp = exactExport(R.self, \"info\")\n",
    )
    .unwrap();
    let remote_pkg = Package {
        app: &remote_app,
        root: repo_root(),
        work: &work,
        target: &target,
        crate_type: CrateType::StaticLib,
        env: &[],
        plans: Some(&plans),
    };
    let lock_err = remote_pkg.build_lang(Language::Swift, true).err().unwrap();
    assert!(lock_err.contains("Package.resolved"), "{lock_err}");
}

fn run_swift_dylib_info(dylib: &Path, scratch: &Path) -> String {
    let driver_c = scratch.join("swift_info_driver.c");
    let driver_bin = scratch.join("swift_info_driver");
    if !driver_bin.is_file() {
        fs::write(
            &driver_c,
            r#"#include "exact_library.h"
#include <dlfcn.h>
#include <stdio.h>
#include <string.h>

static void wake_noop(void *c, uint64_t o) { (void)c; (void)o; }
static size_t put_u32(uint8_t *b, size_t n, uint32_t v) {
    b[n]=v&0xff; b[n+1]=(v>>8)&0xff; b[n+2]=(v>>16)&0xff; b[n+3]=(v>>24)&0xff; return n+4;
}
static size_t put_f64(uint8_t *b, size_t n, double v) {
    uint64_t u; memcpy(&u, &v, 8);
    for (int i=0;i<8;i++) b[n+i]=(uint8_t)(u>>(i*8));
    return n+8;
}
static size_t put_text(uint8_t *b, size_t n, const char *s) {
    size_t len = strlen(s);
    b[n++] = EXACT_TEXT; n = put_u32(b, n, (uint32_t)len);
    memcpy(b + n, s, len); return n + len;
}

int main(int argc, char **argv) {
    void *dl = dlopen(argv[1], RTLD_NOW);
    if (!dl) { fprintf(stderr, "dlopen: %s\n", dlerror()); return 2; }
    typedef const exact_library *(*entry_fn)(const exact_platform *);
    entry_fn fn = (entry_fn)dlsym(dl, "exact_library_swift");
    if (!fn) return 3;
    const exact_library *lib = fn(NULL);
    if (!lib) return 4;
    exact_host host = { 1, NULL, wake_noop };
    void *app = lib->open(&host);
    if (!app) return 5;
    uint8_t ev[256]; size_t n = 0;
    ev[n++] = EXACT_LIST; n = put_u32(ev, n, 2);
    ev[n++] = EXACT_LIST; n = put_u32(ev, n, 2);
    ev[n++] = EXACT_NUMBER; n = put_f64(ev, n, (double)EXACT_OPENED);
    ev[n++] = EXACT_BOOL; ev[n++] = 0;
    ev[n++] = EXACT_LIST; n = put_u32(ev, n, 5);
    ev[n++] = EXACT_NUMBER; n = put_f64(ev, n, (double)EXACT_CALL);
    ev[n++] = EXACT_NUMBER; n = put_f64(ev, n, 1.0);
    n = put_text(ev, n, "info");
    ev[n++] = EXACT_LIST; n = put_u32(ev, n, 0);
    ev[n++] = EXACT_LIST; n = put_u32(ev, n, 0);
    exact_batch in = { { ev, n }, NULL, 0 };
    exact_batch out = { { NULL, 0 }, NULL, 0 };
    if (lib->turn(app, &in, &out) != 0) return 6;
    /* Print all printable ASCII text payload after EXACT_TEXT tag. */
    for (size_t i = 0; out.records.data && i + 5 <= out.records.length; i++) {
        if (out.records.data[i] == EXACT_TEXT) {
            uint32_t len = (uint32_t)out.records.data[i+1]
                | ((uint32_t)out.records.data[i+2] << 8)
                | ((uint32_t)out.records.data[i+3] << 16)
                | ((uint32_t)out.records.data[i+4] << 24);
            if (i + 5 + len <= out.records.length) {
                fwrite(out.records.data + i + 5, 1, len, stdout);
                fputc('\n', stdout);
                break;
            }
        }
    }
    lib->release(app);
    lib->close(app);
    return 0;
}
"#,
        )
        .unwrap();
        let mut cc = Command::new("xcrun");
        cc.args(["clang", "-std=c11", "-I"])
            .arg(repo_root().join("app-library/abi/include"))
            .arg(&driver_c)
            .args(["-o"])
            .arg(&driver_bin);
        run(cc, "compile Swift info driver").unwrap();
    }
    let out = Command::new(&driver_bin).arg(dylib).output().unwrap();
    assert!(
        out.status.success(),
        "driver failed: status={:?}\nstdout={}\nstderr={}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

#[test]
fn seeded_swift_package_watches_custom_target_paths_resources_and_omits_libcxx_without_cpp() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    let pkg_dir = app.join("Packages/CustomKit");
    fs::create_dir_all(pkg_dir.join("CustomSrc/Assets")).unwrap();
    fs::write(
        pkg_dir.join("Package.swift"),
        r#"// swift-tools-version: 6.0
import PackageDescription
let package = Package(
  name: "CustomKit",
  platforms: [.macOS(.v14), .iOS(.v16)],
  products: [.library(name: "CustomKit", targets: ["CustomKit"])],
  targets: [
    .target(
      name: "CustomKit",
      path: "CustomSrc",
      resources: [.copy("Assets")]
    )
  ]
)
"#,
    )
    .unwrap();
    fs::write(pkg_dir.join("CustomSrc/Assets/tag.txt"), "v1-alpha").unwrap();
    fs::write(
        pkg_dir.join("CustomSrc/CustomKit.swift"),
        r#"import Foundation
public func customTag() -> String {
    guard let url = Bundle.module.url(forResource: "tag", withExtension: "txt", subdirectory: "Assets"),
          let text = try? String(contentsOf: url, encoding: .utf8)
    else { return "missing" }
    return text.trimmingCharacters(in: .whitespacesAndNewlines)
}
"#,
    )
    .unwrap();
    fs::write(
        app.join("app.json"),
        r#"{
          "app": {"id": "dev.exact.custom", "name": "Custom"},
          "code": {
            "swift": {"packages": ["Packages/CustomKit"]},
            "inputs": ["Packages/CustomKit/CustomSrc/Assets/tag.txt"]
          }
        }"#,
    )
    .unwrap();
    fs::write(
        app.join("app.contract"),
        "component App:\n  resource info = info() as shape string\n  view:\n    text info\n",
    )
    .unwrap();
    fs::write(
        app.join("app.swift"),
        "import ExactApp\nimport CustomKit\nfinal class App { func info() -> String { customTag() } }\nlet exactApp = exactExport(App.self, \"info\")\n",
    )
    .unwrap();

    let plans = simple_string_plans(&["info"]);
    let work = dir.path().join("work");
    let target = host_target();
    let pkg = Package {
        app: &app,
        root: repo_root(),
        work: &work,
        target: &target,
        crate_type: CrateType::Cdylib,
        env: &[],
        plans: Some(&plans),
    };

    let built1 = pkg.build_lang(Language::Swift, false).unwrap();
    // Pure Swift package MUST NOT link `-lc++`!
    assert!(
        !built1.link_flags.iter().any(|f| f == "-lc++" || f == "c++"),
        "pure-Swift package must not receive -lc++: {:?}",
        built1.link_flags
    );
    assert_eq!(
        built1.resource_bundles.len(),
        1,
        "{:?}",
        built1.resource_bundles
    );
    let custom_swift = pkg_dir
        .join("CustomSrc/CustomKit.swift")
        .canonicalize()
        .unwrap();
    let custom_res = pkg_dir
        .join("CustomSrc/Assets/tag.txt")
        .canonicalize()
        .unwrap();
    assert!(
        built1.files.contains(&custom_swift),
        "missing custom path in watch_files: {:?}",
        built1.files
    );
    assert!(
        built1.files.contains(&custom_res),
        "missing resource file in watch_files: {:?}",
        built1.files
    );
    assert_eq!(
        run_swift_dylib_info(&built1.library, dir.path()),
        "v1-alpha"
    );

    // Seeded edit to resource under custom path MUST invalidate stamp and update Bundle.module output!
    fs::write(pkg_dir.join("CustomSrc/Assets/tag.txt"), "v2-beta").unwrap();
    let built2 = pkg.build_lang(Language::Swift, false).unwrap();
    assert_eq!(run_swift_dylib_info(&built2.library, dir.path()), "v2-beta");
}

#[test]
fn seeded_swift_package_with_cpp_and_macro_adds_libcxx_and_expands_macro() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");

    // 1. C + C++ package using `std::string` and `std::vector` (genuinely requires `-lc++`).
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
  platforms: [.macOS(.v14), .iOS(.v16)],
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
        "import CCore\nimport CxxCore\npublic func cAndCxx() -> String { \"c=\\(c_add(19, 23)),cxx=\\(cxx_sorted_sum(9, 2, 5))\" }\n",
    )
    .unwrap();

    // 2. Swift macro package (self-contained compiler plugin protocol, zero network).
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
  platforms: [.macOS(.v14), .iOS(.v16)],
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
        r##"import Foundation
let input = FileHandle.standardInput
let output = FileHandle.standardOutput
while let header = try input.read(upToCount: 8), header.count == 8 {
  let size = header.withUnsafeBytes { $0.loadUnaligned(as: Int.self) }
  let req = try JSONSerialization.jsonObject(with: input.readData(ofLength: size)) as! [String: Any]
  let reply = req["getCapability"] != nil
    ? #"{"getCapabilityResult":{"capability":{"protocolVersion":5}}}"#
    : #"{"expandFreestandingMacroResult":{"expandedSource":"42","diagnostics":[]}}"#
  let data = Data(reply.utf8)
  withUnsafeBytes(of: data.count) { output.write(Data($0)) }
  output.write(data)
}
"##,
    )
    .unwrap();
    fs::write(
        macro_pkg.join("Sources/MacroKit/MacroKit.swift"),
        "@freestanding(expression)\npublic macro answer() -> Int = #externalMacro(module: \"AnswerMacro\", type: \"Answer\")\n",
    )
    .unwrap();

    fs::write(
        app.join("app.json"),
        r#"{"app":{"id":"dev.exact.cxxmacro","name":"CxxMacro"},"code":{"swift":{"packages":["Packages/CxxKit","Packages/MacroKit"]}}}"#,
    )
    .unwrap();
    fs::write(
        app.join("app.contract"),
        "component App:\n  resource info = info() as shape string\n  view:\n    text info\n",
    )
    .unwrap();
    fs::write(
        app.join("app.swift"),
        "import ExactApp\nimport CxxKit\nimport MacroKit\nfinal class App { func info() -> String { \"\\(cAndCxx()),macro=\\(#answer())\" } }\nlet exactApp = exactExport(App.self, \"info\")\n",
    )
    .unwrap();

    let plans = simple_string_plans(&["info"]);
    let work = dir.path().join("work");
    let target = host_target();
    let pkg = Package {
        app: &app,
        root: repo_root(),
        work: &work,
        target: &target,
        crate_type: CrateType::Cdylib,
        env: &[],
        plans: Some(&plans),
    };
    pkg.check_all(false).unwrap();
    let built = pkg.build_lang(Language::Swift, false).unwrap();
    assert!(
        built.link_flags.iter().any(|f| f == "-lc++"),
        "C++ package must receive -lc++: {:?}",
        built.link_flags
    );
    assert_eq!(
        run_swift_dylib_info(&built.library, dir.path()),
        "c=42,cxx=611,macro=42"
    );
}
