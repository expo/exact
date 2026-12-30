#![cfg(unix)]

use exact_plan::Value;
use exact_web_bake::{Module, Work};
use std::{
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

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

    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/web-fixture/data");
    fs::copy(fixture.join("app.rust.json"), app.join("app.json")).unwrap();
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
    fs::copy(fixture.join("rust/src/lib.rs"), app.join("rust/src/lib.rs")).unwrap();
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
fn caltrain_builds_schedule_and_widget_queries_in_one_portable_module() {
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/caltrain");
    let target = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    accepted(
        Command::new(env!("CARGO_BIN_EXE_exact-web-bake"))
            .env("CARGO_TARGET_DIR", target.path())
            .arg("build")
            .arg(&app)
            .arg("caltrain-logic")
            .args([
                "defaultLocation",
                "station",
                "board",
                "nearest",
                "stations",
                "search",
                "nextTrains",
            ])
            .output()
            .unwrap(),
    );
    let release = target.path().join("wasm32-unknown-unknown/release");
    let modules: Vec<_> = fs::read_dir(release)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "wasm"))
        .collect();
    assert_eq!(modules.len(), 1);
    let work = Work::default();
    let module = Module::compile(&fs::read(&modules[0]).unwrap(), &work).unwrap();
    let call = |source: &str, args| {
        let request = Value::record(vec![Value::str(source), Value::list(args)]).to_bytes();
        let mut batch = module.batch(&work);
        let answer = batch.evaluate(&request).unwrap();
        batch.finish().unwrap();
        Value::from_bytes(&answer).unwrap()
    };
    let location = call("defaultLocation", vec![]);
    assert_eq!(
        location,
        Value::record(vec![Value::Number(37.3947), Value::Number(-122.0763)])
    );
    let mv = Value::str("mv");
    let station = call("station", vec![mv.clone(), location.clone()]);
    assert_eq!(
        station,
        Value::record(vec![
            mv.clone(),
            Value::str("Mountain View"),
            Value::Number(4.),
            Value::Number(0.)
        ])
    );
    assert_eq!(
        call("nearest", vec![location.clone(), Value::Number(1.)]),
        Value::list(vec![station.clone()])
    );
    assert_eq!(
        call("search", vec![Value::str("VIEW"), location.clone()]),
        Value::list(vec![station])
    );
    assert!(matches!(call("stations", vec![location]), Value::List(rows) if rows.len() == 9));

    let first = 1_787_890_080_000.;
    let north = Value::str("north");
    let Value::List(board) = call(
        "board",
        vec![mv.clone(), north.clone(), Value::Number(first)],
    ) else {
        panic!("expected departures")
    };
    assert_eq!(
        board[0],
        Value::record(vec![
            Value::str("mv-north-101"),
            Value::Number(101.),
            Value::str("Local"),
            Value::str("San Francisco"),
            Value::Number(first)
        ])
    );
    assert_eq!(
        call("board", vec![mv, north, Value::Number(first + 1.)]),
        Value::list(board[1..].to_vec())
    );
    let Value::List(timeline) = call("nextTrains", vec![Value::Number(first)]) else {
        panic!("expected timeline")
    };
    assert_eq!(timeline.len(), 20);
    assert_eq!(
        timeline[0],
        Value::record(vec![
            Value::Number(first),
            Value::record(vec![
                Value::str("Mountain View"),
                Value::list(board[..2].to_vec())
            ])
        ])
    );
    caltrain_session(&app, module);
}

fn caltrain_session(app: &Path, module: Module) {
    use exact_core_engine::CoreEngine;
    use exact_data_seam::{DataError, DataSource};
    use exact_engine_api::{Answered, Engine, Event, Question, Verdict};

    let compiled =
        contract::compile_path_ported_for_target(&app.join("app.contract"), "ios").unwrap();
    let contract::PortCompiled::Ordinary(plan, _) = compiled else {
        panic!("expected the Caltrain app")
    };
    let mut queries = module.resource_queries(&plan);
    // The host answers `exactTime`; the module must not.
    assert!(matches!(
        queries.query("exactTime", &[]),
        Err(DataError::UnknownSource(_))
    ));
    for name in ["board", "nextTrains"] {
        assert!(matches!(
            queries.query(name, &[]),
            Err(DataError::Interface(_))
        ));
    }
    let mut inputs = caltrain::host_inputs();
    inputs.column = exact_core_plan::StyleColumn::Ios;
    let mut engine = CoreEngine::new(plan, 1, inputs).unwrap();
    engine.open("/").unwrap();
    assert!(caltrain::drain_calls(&mut engine, &mut queries) > 0);
    caltrain::present(&mut engine);
    let node = |engine: &mut CoreEngine, id: &str| {
        let Ok(Answered::Node(Some(node))) = engine.sync(Question::Find { test_id: id.into() })
        else {
            panic!("missing {id}")
        };
        node
    };
    for id in ["change-station", "station-sf"] {
        let node = node(&mut engine, id);
        assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
        assert_eq!(engine.run(), Verdict::Accepted);
        caltrain::drain_calls(&mut engine, &mut queries);
        caltrain::present(&mut engine);
    }
    for (id, expected) in [
        ("station-name", "San Francisco"),
        ("board-north", "No more trains today"),
    ] {
        let node = node(&mut engine, id);
        let Ok(Answered::Texts(texts)) = engine.sync(Question::Text { node }) else {
            panic!("missing {id} text")
        };
        assert!(texts.iter().any(|text| text == expected), "{texts:?}");
    }
    let mut south = 0;
    engine.test_identifiers(None, |_, _, id| {
        south += usize::from(id.starts_with("dep-sf-south"));
    });
    assert!(south > 3);
}

#[test]
fn duo_lab_prepares_fixed_answers_without_a_linux_view() {
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/duo-lab");
    let output = Command::new(env!("CARGO_BIN_EXE_exact-web-bake"))
        .arg("snapshot")
        .arg(&app)
        .output()
        .unwrap();
    let prepared: serde_json::Value = serde_json::from_slice(&accepted(output)).unwrap();
    let saved: serde_json::Value =
        serde_json::from_slice(&fs::read(app.join("rust/answers.json")).unwrap()).unwrap();
    for field in ["inputs", "calls"] {
        assert_eq!(prepared[1][field], saved[1][field], "{field}");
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
