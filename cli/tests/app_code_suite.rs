//! Unified cross-language capability suite and hostless compiled app-code tests
//! (LLP 1279.000 D1, D6).
//!
//! Driven directly by `app-library/tables/capabilities.toml`:
//! - Verifies every `suite = true` row has all required programs and no orphan files exist.
//! - Runs every `works` cell in `exact test` (hostless) and `exact test web` against the same
//!   unchanged `app.test.contract`.
//! - Verifies every `gap` cell still fails so closed gaps are never forgotten.
//! - Verifies each suite row catches seeded mistakes (W1).
//! - Covers hostless `exact test` with `app.rs`, `app.c`, `app.swift`, coexistence with `app.ts`,
//!   direct functions (`exact:app` / `exact:table`), HTTP fixtures, reload/sign-out/drop/end-of-test
//!   closing, shared `exact check` build folder caching, and refusal messages.

use exact_library_build::{capabilities, Host};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const SUITE_LANGUAGES: &[&str] = &["ts", "rust", "c"];
const SHARED_FILES: &[&str] = &["app.json", "app.contract", "app.test.contract"];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("cli crate sits directly under repository root")
        .to_path_buf()
}

fn suite_root() -> PathBuf {
    repo_root().join("app-library/suite")
}

fn lang_file(id: &str) -> &'static str {
    capabilities::LANGUAGES
        .iter()
        .find(|l| l.id == id)
        .unwrap_or_else(|| panic!("unknown language `{id}` in capabilities.toml"))
        .file
}

fn exact(args: &[&str], cwd: &Path) -> exact_op::Envelope {
    let owned: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    exact_cli::run(&owned, cwd)
}

/// Checks that `dir` matches `app-library/tables/capabilities.toml`: every suite capability cell
/// has its program file, and every folder and program file in `dir` belongs to a table cell.
fn check_suite_layout(dir: &Path) -> Result<(), String> {
    let expected_caps: BTreeSet<&str> = capabilities::CAPABILITIES
        .iter()
        .filter(|cap| cap.suite)
        .map(|cap| cap.id)
        .collect();

    let mut actual_caps = BTreeSet::new();
    let entries = fs::read_dir(dir).map_err(|e| format!("read {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.path().is_dir() {
            actual_caps.insert(name);
        } else {
            return Err(format!(
                "unexpected file `{name}` at top level of suite directory {}",
                dir.display()
            ));
        }
    }

    for cap in &expected_caps {
        if !actual_caps.contains(*cap) {
            return Err(format!(
                "capability `{cap}` has suite = true in capabilities.toml, but {}/{cap} is missing",
                dir.display()
            ));
        }
    }
    for cap in &actual_caps {
        if !expected_caps.contains(cap.as_str()) {
            return Err(format!(
                "suite directory `{cap}` has no suite = true capability row in capabilities.toml"
            ));
        }
    }

    let expected_lang_files: BTreeSet<&str> =
        SUITE_LANGUAGES.iter().map(|id| lang_file(id)).collect();
    let mut allowed_files: BTreeSet<&str> = SHARED_FILES.iter().copied().collect();
    allowed_files.extend(expected_lang_files.iter().copied());

    for cap in &expected_caps {
        let cap_dir = dir.join(cap);
        for shared in SHARED_FILES {
            if !cap_dir.join(shared).is_file() {
                return Err(format!("suite `{cap}` is missing `{shared}`"));
            }
        }
        for &lang in SUITE_LANGUAGES {
            let file = lang_file(lang);
            if !cap_dir.join(file).is_file() {
                return Err(format!(
                    "capability `{cap}` language `{lang}` has no program `{file}` in {}",
                    cap_dir.display()
                ));
            }
        }
        let mut seen = BTreeSet::new();
        for entry in fs::read_dir(&cap_dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_dir() {
                return Err(format!("unexpected subdirectory `{cap}/{name}` in suite"));
            }
            seen.insert(name);
        }
        for file in seen {
            if !allowed_files.contains(file.as_str()) {
                return Err(format!(
                    "suite program `{cap}/{file}` has no matching cell in capabilities.toml"
                ));
            }
        }
    }
    Ok(())
}

/// Stages one `(capability, language)` cell into an isolated temporary folder by explicit file
/// names (never directory iteration order).
fn stage_cell(cap: &str, lang: &str) -> tempfile::TempDir {
    let src = suite_root().join(cap);
    let tmp = tempfile::tempdir().unwrap();
    for name in SHARED_FILES {
        fs::copy(src.join(name), tmp.path().join(name))
            .unwrap_or_else(|e| panic!("copy {cap}/{name}: {e}"));
    }
    let file = lang_file(lang);
    fs::copy(src.join(file), tmp.path().join(file))
        .unwrap_or_else(|e| panic!("copy {cap}/{file}: {e}"));
    tmp
}

fn run_cell(dir: &Path, runner: &str) -> exact_op::Envelope {
    match runner {
        "hostless" => exact(&["test"], dir),
        "web" => exact(&["test", "web"], dir),
        other => panic!("unknown suite runner `{other}` in capabilities.toml"),
    }
}

fn assert_all_tests_passed(env: &exact_op::Envelope, label: &str) {
    assert_eq!(
        env.exit_code, 0,
        "{label} failed (exit {}):\n{}\n{:?}",
        env.exit_code, env.text, env.findings
    );
    assert!(
        env.findings.is_empty(),
        "{label} had findings: {:?}",
        env.findings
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

#[test]
fn capability_suite_matches_table_and_has_no_missing_or_orphan_programs() {
    check_suite_layout(&suite_root()).expect("suite layout matches capabilities.toml");
}

#[test]
fn seeded_suite_completeness_refuses_missing_and_orphan_programs() {
    let copy_suite = || {
        let tmp = tempfile::tempdir().unwrap();
        for cap in capabilities::CAPABILITIES.iter().filter(|c| c.suite) {
            let dst = tmp.path().join(cap.id);
            fs::create_dir_all(&dst).unwrap();
            let src = suite_root().join(cap.id);
            for name in SHARED_FILES {
                fs::copy(src.join(name), dst.join(name)).unwrap();
            }
            for &lang in SUITE_LANGUAGES {
                let file = lang_file(lang);
                fs::copy(src.join(file), dst.join(file)).unwrap();
            }
        }
        tmp
    };

    // Seed 1: missing program for a table cell.
    let missing = copy_suite();
    fs::remove_file(missing.path().join("resource/app.c")).unwrap();
    let err = check_suite_layout(missing.path()).unwrap_err();
    assert!(err.contains("resource") && err.contains("app.c"), "{err}");

    // Seed 2: orphan program with no cell in the table.
    let orphan = copy_suite();
    fs::write(orphan.path().join("resource/app.py"), "# orphan\n").unwrap();
    let err = check_suite_layout(orphan.path()).unwrap_err();
    assert!(
        err.contains("app.py") && err.contains("no matching cell"),
        "{err}"
    );

    // Seed 3: orphan capability folder with no suite = true row.
    let extra = copy_suite();
    fs::create_dir_all(extra.path().join("unknown_cap")).unwrap();
    let err = check_suite_layout(extra.path()).unwrap_err();
    assert!(err.contains("unknown_cap"), "{err}");
}

#[test]
#[ignore = "compiles app code and runs browser suite; scheduled by app-library-suite"]
fn unified_suite_runs_every_works_cell_and_verifies_every_gap_still_fails() {
    check_suite_layout(&suite_root()).unwrap();
    let suite_hosts: Vec<Host> = Host::ALL
        .iter()
        .copied()
        .filter(|h| h.suite_runner().is_some())
        .collect();
    assert!(!suite_hosts.is_empty());

    let mut works_ran = 0usize;
    let mut gaps_checked = 0usize;

    for cap in capabilities::CAPABILITIES.iter().filter(|c| c.suite) {
        for &lang in SUITE_LANGUAGES {
            let staged = stage_cell(cap.id, lang);
            for &host in &suite_hosts {
                let runner = host.suite_runner().unwrap();
                let cell = capabilities::cell(cap.id, lang, host)
                    .unwrap_or_else(|| panic!("missing cell {}.{}.{}", cap.id, lang, host.id()));
                let label = format!("{}/{}/{}", cap.id, lang, host.id());
                let env = run_cell(staged.path(), runner);
                match cell.status {
                    capabilities::CellStatus::Works => {
                        assert_all_tests_passed(&env, &label);
                        works_ran += 1;
                    }
                    capabilities::CellStatus::Gap { date, reason } => {
                        assert_ne!(
                            env.exit_code, 0,
                            "gap cell {label} (recorded {date}: {reason}) unexpectedly passed! \
                             Update app-library/tables/capabilities.toml."
                        );
                        gaps_checked += 1;
                    }
                    capabilities::CellStatus::Refused { .. } => {
                        assert_ne!(env.exit_code, 0, "refused cell {label} unexpectedly passed");
                    }
                }
            }
        }
    }

    assert_eq!(
        works_ran, 20,
        "expected 20 passing works cells across 4 rows x 3 langs x 2 hosts"
    );
    assert_eq!(
        gaps_checked, 4,
        "expected 4 verified app.ts gap cells (concurrent & http x hostless & web)"
    );
}

#[test]
#[ignore = "compiles app code to verify seeded suite failures; scheduled by app-library-suite"]
fn seeded_mistakes_fail_each_suite_row() {
    let cases: &[(&str, &str, &str, &str)] = &[
        ("resource", "rust", "hello:{key}", "wrong:{key}"),
        ("resource", "rust", "E_REFUSED", "E_OTHER"),
        ("resource", "ts", "\"hello:\"", "\"wrong:\""),
        ("action", "rust", "saved:{item}", "wrong:{item}"),
        ("action", "rust", "E_REFUSED", "E_OTHER"),
        ("action", "c", "\"saved:\"", "\"wrong:\""),
        ("concurrent", "rust", "fast:{}", "blocked:{}"),
        ("concurrent", "rust", "E_REFUSED", "E_OTHER"),
        ("http", "rust", "X-Client", "X-Wrong"),
        (
            "http",
            "rust",
            "https://denied.example.test/nope",
            "https://api.example.test/profile",
        ),
    ];
    for &(cap, lang, from, to) in cases {
        let staged = stage_cell(cap, lang);
        let file = staged.path().join(lang_file(lang));
        let orig = fs::read_to_string(&file).unwrap();
        assert!(
            orig.contains(from),
            "seed needle `{from}` not found in {cap}/{}",
            lang_file(lang)
        );
        fs::write(&file, orig.replacen(from, to, 1)).unwrap();
        let env = run_cell(staged.path(), "hostless");
        assert_ne!(
            env.exit_code, 0,
            "seeded mistake {cap}/{lang} ({from} -> {to}) was not caught by app.test.contract!"
        );
    }
}

#[test]
#[ignore = "compiles app.rs and app.swift for hostless exact test; scheduled by app-library-suite"]
fn hostless_compiled_app_code_features_direct_caching_and_refusals() {
    // 1. Coexistence (app.rs + app.ts) + direct functions (exact:app + exact:table), both with a
    //    compiled source and direct-only.
    let mixed = tempfile::tempdir().unwrap();
    fs::write(
        mixed.path().join("app.json"),
        r#"{"app":{"id":"dev.exact.test.direct","name":"Direct"}}"#,
    )
    .unwrap();
    fs::write(
        mixed.path().join("app.contract"),
        r#"type Order = { price: number, active: bool }

component App:
  resource fromRust = greeting() as shape string else empty()
  resource fromTs = total() as shape number else empty()
  view:
    column:
      text fromRust testId="rust"
      text `${fromTs}` testId="ts"
"#,
    )
    .unwrap();
    fs::write(
        mixed.path().join("app.rs"),
        r#"use exact_app::{Error, Rows};
use exact_types::Order;

#[derive(Default)]
struct Mixed;

exact_app::export!(Mixed: greeting; sum_active);

impl Mixed {
    async fn greeting(&self) -> Result<String, Error> {
        Ok("from-rs".into())
    }
}

fn sum_active(orders: Rows<'_, Order>, min_price: f64) -> f64 {
    orders
        .iter()
        .filter(|o| o.active() && o.price() >= min_price)
        .map(|o| o.price())
        .sum()
}
"#,
    )
    .unwrap();
    fs::write(
        mixed.path().join("app.ts"),
        r#"import { sum_active } from "exact:app";
import { table } from "exact:table";

export function total(): number {
  const rows = table.Order([
    { price: 12, active: true },
    { price: 4, active: true },
    { price: 20, active: false },
    { price: 18, active: true },
  ]);
  return sum_active(rows, 10);
}
"#,
    )
    .unwrap();
    fs::write(
        mixed.path().join("app.test.contract"),
        r#"test "coexistence and direct functions":
  expect text "rust" == "from-rs"
  expect text "ts" == "30"
"#,
    )
    .unwrap();
    let out = exact(&["test"], mixed.path());
    assert_all_tests_passed(&out, "coexistence + direct");

    // 2. HTTP fixtures (answer, fail, pass, defer/release, unanswered naming method+URL),
    //    reload reset, Drop on cancelled call, end-of-test fresh state, and shared check cache.
    let http_dir = tempfile::tempdir().unwrap();
    fs::write(
        http_dir.path().join("app.json"),
        r#"{"app":{"id":"dev.exact.test.http","name":"HttpFull"},"grants":["net.fetch https://api.example.test"]}"#,
    )
    .unwrap();
    fs::write(
        http_dir.path().join("app.contract"),
        r#"component App:
  state open = false
  resource slow = slow() when open as shape string else empty()
  mutation pinged as shape string
  mutation saved as shape string
  action toggle:
    open = !open
  action ping:
    send pinged = ping()
  action save(kind: string):
    send saved = saveItem(kind)
  view:
    column:
      text slow testId="slow"
      text match pinged { case some(v) => v, case none => "none" } testId="pinged"
      text match saved { case some(v) => v, case none => "none" } testId="saved"
      if failed(saved):
        text "Save failed" testId="save-failed"
      button "Toggle" press=toggle testId="toggle"
      button "Ping" press=ping testId="ping"
      button "Save" press=save("ok") testId="save"
      button "Missing" press=save("missing") testId="missing"
"#,
    )
    .unwrap();
    let make_app_rs = |tag: &str| {
        format!(
            r#"use exact_app::{{http, Error, State}};

#[derive(Default)]
struct Full {{
    seen: State<u32>,
    dropped: State<u32>,
}}

struct DropGuard<'a>(&'a State<u32>, bool);
impl Drop for DropGuard<'_> {{
    fn drop(&mut self) {{
        if !self.1 {{
            self.0.set(self.0.get() + 1);
        }}
    }}
}}

exact_app::export!(Full: slow, ping, saveItem);

impl Full {{
    async fn slow(&self) -> Result<String, Error> {{
        let mut guard = DropGuard(&self.dropped, false);
        let reply = http::get("https://api.example.test/slow").send().await?;
        guard.1 = true;
        Ok(String::from_utf8_lossy(&reply.body).into_owned())
    }}

    async fn ping(&self) -> Result<String, Error> {{
        let next = self.seen.get() + 1;
        self.seen.set(next);
        Ok(format!("{tag}:seen={{next}}:dropped={{}}", self.dropped.get()))
    }}

    async fn save_item(&self, kind: String) -> Result<String, Error> {{
        let url = if kind == "missing" {{
            "https://api.example.test/missing"
        }} else {{
            "https://api.example.test/items"
        }};
        let reply = http::post(url).body("tea").send().await?;
        Ok(format!("{{}}:{{}}", reply.status, String::from_utf8_lossy(&reply.body)))
    }}
}}
"#
        )
    };
    fs::write(http_dir.path().join("app.rs"), make_app_rs("v1")).unwrap();
    fs::write(
        http_dir.path().join("app.test.contract"),
        r#"test "fail, pass, drop, and reload":
  answer fetch "https://api.example.test/" with 200 "fallback"
  answer fetch "https://api.example.test/items" method POST with 201 "specific"
  tap "save"
  expect text "saved" == "201:specific"
  pass fetch "https://api.example.test/items"
  tap "save"
  expect text "saved" == "200:fallback"
  fail fetch "https://api.example.test/items" times 1
  tap "save"
  expect tree has "save-failed"

  answer fetch "https://api.example.test/slow" with 200 "late"
  defer fetch "https://api.example.test/slow"
  tap "ping"
  expect text "pinged" == "v1:seen=1:dropped=0"
  tap "toggle"
  tap "toggle"
  tap "ping"
  expect text "pinged" == "v1:seen=2:dropped=1"
  reload
  tap "ping"
  expect text "pinged" == "v1:seen=1:dropped=0"

test "fresh library state per test":
  tap "ping"
  expect text "pinged" == "v1:seen=1:dropped=0"
"#,
    )
    .unwrap();

    // First run compiles app.rs into the shared `exact check` work folder.
    let plan = contract::compile_path(&http_dir.path().join("app.contract")).unwrap();
    let plans = contract::app_code_plans(http_dir.path(), Some(&plan), None).unwrap();
    let first =
        exact_library_build::build_host_library(http_dir.path(), &repo_root(), Some(&plans))
            .unwrap();
    assert!(first.rebuilt, "first build must compile app.rs");

    // Unchanged run builds nothing (`rebuilt == false`).
    let second =
        exact_library_build::build_host_library(http_dir.path(), &repo_root(), Some(&plans))
            .unwrap();
    assert!(!second.rebuilt, "unchanged run must skip compilation");
    assert_eq!(first.library, second.library);

    let out = exact(&["test"], http_dir.path());
    assert_all_tests_passed(&out, "http full v1");

    // Editing app.rs rebuilds and `exact test` sees the updated behavior.
    fs::write(http_dir.path().join("app.rs"), make_app_rs("v2")).unwrap();
    let third =
        exact_library_build::build_host_library(http_dir.path(), &repo_root(), Some(&plans))
            .unwrap();
    assert!(third.rebuilt, "edited app.rs must rebuild");
    fs::write(
        http_dir.path().join("app.test.contract"),
        r#"test "sees edited app.rs":
  tap "ping"
  expect text "pinged" == "v2:seen=1:dropped=0"
"#,
    )
    .unwrap();
    let out = exact(&["test"], http_dir.path());
    assert_all_tests_passed(&out, "http full v2");

    // Unanswered HTTP request fails naming its method and URL.
    fs::write(
        http_dir.path().join("app.test.contract"),
        r#"test "unanswered":
  tap "missing"
"#,
    )
    .unwrap();
    let out = exact(&["test"], http_dir.path());
    assert_ne!(out.exit_code, 0);
    assert!(
        out.findings.iter().any(|f| f.message.contains("POST")
            && f.message.contains("https://api.example.test/missing")),
        "unanswered request must name method and URL: {:?}",
        out.findings
    );

    // 3. app.swift in `exact test` on macOS.
    #[cfg(target_os = "macos")]
    {
        let swift = tempfile::tempdir().unwrap();
        fs::write(
            swift.path().join("app.json"),
            r#"{"app":{"id":"dev.exact.test.swift","name":"SwiftTest"},"host":{"macos":{"minimumOS":"15.0"}}}"#,
        )
        .unwrap();
        fs::write(
            swift.path().join("app.contract"),
            "component App:\n  resource hello = hello() as shape string else empty()\n  view:\n    text hello testId=\"hello\"\n",
        )
        .unwrap();
        fs::write(
            swift.path().join("app.swift"),
            r#"import ExactApp

final class SwiftTest: ExactApp.App {
  init(afterFailure: Bool) {}
  func call(source: String, args: [Value], tables: [Table]) async throws -> Value {
    if source == "hello" { return .text("from-swift") }
    throw ExactError(code: "E_UNKNOWN", message: source)
  }
}

let exactApp = exactExport(SwiftTest.self, "hello")
"#,
        )
        .unwrap();
        fs::write(
            swift.path().join("app.test.contract"),
            "test \"app.swift\":\n  expect text \"hello\" == \"from-swift\"\n",
        )
        .unwrap();
        let out = exact(&["test"], swift.path());
        assert_all_tests_passed(&out, "hostless app.swift");
    }

    // 4. app.kt in hostless `exact test` is refused using the sentence from capabilities.toml.
    let kt = tempfile::tempdir().unwrap();
    fs::write(
        kt.path().join("app.json"),
        r#"{"app":{"id":"dev.exact.test.kt","name":"KtTest"}}"#,
    )
    .unwrap();
    fs::write(
        kt.path().join("app.contract"),
        "component App:\n  resource hello = hello() as shape string else empty()\n  view:\n    text hello testId=\"hello\"\n",
    )
    .unwrap();
    fs::write(
        kt.path().join("app.kt"),
        "val exactApp = exactExport(::App, \"hello\")\n",
    )
    .unwrap();
    fs::write(
        kt.path().join("app.test.contract"),
        "test \"kt\":\n  expect text \"hello\" == \"hi\"\n",
    )
    .unwrap();
    let out = exact(&["test"], kt.path());
    assert_ne!(out.exit_code, 0);
    assert!(
        out.findings
            .iter()
            .any(|f| f.message.contains("exact test cannot run app.kt")),
        "expected table refusal for app.kt: {:?}",
        out.findings
    );

    // 5. Missing app implementation failure does not speak of a data crate.
    let missing = tempfile::tempdir().unwrap();
    fs::write(
        missing.path().join("app.json"),
        r#"{"app":{"id":"dev.exact.test.missing","name":"Missing"}}"#,
    )
    .unwrap();
    fs::write(
        missing.path().join("app.contract"),
        "component App:\n  resource hello = hello() as shape string else empty()\n  view:\n    text hello testId=\"hello\"\n",
    )
    .unwrap();
    fs::write(
        missing.path().join("app.test.contract"),
        "test \"missing\":\n  expect text \"hello\" == \"hi\"\n",
    )
    .unwrap();
    let out = exact(&["test"], missing.path());
    assert_ne!(out.exit_code, 0);
    for f in &out.findings {
        assert!(
            !f.message.to_ascii_lowercase().contains("data crate"),
            "missing-source failure must not speak of a data crate: {}",
            f.message
        );
    }
}
