#![cfg(unix)]

use std::{
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

const APP_JSON: &str = r#"{
  "name": "Letter count",
  "app": { "id": "org.exact.fixture.data", "name": "Letter count" },
  "rust": { "module": { "package": "web-fixture-rust-data" } }
}
"#;
const LETTERS_RS: &str = r#"use exact_data_seam::{DataError, DataSource, Value};

struct Letters;

impl DataSource for Letters {
    fn query(&mut self, source: &str, args: &[Value]) -> Result<Value, DataError> {
        match source {
            "countLetters" => count(args, 97),
            "countOtherLetters" => count(args, 98),
            other => Err(DataError::UnknownSource(other.into())),
        }
    }
}

fn count(args: &[Value], unit: u16) -> Result<Value, DataError> {
    let text = match args {
        [text] => text.as_str(),
        _ => None,
    }
    .ok_or_else(|| DataError::BadArguments("expected one string".into()))?;
    Ok(Value::Number(
        text.encode_utf16().filter(|&value| value == unit).count() as f64,
    ))
}

exact_logic_abi::export!(Letters, Letters, stateless);
"#;

const PACKAGE: &str = "web-fixture-rust-data";
const NO_DATA: &str = "component App\n  view\n    main\n      text \"No data\"\n";
const DATA: &str = r#"component App
  resource answer = countOtherLetters("bb") as shape number
  view
    main
      text "${answer}"
"#;

fn command(app: &Path, target: &str) -> Command {
    let log = app.join("rustc.log");
    fs::write(&log, b"").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_exact-web-bake"));
    command
        .current_dir(app)
        .env("CARGO_TARGET_DIR", target)
        .env("RUSTC_WRAPPER", app.join("rustc-wrapper"))
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env("BAKE_TEST_LOG", log);
    command
}

fn plan(app: &Path, target: &str, input: &[u8]) -> Vec<u8> {
    let mut child = command(app, target)
        .arg("plan")
        .arg(app)
        .arg(PACKAGE)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let output = accepted(child.wait_with_output().unwrap());
    let mut parts = output.splitn(2, |byte| *byte == b'\n');
    let digest: String = serde_json::from_slice(parts.next().unwrap()).unwrap();
    assert_eq!(digest.len(), 64);
    let baked = exact_plan::Plan::decode(parts.next().unwrap()).unwrap();
    assert!(baked.resources.is_empty());
    output
}

fn accepted(output: Output) -> Vec<u8> {
    assert!(output.status.success(), "{output:?}");
    output.stdout
}

fn compilations(app: &Path) -> usize {
    fs::read_to_string(app.join("rustc.log"))
        .unwrap()
        .lines()
        .count()
}

fn generated_lock(target: &Path) -> PathBuf {
    let cache = target.join("exact-web-bake");
    let only_child = |directory: &Path| {
        let mut children = fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_dir());
        let child = children.next().unwrap();
        assert!(children.next().is_none(), "{directory:?}");
        child
    };
    only_child(&only_child(&cache)).join("Cargo.lock")
}

fn registry_pins(lock: &str) -> impl Iterator<Item = (&str, &str)> {
    lock.split("\n[[package]]\n")
        .filter_map(|package| package.split_once("\nchecksum = "))
        .map(|(identity, rest)| (identity, rest.lines().next().unwrap()))
}

#[test]
fn plan_after_build_reuses_cargo_and_matches_on_demand() {
    let target_tmp = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .canonicalize()
        .unwrap();
    let temp = tempfile::tempdir_in(target_tmp).unwrap();
    let app = temp.path();
    let wrapper = app.join("rustc-wrapper");
    fs::write(
        &wrapper,
        r#"#!/bin/sh
for arg do
    case "$arg" in --emit|--emit=*) printf 'rustc\n' >> "$BAKE_TEST_LOG"; break;; esac
done
exec "$@"
"#,
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();

    fs::write(app.join("app.json"), APP_JSON).unwrap();
    let contract_file = app.join("app.contract");
    fs::write(&contract_file, NO_DATA).unwrap();
    let build = || {
        accepted(
            command(app, "target")
                .arg("build")
                .arg(app)
                .output()
                .unwrap(),
        )
    };
    assert!(build().is_empty());
    assert_eq!(compilations(app), 0);
    assert!(!app.join("target").exists());

    fs::create_dir_all(app.join("rust/src")).unwrap();
    fs::write(
        app.join("rust/Cargo.toml"),
        r#"[workspace]
[package]
name = "web-fixture-rust-data"
version = "0.0.0"
edition = "2021"
[lib]
crate-type = ["cdylib"]
"#,
    )
    .unwrap();
    fs::write(app.join("rust/src/lib.rs"), LETTERS_RS).unwrap();
    fs::write(&contract_file, DATA).unwrap();
    assert!(build().is_empty(), "build must not publish a plan");
    let build_compilations = compilations(app);
    assert!(build_compilations > 0, "an empty target must compile");
    assert!(app.join("target/wasm32-unknown-unknown/release").is_dir());
    let lock = generated_lock(&app.join("target"));
    let resolution = fs::read_to_string(&lock).unwrap();
    let (_, checksum) = registry_pins(&resolution).next().unwrap();
    let stale = resolution.replacen(checksum, &format!("\"{}\"", "0".repeat(64)), 1);
    assert_ne!(stale, resolution);
    fs::write(&lock, stale).unwrap();
    let workspace =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock")).unwrap();

    for development in [false, true] {
        let input = contract::compile_path_mapped_with_omissions(&contract_file, development)
            .unwrap()
            .0
            .encode();
        let ordinary = plan(app, "on-demand-target", &input);
        if !development {
            assert!(compilations(app) > 0, "the cold plan must compile");
        }
        let warm = plan(app, "target", &input);
        assert_eq!(compilations(app), 0, "plan after build ran rustc --emit");
        let warm_lock = fs::read_to_string(&lock).unwrap();
        assert_eq!(
            warm_lock,
            fs::read_to_string(generated_lock(&app.join("on-demand-target"))).unwrap()
        );
        assert!(registry_pins(&warm_lock).next().is_some());
        for pin in registry_pins(&warm_lock) {
            assert!(
                registry_pins(&workspace).any(|entry| entry == pin),
                "{pin:?}"
            );
        }
        assert_eq!(
            warm, ordinary,
            "plan output changed for development={development}"
        );
        println!(
            "BAKE_CARGO_REUSE development={development} build={build_compilations} warm=0 bytes={}",
            warm.len()
        );
    }
}

#[test]
fn code_in_another_file_is_refused_by_module_name() {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let app = temp.path().join("app");
    fs::create_dir_all(app.join("rust/src")).unwrap();
    fs::write(
        app.join("rust/Cargo.toml"),
        r#"[workspace]
[package]
name = "split-data"
version = "0.0.0"
edition = "2021"
[lib]
crate-type = ["cdylib"]
"#,
    )
    .unwrap();
    let build = |items: &str, answer: &str, quiet: &str| {
        let source = format!(
            r#"use exact_data_seam::{{DataError, DataSource, Value}};
{items}
struct Data;
impl DataSource for Data {{
    fn query(&mut self, source: &str, args: &[Value]) -> Result<Value, DataError> {{
        match source {{
            "answer" => Ok(Value::Number({answer})),
            other => Err(DataError::UnknownSource(other.into())),
        }}
    }}
}}
exact_logic_abi::export!(Data, Data, stateless);
"#
        );
        fs::write(app.join("rust/src/lib.rs"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_exact-web-bake"))
            .env("CARGO_TARGET_DIR", temp.path().join("target"))
            .env("CARGO_TERM_COLOR", "always")
            .env("CARGO_TERM_QUIET", quiet)
            .arg("build")
            .arg(&app)
            .args(["split-data", "answer"])
            .output()
            .unwrap();
        (!output.status.success())
            .then(|| serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap())
    };

    assert_eq!(build("mod unused;", "1.0", "false"), None);
    for (items, answer, quiet) in [
        ("mod schedule;", "schedule::first()", "false"),
        // Quiet Cargo starts its output with the compiler's error.
        ("mod schedule;", "schedule::first()", "true"),
        ("mod schedule; use schedule::first;", "first()", "false"),
        ("mod schedule; use self::schedule::*;", "first()", "false"),
        (
            "mod schedule; mod board { pub fn first() -> f64 { super::schedule::first() } }",
            "board::first()",
            "false",
        ),
        (
            "mod board { mod schedule; pub fn first() -> f64 { schedule::first() } }",
            "board::first()",
            "false",
        ),
    ] {
        let error = build(items, answer, quiet).expect("a missing module was built");
        assert_eq!(error["id"], "web.rust-bake-dispatch", "{items}: {error}");
        let detail = error["detail"].as_str().unwrap();
        assert!(
            detail.contains("module `schedule`") && detail.contains("into rust/src/lib.rs"),
            "{items}: {detail}"
        );
    }

    // A path that does not lead to the declared module keeps the compiler's own error.
    for path in ["absent", "std::collections::unused"] {
        let error = build("mod unused;", &format!("{path}::first()"), "false").unwrap();
        assert_eq!(error["id"], "web.rust-bake-build", "{path}: {error}");
        let name = path.rsplit("::").next().unwrap();
        assert!(error["detail"].as_str().unwrap().contains(name));
    }
}
