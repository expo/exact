//! Swift Testing against the same provider archives the Mac app links.
use super::*;
use exact_apple_tool::{build::native_views::local, sdk_tool, strings, tool_command};
use exact_macos::{build, MacosAppConfig};

pub(super) fn test(app: &Path, package: &str) -> Result<Outcome, String> {
    let name = slug(package)?;
    let (plan, _) = build::compile_app_plan(app)?;
    let packages = local::macos(&plan, app)?;
    let module = packages.swift_adapter(package)?;
    let tests = app.join("modules").join(name).join("tests");
    let minimum = MacosAppConfig::load(app)?.minimum_os;
    let scratch = tempfile::tempdir().map_err(|e| e.to_string())?;
    let root = &scratch.path().canonicalize().map_err(|e| e.to_string())?;
    stage(root, &tests, module, &minimum)
        .map_err(|e| format!("Put Swift tests in {}: {e}", tests.display()))?;

    let sdk = sdk_tool("xcrun", &strings(&["--sdk", "macosx", "--show-sdk-path"]))
        .map_err(|e| e.to_string())?;
    let resources = root.join("Resources");
    fs::create_dir(&resources).map_err(|e| e.to_string())?;
    let ctx = local::Build {
        out: root,
        cache: root,
        resources: &resources,
        sdk: &sdk,
        sdk_name: "macosx",
        triple: &build::swift_target_triple(&minimum),
        has_exact_modules: false,
    };
    let links = packages.attach_tests(&ctx)?;
    let mut command = tool_command("xcrun");
    let report = root.join("tests.xml");
    command
        .current_dir(root)
        .env_remove(super::super::dev::DATA_DIR)
        .args(["swift", "test", "--disable-xctest", "--xunit-output"])
        .arg(&report)
        .args(["-Xswiftc", "-I", "-Xswiftc"])
        .arg(root);
    // SwiftPM takes the driver's import paths and the linker's inputs separately.
    let mut args = links.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-I" | "-Xcc" | "-F" | "-load-plugin-executable" => {
                let path = args.next().ok_or("Missing Swift import path")?;
                command.args(["-Xswiftc", arg, "-Xswiftc", path]);
                if arg == "-F" {
                    command.args(["-Xlinker", arg, "-Xlinker", path]);
                }
            }
            "-Xlinker" => {
                let value = args.next().ok_or("Missing linker argument")?;
                command.arg("-Xlinker");
                // SwiftPM loads a test bundle from its own build directory.
                if value == "@executable_path/../Frameworks" {
                    command.arg(root.join("Frameworks"));
                } else {
                    command.arg(value);
                }
            }
            _ => {
                command.args(["-Xlinker", arg]);
            }
        }
    }
    let output = command
        .output()
        .map_err(|e| format!("Run Swift Testing with Xcode: {e}"))?;
    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    )
    .replace(
        root.join("Tests/ProviderTests").to_string_lossy().as_ref(),
        &tests.to_string_lossy(),
    );
    if !output.status.success() {
        return Err(log);
    }
    // SwiftPM can exit successfully without discovering a single test.
    let xml = fs::read_to_string(report).map_err(|e| format!("Read Swift test results: {e}"))?;
    let count = xml.matches("<testcase ").count();
    if count == 0 {
        return Err(format!("Add a Swift @Test in {}.", tests.display()));
    }
    Ok(Outcome::new(
        json!({"package": package, "target": "macos", "tests": count, "files": []}),
        log,
    ))
}

fn stage(root: &Path, tests: &Path, module: &str, minimum: &str) -> std::io::Result<()> {
    let target = root.join("Tests/ProviderTests");
    fs::create_dir_all(&target)?;
    for file in fs::read_dir(tests)? {
        let file = file?;
        if file.path().extension().is_some_and(|ext| ext == "swift") {
            fs::copy(file.path(), target.join(file.file_name()))?;
        }
    }
    fs::write(
        root.join("Package.swift"),
        format!(
            r#"// swift-tools-version: 6.0
import PackageDescription
let package = Package(name: "Provider", platforms: [.macOS({minimum:?})],
                      targets: [.testTarget(name: "ProviderTests")])
"#
        ),
    )?;
    let (mut helper, _) = tempfile::Builder::new()
        .prefix("ExactModuleTest")
        .suffix(".swift")
        .tempfile_in(target)?
        .keep()?;
    write!(
        helper,
        r#"import ExactAppModules
import struct ExactModules.CallContext
import Foundation
import {module}

@MainActor func withModule(
  _ test: @MainActor (_ call: @MainActor (String, String) async throws -> Data) async throws -> Void
) async throws {{
  let context = ExactModuleContext()
  let provider = {module}Provider().init(context: context)
  defer {{
    context.close()
    provider.destroy()
  }}
  var request: UInt64 = 0
  try await test {{ name, json in
    request += 1
    let call = CallContext(sessionId: 1, generation: 1, owner: 1, requestId: request,
                           origin: .app, userActivation: false, foreground: true)
    return try await {module}Invoke(provider, name, call, Data(json.utf8))
  }}
}}
"#
    )
}
