//! Report a bad method call at its source through the native build and the CLI.
use std::{fs, process::Command};

fn missing_method(host: &str, source: &str, text: &str) {
    let app = tempfile::tempdir().unwrap();
    let root = app.path();
    let file = format!("modules/reader/{source}");
    fs::create_dir_all(root.join(&file).parent().unwrap()).unwrap();
    fs::write(root.join(&file), text).unwrap();
    let fixture = exact_diag::catalog::find("build.module-error").unwrap();
    for input in fixture
        .input
        .iter()
        .filter(|f| f.path.ends_with(".contract"))
    {
        fs::write(root.join(input.path), input.bytes).unwrap();
    }

    for verb in ["build", "dev"] {
        if (host, verb) == ("android", "dev") {
            continue;
        }
        let mut manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../../../diag/fixtures/build.module-error/input/app.json"
        ))
        .unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_exact"));
        command.current_dir(root).args([verb, host, "--json"]);
        if verb == "dev" {
            command.arg("--once");
        } else if host == "ios" {
            // Select the standalone link in a checkout without a host pack.
            manifest["frame_health"] = serde_json::json!({"mode":"core"});
            manifest["host"] = serde_json::json!({"ios":{"minimumOS":"18.0"}});
            command.args(["--sdk", "simulator"]);
        }
        fs::write(root.join("app.json"), manifest.to_string()).unwrap();
        let output = command.output().unwrap();
        let envelope: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let finding = &envelope["findings"][0];
        assert_eq!(output.status.code(), Some(1), "{verb} {host}: {envelope}");
        assert_eq!(finding["id"], "build.module-error", "{envelope}");
        let at = text.find("missingMethod").unwrap();
        let range = exact_diag::Range::in_text(&file, text, at, at);
        assert_eq!(finding["range"], serde_json::json!(range));
        assert!(finding["message"]
            .as_str()
            .unwrap()
            .contains("missingMethod"));
    }
}

#[cfg(target_os = "macos")]
const SWIFT: &str =
    include_str!("../../../diag/fixtures/build.module-error/input/modules/reader/ios/Reader.swift");

#[cfg(target_os = "macos")]
#[test]
#[ignore = "requires Xcode and an available simulator selected by EXACT_SIM"]
fn ios() {
    missing_method("ios", "ios/Reader.swift", SWIFT);
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "requires Xcode"]
fn macos() {
    missing_method("macos", "macos/Reader.swift", SWIFT);
}

#[cfg(unix)]
#[test]
#[ignore = "requires the Android SDK, NDK, JDK and Kotlin"]
fn android() {
    missing_method(
        "android",
        "android/Reader.kt",
        r#"package exact.local.reader

import exact.android.ExactModuleContext

suspend fun normalize(context: ExactModuleContext, value: String): String =
    value.missingMethod()
"#,
    );
}

#[test]
#[ignore = "requires the native host build tools"]
fn rust_provider() {
    missing_method(
        std::env::consts::OS,
        "rust/lib.rs",
        r#"use super::api::{Context, NormalizeArgs, Operations};

#[derive(Default)]
pub struct Provider;
impl Operations for Provider {
    fn normalize(&mut self, _: &Context, args: NormalizeArgs) -> Result<String, String> {
        Ok(args.value.missingMethod())
    }
}
"#,
    );
}

#[test]
fn only_authored_positions_are_module_findings() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    let text = "let name = \"𝄞\"\n\"𝄞\".missingMethod()\n";
    let at = text.find("missingMethod").unwrap();
    for (source, reported, column) in [
        ("ios/Reader.swift", "modules/reader/ios/Reader.swift", 8),
        (
            "android/Reader.kt",
            ".exact-nv-stage.123/src/provider_reader/Reader.kt",
            6,
        ),
        ("rust/lib.rs", "modules/reader/rust/lib.rs", 5),
    ] {
        let file = format!("modules/reader/{source}");
        let path = app.join(&file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        let diagnose = |place: &str| {
            let log = format!("{place}:2:{column}: error: missing method");
            exact_cli::module_error(&app, &log, ["exact", "build"]).unwrap()
        };
        let d = diagnose(reported);
        assert_eq!(
            d.range,
            Some(exact_diag::Range::in_text(file, text, at, at))
        );
        let outside = dir.path().join("generated").join(source);
        fs::create_dir_all(outside.parent().unwrap()).unwrap();
        fs::copy(&path, &outside).unwrap();
        let d = diagnose(outside.to_str().unwrap());
        assert_eq!(d.id, "cli.internal");
        assert_eq!(exact_op::Verdict::of(&[d], false).exit_code(), 4);
    }
}
