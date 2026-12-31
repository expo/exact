//! Swift and Kotlin capability suite and guide verification tests (LLP 1279 D1, D4, D6).

use exact_library_build::Language;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("cli is one level under repository root")
        .to_path_buf()
}

fn exact(args: &[&str], cwd: &Path) -> exact_op::Envelope {
    let owned: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    exact_cli::run(&owned, cwd)
}

fn assert_all_tests_passed(env: &exact_op::Envelope, label: &str) {
    assert_eq!(
        env.exit_code,
        0,
        "{label}: expected exit 0, got {}:\n{}",
        env.exit_code,
        serde_json::to_string_pretty(env).unwrap_or_default()
    );
    let tests = env.result["tests"]
        .as_array()
        .unwrap_or_else(|| panic!("{label}: missing result.tests: {}", env.result));
    assert!(!tests.is_empty(), "{label}: ran 0 tests");
    for row in tests {
        assert!(
            row.get("unknown").is_none(),
            "{label}: test {} was unknown: {row}",
            row["name"]
        );
        let failed = row["failures"].as_array().map_or(0, Vec::len);
        assert_eq!(failed, 0, "{label}: test {} failed: {row}", row["name"]);
    }
}

/// Extracts named fenced code blocks (` ```lang filename `) from the section starting at `heading`
/// up to the next `## ` heading in a markdown guide page.
fn extract_section_files(doc: &str, heading: &str) -> BTreeMap<String, String> {
    let mut in_section = false;
    let mut current_file: Option<String> = None;
    let mut buf = String::new();
    let mut files = BTreeMap::new();
    for line in doc.lines() {
        if let Some(ref fname) = current_file {
            if line.trim_end() == "```" {
                files.insert(fname.clone(), std::mem::take(&mut buf));
                current_file = None;
            } else {
                buf.push_str(line);
                buf.push('\n');
            }
            continue;
        }
        if line == heading {
            in_section = true;
            continue;
        }
        if in_section && line.starts_with("## ") {
            break;
        }
        if in_section {
            if let Some(rest) = line.strip_prefix("```") {
                let parts: Vec<&str> = rest.split_whitespace().collect();
                if parts.len() >= 2 {
                    current_file = Some(parts[1].to_owned());
                    buf.clear();
                }
            }
        }
    }
    files
}

fn write_files(dir: &Path, files: &BTreeMap<String, String>, required: &[&str]) {
    for &name in required {
        let body = files
            .get(name)
            .unwrap_or_else(|| panic!("guide section missing fenced block `{name}`"));
        fs::write(dir.join(name), body).unwrap();
    }
}

#[test]
#[ignore = "compiles app.swift and app.kt across all 7 capability suite rows in hostless and Chrome exact test"]
fn swift_and_kotlin_suite_rows_pass_hostless_and_web() {
    crate::app_code_suite::run_suite_for_languages(&["swift", "kotlin"]);
}

#[test]
fn swift_guide_examples_compile_and_pass_hostless() {
    if !exact_library_build::test_compiler(Language::Swift) {
        return;
    }
    let doc = fs::read_to_string(repo_root().join("docs/site/pages/swift.md")).unwrap();

    // 1. Checked `Trips` example from `docs/site/pages/swift.md`.
    let trips_files = extract_section_files(&doc, "## Write a function");
    let trips_dir = tempfile::tempdir().unwrap();
    write_files(
        trips_dir.path(),
        &trips_files,
        &["app.json", "app.contract", "app.swift", "app.test.contract"],
    );
    let trips_env = exact(
        &["test", trips_dir.path().to_str().unwrap()],
        trips_dir.path(),
    );
    assert_all_tests_passed(&trips_env, "swift.md Trips (hostless)");

    // 2. Checked `Orders` direct-function + `app.ts` example from `docs/site/pages/swift.md`.
    let orders_files = extract_section_files(&doc, "## Call Swift from TypeScript");
    let orders_dir = tempfile::tempdir().unwrap();
    write_files(
        orders_dir.path(),
        &orders_files,
        &["app.json", "app.contract", "app.swift", "app.ts"],
    );
    fs::write(
        orders_dir.path().join("app.test.contract"),
        "test \"Direct Swift function computes order total\":\n  expect text \"report\" == \"2 orders, 55\"\n",
    )
    .unwrap();
    let orders_env = exact(
        &["test", orders_dir.path().to_str().unwrap()],
        orders_dir.path(),
    );
    assert_all_tests_passed(&orders_env, "swift.md Orders direct (hostless)");
}

#[test]
fn kotlin_guide_examples_compile_and_pass_hostless_and_web() {
    if !exact_library_build::test_compiler(Language::Kotlin) {
        return;
    }
    let doc = fs::read_to_string(repo_root().join("docs/site/pages/kotlin.md")).unwrap();

    // 1. Checked `Trips` example from `docs/site/pages/kotlin.md` (hostless JVM + Chrome Wasm).
    let trips_files = extract_section_files(&doc, "## Write a function");
    let trips_dir = tempfile::tempdir().unwrap();
    write_files(
        trips_dir.path(),
        &trips_files,
        &["app.json", "app.contract", "app.kt", "app.test.contract"],
    );
    let trips_hostless = exact(
        &["test", trips_dir.path().to_str().unwrap()],
        trips_dir.path(),
    );
    assert_all_tests_passed(&trips_hostless, "kotlin.md Trips (hostless JVM)");

    let trips_web = exact(
        &["test", "web", trips_dir.path().to_str().unwrap()],
        trips_dir.path(),
    );
    assert_all_tests_passed(&trips_web, "kotlin.md Trips (web Chrome)");

    // 2. Checked `Orders` direct-function + `app.ts` example from `docs/site/pages/kotlin.md`.
    let orders_files = extract_section_files(&doc, "## Call Kotlin from TypeScript");
    let orders_dir = tempfile::tempdir().unwrap();
    write_files(
        orders_dir.path(),
        &orders_files,
        &["app.json", "app.contract", "app.kt", "app.ts"],
    );
    fs::write(
        orders_dir.path().join("app.test.contract"),
        "test \"Direct Kotlin function computes order total\":\n  expect text \"report\" == \"2 orders, 55\"\n",
    )
    .unwrap();
    let orders_hostless = exact(
        &["test", orders_dir.path().to_str().unwrap()],
        orders_dir.path(),
    );
    assert_all_tests_passed(&orders_hostless, "kotlin.md Orders direct (hostless JVM)");

    let orders_web = exact(
        &["test", "web", orders_dir.path().to_str().unwrap()],
        orders_dir.path(),
    );
    assert_all_tests_passed(&orders_web, "kotlin.md Orders direct (web Chrome)");
}

#[test]
fn direct_unit_and_string_returns_work_for_rust_c_swift_kotlin() {
    let app_json = r#"{"app":{"id":"dev.exact.direct.unitstr","name":"DirectUnitStr"}}"#;
    let contract = r#"component App:
  resource report = report() as shape string else empty()
  view:
    text report testId="report"
"#;
    let app_ts = r#"import { ping, greet, checkErr } from "exact:app";

export function report(): string {
  const u = ping(3);
  const g1 = greet("héllo");
  const g2 = greet("");
  let caught = false;
  try {
    checkErr(-1);
  } catch {
    caught = true;
  }
  return `${typeof u}|${g1}|${g2.length}|${caught}`;
}
"#;
    let test_contract = r#"test "direct void and string returns":
  expect text "report" == "undefined|hi:héllo|0|true"
"#;

    let rust_src = r#"exact_app::export!(direct: ping, greet, checkErr);

fn ping(_n: f64) {}

fn greet(name: &str) -> String {
    if name.is_empty() {
        String::new()
    } else {
        format!("hi:{name}")
    }
}

fn checkErr(x: f64) -> Result<(), i32> {
    if x < 0.0 { Err(7) } else { Ok(()) }
}
"#;

    let c_src = r#"#include "exact_types.h"

static char g_buf[128];

void ping(double n) { (void)n; }

exact_str greet(exact_str name) {
    if (name.len == 0) {
        exact_str empty = { "", 0 };
        return empty;
    }
    g_buf[0] = 'h';
    g_buf[1] = 'i';
    g_buf[2] = ':';
    size_t copy = name.len < sizeof(g_buf) - 3 ? name.len : sizeof(g_buf) - 3;
    for (size_t i = 0; i < copy; i++) {
        g_buf[3 + i] = name.data[i];
    }
    exact_str out = { g_buf, 3 + copy };
    return out;
}

int32_t checkErr(double x) {
    return x < 0.0 ? 7 : 0;
}

EXACT_EXPORT_DIRECT(ping, greet, checkErr);
"#;

    let swift_src = r#"import ExactApp

func ping(_ n: Double) {}

func greet(_ name: String) -> String {
  name.isEmpty ? "" : "hi:\(name)"
}

func checkErr(_ x: Double) throws {
  if x < 0.0 { throw DirectError(7) }
}

let exactApp = exactExport(direct: "ping", "greet", "checkErr")
"#;

    let kotlin_src = r#"import exact.app.*

fun ping(n: Double) {}

fun greet(name: String): String = if (name.isEmpty()) "" else "hi:$name"

fun checkErr(x: Double) {
    if (x < 0.0) throw DirectError(7)
}

val exactApp = exactExport(direct = listOf("ping", "greet", "checkErr"))
"#;

    let cases: &[(&str, Language, &str, bool)] = &[
        ("rust", Language::Rust, rust_src, true),
        ("c", Language::C, c_src, true),
        ("swift", Language::Swift, swift_src, false),
        ("kotlin", Language::Kotlin, kotlin_src, true),
    ];

    for &(label, lang, src, run_web) in cases {
        if !exact_library_build::test_compiler(lang) {
            continue;
        }
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("app.json"), app_json).unwrap();
        fs::write(dir.path().join("app.contract"), contract).unwrap();
        fs::write(dir.path().join("app.ts"), app_ts).unwrap();
        fs::write(dir.path().join("app.test.contract"), test_contract).unwrap();
        fs::write(dir.path().join(lang.file_name()), src).unwrap();

        let hostless = exact(&["test", dir.path().to_str().unwrap()], dir.path());
        assert_all_tests_passed(&hostless, &format!("direct unit/string {label} (hostless)"));

        if run_web {
            let web = exact(&["test", "web", dir.path().to_str().unwrap()], dir.path());
            assert_all_tests_passed(&web, &format!("direct unit/string {label} (web)"));
        }
    }
}
