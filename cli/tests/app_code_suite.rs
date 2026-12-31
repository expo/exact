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
    let mut refused_checked = 0usize;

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
                        refused_checked += 1;
                    }
                }
            }
        }
    }

    assert_eq!(
        works_ran, 66,
        "expected 66 passing works cells across 17 rows x 3 langs x 2 hosts"
    );
    assert_eq!(
        gaps_checked, 22,
        "expected 22 verified app.ts gap cells across hostless & web"
    );
    assert_eq!(
        refused_checked, 14,
        "expected 14 verified refused cells across web-unsupported rows"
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
        (
            "concurrent",
            "rust",
            "join_all((0..total)",
            "join_all((0..16)",
        ),
        (
            "concurrent",
            "rust",
            "{total}:{a}:{b}:{c}",
            "{total}:{c}:{b}:{a}",
        ),
        ("concurrent", "rust", "bg.set(", "// bg.set("),
        ("concurrent", "c", "p->slot = idx;", "p->slot = 0;"),
        (
            "concurrent",
            "c",
            "w_num(&w, EXACT_SESSION);",
            "w_num(&w, id);",
        ),
        ("http", "rust", "X-Client", "X-Wrong"),
        (
            "http",
            "rust",
            "https://denied.example.test/nope",
            "https://api.example.test/profile",
        ),
        ("tables", "rust", "{tag}-{i}", "wrong-{i}"),
        ("tables", "c", "EXACT_ANSWER_HANDLE", "EXACT_ANSWER"),
        ("tables", "ts", "`${tag}-${i}`", "`wrong-${i}`"),
        ("keep_table", "rust", "kept:{len}", "wrong:{len}"),
        ("keep_table", "c", "\"kept:\"", "\"bad:\""),
        (
            "large_table",
            "rust",
            "{id_sum}:{bytes}:ok",
            "{id_sum}:0:ok",
        ),
        ("large_table", "c", "\":ok\"", "\":no\""),
        (
            "large_table",
            "ts",
            "`${idSum}:${bytes}:ok`",
            "`${idSum}:0:ok`",
        ),
        ("timers", "rust", "slept:{want}", "wrong:{want}"),
        ("timers", "c", "\"timed-out\"", "\"finished\""),
        ("life", "rust", "\"foreground\"", "\"background\""),
        ("life", "c", "\"life-ok\"", "\"life-bad\""),
        ("secrets", "rust", "72 * 1024", "16 * 1024"),
        ("secrets", "c", "\"keys-ok\"", "\"keys-bad\""),
        ("files", "rust", "b\"from-files\"", "b\"wrong-data\""),
        ("files", "c", "\"from-files\"", "\"wrong-data\""),
        ("background", "rust", "b\"bg-done\"", "b\"bg-wrong\""),
        ("background", "c", "\"bg-done\"", "\"bg-wrong\""),
        ("http_stream", "rust", "{out}:eof", "{out}:bad"),
        ("http_stream", "c", "\":eof\"", "\":bad\""),
        ("http_upload", "rust", "b\"{\\\"part\\\":\\\"A-\"", "b\"{\\\"part\\\":\\\"X-\""),
        ("http_upload", "c", "\"{\\\"part\\\":\\\"A-\"", "\"{\\\"part\\\":\\\"X-\""),
        ("http_transfer", "rust", "found:{state}:{body}", "wrong:{state}:{body}"),
        ("http_transfer", "c", "\"found:\"", "\"wrong:\""),
        ("websocket", "rust", "\"ping-from-app\"", "\"wrong-from-app\""),
        ("websocket", "c", "\"ping-from-app\"", "\"wrong-from-app\""),
        ("tcp_udp", "rust", "b\"hello-tcp\"", "b\"wrong-tcp\""),
        ("tcp_udp", "c", "\"hello-tcp\"", "\"wrong-tcp\""),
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

#[test]
#[ignore = "compiles app.rs to verify spawn and test-clock timeouts in exact test; scheduled by app-library-suite"]
fn hostless_spawn_and_request_timeouts_under_test_clock() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("app.json"),
        r#"{"app":{"id":"dev.exact.test.spawn.timeout","name":"SpawnTimeout"},"grants":["net.fetch https://api.example.test","net.fetch https://cdn.example.test"]}"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("app.contract"),
        r#"component App:
  state n = 0
  resource status = bgStatus(n) as shape string else empty()
  mutation bg as shape string
  mutation req as shape string
  action bump:
    n = n + 1
  action runBg(mode: string):
    send bg = runBg(mode)
  action runReq(mode: string):
    send req = runReq(mode)
  derive reqErr = match failure(req) { case some(f) => f.message, case none => "" }
  view:
    column:
      text status testId="status"
      text match bg { case some(v) => v, case none => "none" } testId="bg"
      text match req { case some(v) => v, case none => "none" } testId="req"
      text reqErr testId="req-err"
      if pending(req):
        text "Pending" testId="req-pending"
      if failed(req):
        text "Req failed" testId="req-failed"
      button "Bump" press=bump testId="bump"
      button "Bg immediate" press=runBg("immediate") testId="bg-immediate"
      button "Bg chain" press=runBg("chain") testId="bg-chain"
      button "Bg timeout" press=runBg("timeout") testId="bg-timeout"
      button "Bg missing" press=runBg("missing") testId="bg-missing"
      button "Req limit" press=runReq("limit") testId="req-limit"
      button "Req none" press=runReq("none") testId="req-none"
      button "Req idle" press=runReq("idle") testId="req-idle"
"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("app.rs"),
        r#"use exact_app::{http, spawn, Error, State};
use std::rc::Rc;
use std::time::Duration;

#[derive(Default)]
struct SpawnTimeoutApp {
    bg: Rc<State<String>>,
}

exact_app::export!(SpawnTimeoutApp: bgStatus, runBg, runReq);

impl SpawnTimeoutApp {
    async fn bg_status(&self, _n: f64) -> Result<String, Error> {
        let value = self.bg.get();
        Ok(if value.is_empty() {
            "idle".into()
        } else {
            value
        })
    }

    async fn run_bg(&self, mode: String) -> Result<String, Error> {
        let bg = Rc::clone(&self.bg);
        spawn(async move {
            let outcome = match mode.as_str() {
                "immediate" => http::post("https://api.example.test/audit")
                    .json(&"now")
                    .send()
                    .await
                    .map(|r| String::from_utf8_lossy(&r.body).into_owned()),
                "chain" => match http::post("https://api.example.test/step1")
                    .json(&"one")
                    .send()
                    .await
                {
                    Ok(first) => http::get("https://cdn.example.test/step2")
                        .send()
                        .await
                        .map(|second| {
                            format!(
                                "{}+{}",
                                String::from_utf8_lossy(&first.body),
                                String::from_utf8_lossy(&second.body)
                            )
                        }),
                    Err(err) => Err(err),
                },
                "timeout" => http::get("https://api.example.test/bg-slow")
                    .timeout(Duration::from_millis(500))
                    .send()
                    .await
                    .map(|r| String::from_utf8_lossy(&r.body).into_owned()),
                _ => http::post("https://api.example.test/unanswered")
                    .body("x")
                    .send()
                    .await
                    .map(|r| String::from_utf8_lossy(&r.body).into_owned()),
            };
            match outcome {
                Ok(text) => bg.set(text),
                Err(err) => bg.set(format!("err:{}", err.message())),
            }
        });
        Ok("launched".into())
    }

    async fn run_req(&self, mode: String) -> Result<String, Error> {
        let builder = match mode.as_str() {
            "limit" => http::get("https://api.example.test/slow/limit")
                .timeout(Duration::from_millis(500)),
            "none" => http::get("https://api.example.test/slow/none").no_timeout(),
            _ => http::get("https://api.example.test/slow/idle"),
        };
        let reply = builder.send().await?;
        Ok(String::from_utf8_lossy(&reply.body).into_owned())
    }
}
"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("app.test.contract"),
        r#"test "spawned immediate, chained, and failed work settles before the next step":
  answer fetch "https://api.example.test/audit" method POST with 200 "audited"
  tap "bg-immediate"
  expect text "bg" == "launched"
  expect request POST "https://api.example.test/audit" "now"
  tap "bump"
  expect text "status" == "audited"
  expect no failures

  answer fetch "https://api.example.test/step1" method POST with 200 "one"
  answer fetch "https://cdn.example.test/step2" with 200 "two"
  tap "bg-chain"
  expect text "bg" == "launched"
  tap "bump"
  expect text "status" == "one+two"
  expect no failures

  pass fetch "https://api.example.test/audit"
  fail fetch "https://api.example.test/audit" times 1
  tap "bg-immediate"
  expect text "bg" == "launched"
  tap "bump"
  expect text "status" == "err:fetch failed (driver fault): https://api.example.test/audit"

test "request timeout ends when the test clock passes it and spares no_timeout and idle":
  answer fetch "https://api.example.test/slow/limit" with 200 "ok-limit"
  answer fetch "https://api.example.test/slow/none" with 200 "ok-none"
  answer fetch "https://api.example.test/slow/idle" with 200 "ok-idle"
  defer fetch "https://api.example.test/slow/"
  tap "req-limit"
  expect request GET "https://api.example.test/slow/limit"
  clock +400
  expect tree has "req-pending"
  expect text "req" == "none"
  clock +100
  expect tree has "req-failed"
  expect text "req-err" == "The request timed out."

  tap "req-limit"
  clock +300
  expect tree has "req-pending"
  release fetch "https://api.example.test/slow/"
  expect text "req" == "ok-limit"
  clock +500
  expect text "req" == "ok-limit"

  defer fetch "https://api.example.test/slow/none"
  tap "req-none"
  clock +60000
  expect tree has "req-pending"
  expect text "req" == "ok-limit"
  release fetch "https://api.example.test/slow/none"
  expect text "req" == "ok-none"

  defer fetch "https://api.example.test/slow/idle"
  tap "req-idle"
  clock +60000
  expect tree has "req-pending"
  expect text "req" == "ok-none"
  release fetch "https://api.example.test/slow/idle"
  expect text "req" == "ok-idle"

test "spawned request timeout ends under the test clock":
  answer fetch "https://api.example.test/bg-slow" with 200 "late"
  defer fetch "https://api.example.test/bg-slow"
  tap "bg-timeout"
  expect text "bg" == "launched"
  expect request GET "https://api.example.test/bg-slow"
  clock +400
  tap "bump"
  expect text "status" == "idle"
  clock +100
  tap "bump"
  expect text "status" == "err:The request timed out."
  expect no failures
"#,
    )
    .unwrap();
    let out = exact(&["test"], dir.path());
    assert_all_tests_passed(&out, "hostless spawn and timeouts");

    // Unanswered request from session-owned work fails naming its method and URL.
    fs::write(
        dir.path().join("app.test.contract"),
        r#"test "unanswered spawned request":
  tap "bg-missing"
"#,
    )
    .unwrap();
    let out = exact(&["test"], dir.path());
    assert_ne!(out.exit_code, 0);
    assert!(
        out.findings.iter().any(|f| f.message.contains("POST")
            && f.message.contains("https://api.example.test/unanswered")),
        "unanswered spawned request must name method and URL: {:?}",
        out.findings
    );
}

#[test]
#[ignore = "compiles app.rs to verify native files, blocking, watch, picked handles, and life task; scheduled by app-library-suite"]
fn hostless_native_files_dirs_blocking_assets_watch_and_life_task() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("assets")).unwrap();
    fs::write(dir.path().join("assets/greeting.txt"), "hello-asset").unwrap();
    fs::write(
        dir.path().join("app.json"),
        r#"{"app":{"id":"dev.exact.test.files.native","name":"NativeFiles"}}"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("app.contract"),
        r#"component App:
  mutation step as shape string
  action run(op: string):
    send step = runOp(op)
  view:
    column:
      text match step { case some(v) => v, case none => "idle" } testId="step"
      button "DirsAndBlocking" press=run("dirs") testId="dirs"
      button "ReadMarker" press=run("read-marker") testId="read-marker"
      button "Asset" press=run("asset") testId="asset"
      button "Picked" press=run("picked") testId="picked"
      button "Watch" press=run("watch") testId="watch"
      button "LifeTask" press=run("life-task") testId="life-task"
"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("app.rs"),
        r#"use exact_app::{blocking, files, life, Error};

#[derive(Default)]
struct NativeFilesApp;

exact_app::export!(NativeFilesApp: runOp);

impl NativeFilesApp {
    async fn run_op(&self, op: String) -> Result<String, Error> {
        match op.as_str() {
            "dirs" => {
                let dirs = files::dirs().await?;
                let target = dirs.data.join("marker.txt");
                let has_all = dirs.caches.exists()
                    && dirs.temp.exists()
                    && dirs.shared.as_ref().is_some_and(|p| p.exists())
                    && dirs.assets.as_ref().is_some_and(|p| p.exists());
                let written = blocking(move || {
                    std::fs::write(&target, b"persisted-native")
                        .and_then(|()| std::fs::read_to_string(&target))
                })
                .await
                .map_err(|e| Error::code("E_THREAD", e.to_string()))?
                .map_err(|e| Error::code("E_IO", e.to_string()))?;
                Ok(format!("{has_all}:{written}"))
            }
            "read-marker" => {
                let dirs = files::dirs().await?;
                let target = dirs.data.join("marker.txt");
                match std::fs::read_to_string(&target) {
                    Ok(s) => Ok(s),
                    Err(_) => Ok("absent".into()),
                }
            }
            "asset" => files::asset_string("greeting.txt").await,
            "picked" => {
                let picked = files::pick(&files::PickOptions::default()).await?;
                let handle = files::open_picked(&picked[0].token, false).await?;
                let path = handle
                    .path
                    .clone()
                    .ok_or_else(|| Error::code("E_NO_PATH", "expected path"))?;
                let content = blocking(move || std::fs::read_to_string(path))
                    .await
                    .map_err(|e| Error::code("E_THREAD", e.to_string()))?
                    .map_err(|e| Error::code("E_IO", e.to_string()))?;
                handle.close();
                Ok(content)
            }
            "watch" => {
                let dirs = files::dirs().await?;
                let watch_dir = dirs.temp.join("watched");
                std::fs::create_dir_all(&watch_dir)
                    .map_err(|e| Error::code("E_IO", e.to_string()))?;
                let mut watcher = files::watch(&watch_dir, false).await?;
                let file = watch_dir.join("note.txt");
                blocking(move || std::fs::write(file, b"changed"))
                    .await
                    .map_err(|e| Error::code("E_THREAD", e.to_string()))?
                    .map_err(|e| Error::code("E_IO", e.to_string()))?;
                let ev = watcher.next().await;
                drop(watcher);
                Ok(if ev.is_some() { "watched" } else { "closed" }.into())
            }
            "life-task" => {
                let task = life::begin_background_task("flush").await?;
                let rem = task.remaining().map(|d| d.as_secs()).unwrap_or(0);
                task.end();
                Ok(format!("rem:{rem}"))
            }
            other => Err(Error::code("E_UNKNOWN", other)),
        }
    }
}
"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("app.test.contract"),
        r#"test "native dirs, blocking I/O, reload persistence, asset, picked, watch, and life task":
  tap "dirs"
  expect text "step" == "true:persisted-native"
  reload
  tap "read-marker"
  expect text "step" == "persisted-native"
  tap "asset"
  expect text "step" == "hello-asset"
  tap "picked"
  expect text "step" == "picked-content"
  tap "watch"
  expect text "step" == "watched"
  tap "life-task"
  expect text "step" == "rem:30"

test "second test starts with an isolated temporary folder":
  tap "read-marker"
  expect text "step" == "absent"
"#,
    )
    .unwrap();
    let out = exact(&["test"], dir.path());
    assert_all_tests_passed(&out, "hostless native files and life task");
}

#[test]
fn exact_check_names_missing_service_grants_and_settings_before_build() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("app.contract"),
        r#"component App:
  resource status = run() as shape string else empty()
  view:
    text status
"#,
    )
    .unwrap();
    let base_manifest = |extra: &str| {
        format!(
            r#"{{
  "name": "CheckServices",
  "app": {{ "id": "dev.exact.checkservices", "name": "CheckServices" }},
  "host": {{ "ios": {{ "minimumOS": "18.0" }}, "macos": {{ "minimumOS": "15.0" }} }}{extra}
}}"#
        )
    };
    let findings_text = |env: &exact_op::Envelope| -> String {
        format!(
            "{}\n{}",
            env.text,
            env.findings
                .iter()
                .map(|f| f.message.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        )
    };

    // 1. Missing net.fetch caught before Cargo compiles app.rs (deliberate syntax/type sentinel
    //    proves check refuses on the missing grant before invoking rustc).
    fs::write(dir.path().join("app.json"), base_manifest("")).unwrap();
    fs::write(
        dir.path().join("app.rs"),
        r#"use exact_app::{http, Error};
exact_app::export!(App: run);
#[derive(Default)] struct App;
impl App {
    async fn run(&self) -> Result<String, Error> {
        let _ = http::get("https://api.example.test/ok").send().await?;
        let _: THIS_WOULD_FAIL_IF_CARGO_RAN = ();
        Ok("ok".into())
    }
}
"#,
    )
    .unwrap();
    for args in [
        &["check"][..],
        &["check", "ios"][..],
        &["check", "android"][..],
        &["check", "macos"][..],
        &["check", "web"][..],
    ] {
        let out = exact(args, dir.path());
        assert_ne!(out.exit_code, 0, "{args:?} unexpectedly succeeded");
        let text = findings_text(&out);
        assert!(
            text.contains("net.fetch") && !text.contains("THIS_WOULD_FAIL_IF_CARGO_RAN"),
            "{args:?} did not fail before build naming net.fetch:\n{text}"
        );
    }

    // 2. Missing secret.keep on Android and missing NSFaceIDUsageDescription on iOS.
    fs::write(
        dir.path().join("app.rs"),
        r#"use exact_app::{secrets, Error};
exact_app::export!(App: run);
#[derive(Default)] struct App;
impl App {
    async fn run(&self) -> Result<String, Error> {
        let opts = secrets::Options::new().unlock(secrets::UnlockPolicy::UserPresence);
        let _ = secrets::read_with("tok", &opts).await?;
        let _: THIS_WOULD_FAIL_IF_CARGO_RAN = ();
        Ok("ok".into())
    }
}
"#,
    )
    .unwrap();
    let android_no_secret = exact(&["check", "android"], dir.path());
    assert_ne!(android_no_secret.exit_code, 0);
    let text = findings_text(&android_no_secret);
    assert!(
        text.contains("secret.keep") && !text.contains("THIS_WOULD_FAIL_IF_CARGO_RAN"),
        "check android did not name missing secret.keep before build:\n{text}"
    );

    fs::write(
        dir.path().join("app.json"),
        base_manifest(r#", "grants": ["secret.keep tok"]"#),
    )
    .unwrap();
    let ios_no_face = exact(&["check", "ios"], dir.path());
    assert_ne!(ios_no_face.exit_code, 0);
    let text = findings_text(&ios_no_face);
    assert!(
        text.contains("apple.permissions.NSFaceIDUsageDescription")
            && !text.contains("THIS_WOULD_FAIL_IF_CARGO_RAN"),
        "check ios did not name missing NSFaceIDUsageDescription before build:\n{text}"
    );
    let web_secret = exact(&["check", "web"], dir.path());
    assert_ne!(web_secret.exit_code, 0);
    assert!(
        findings_text(&web_secret).to_lowercase().contains("web"),
        "{}",
        findings_text(&web_secret)
    );

    fs::write(
        dir.path().join("app.rs"),
        r#"use exact_app::{secrets, Error};
exact_app::export!(App: run);
#[derive(Default)] struct App;
impl App {
    async fn run(&self) -> Result<String, Error> {
        let opts = secrets::Options::new().access_group("TEAM.shared");
        let _ = secrets::read_with("tok", &opts).await?;
        let _: THIS_WOULD_FAIL_IF_CARGO_RAN = ();
        Ok("ok".into())
    }
}
"#,
    )
    .unwrap();
    let ios_no_kc = exact(&["check", "ios"], dir.path());
    assert_ne!(ios_no_kc.exit_code, 0);
    let text = findings_text(&ios_no_kc);
    assert!(
        text.contains("host.ios.keychainGroups") && !text.contains("THIS_WOULD_FAIL_IF_CARGO_RAN"),
        "check ios did not name missing host.ios.keychainGroups before build:\n{text}"
    );

    // 3. Missing background.sync and missing background_tasks on iOS & Android.
    fs::write(dir.path().join("app.json"), base_manifest("")).unwrap();
    fs::write(
        dir.path().join("app.rs"),
        r#"use exact_app::{background, Error};
exact_app::export!(App: run);
#[derive(Default)] struct App;
impl App {
    async fn run(&self) -> Result<String, Error> {
        background::register("sync", &background::TaskSpec::refresh("run")).await?;
        let _: THIS_WOULD_FAIL_IF_CARGO_RAN = ();
        Ok("ok".into())
    }
}
"#,
    )
    .unwrap();
    let no_bg_grant = exact(&["check", "ios"], dir.path());
    assert_ne!(no_bg_grant.exit_code, 0);
    let text = findings_text(&no_bg_grant);
    assert!(
        text.contains("background.sync") && !text.contains("THIS_WOULD_FAIL_IF_CARGO_RAN"),
        "check ios did not name missing background.sync:\n{text}"
    );

    fs::write(
        dir.path().join("app.json"),
        base_manifest(r#", "grants": ["background.sync"]"#),
    )
    .unwrap();
    for host in ["ios", "android"] {
        let out = exact(&["check", host], dir.path());
        assert_ne!(out.exit_code, 0);
        let text = findings_text(&out);
        assert!(
            text.contains("background_tasks") && !text.contains("THIS_WOULD_FAIL_IF_CARGO_RAN"),
            "check {host} did not name missing background_tasks:\n{text}"
        );
    }

    // 4. Missing host.ios.appGroups / host.macos.appGroups when reading dirs.shared.
    fs::write(dir.path().join("app.json"), base_manifest("")).unwrap();
    fs::write(
        dir.path().join("app.rs"),
        r#"use exact_app::{files, Error};
exact_app::export!(App: run);
#[derive(Default)] struct App;
impl App {
    async fn run(&self) -> Result<String, Error> {
        let dirs = files::dirs().await?;
        let _ = dirs.shared;
        let _: THIS_WOULD_FAIL_IF_CARGO_RAN = ();
        Ok("ok".into())
    }
}
"#,
    )
    .unwrap();
    let ios_no_group = exact(&["check", "ios"], dir.path());
    assert_ne!(ios_no_group.exit_code, 0);
    assert!(
        findings_text(&ios_no_group).contains("host.ios.appGroups"),
        "{}",
        findings_text(&ios_no_group)
    );
    let mac_no_group = exact(&["check", "macos"], dir.path());
    assert_ne!(mac_no_group.exit_code, 0);
    assert!(
        findings_text(&mac_no_group).contains("host.macos.appGroups"),
        "{}",
        findings_text(&mac_no_group)
    );

    // 5. app-library/phone-check declares every grant and setting it needs and checks clean
    //    on native hosts, while web refuses its native-only secrets/background grants.
    let phone_check = repo_root().join("app-library/phone-check");
    for args in [
        &["check"][..],
        &["check", "ios"][..],
        &["check", "android"][..],
        &["check", "macos"][..],
    ] {
        let out = exact(args, &phone_check);
        assert_eq!(
            out.exit_code, 0,
            "phone-check {args:?} failed:\n{}\n{:?}",
            out.text, out.findings
        );
        assert!(
            out.findings.is_empty(),
            "phone-check {args:?} emitted unexpected findings: {:?}",
            out.findings
        );
    }
    let web_phone_check = exact(&["check", "web"], &phone_check);
    assert_ne!(web_phone_check.exit_code, 0);
}

#[test]
fn step5b_suite_rows_pass_hostless_and_tokio_tcp_udp_works_with_cargo_toml() {
    for cap in ["http_stream", "http_upload", "http_transfer", "websocket", "tcp_udp"] {
        for lang in ["rust", "c"] {
            let staged = stage_cell(cap, lang);
            let env = run_cell(staged.path(), "hostless");
            assert_all_tests_passed(&env, &format!("{cap}/{lang}/hostless"));
        }
    }

    // Author-chosen async runtime (`tokio`) in a real app with `Cargo.toml` running TCP & UDP
    // servers and clients alongside `exact_app::channel` / `wake` and `life::state()`.
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("app.json"),
        r#"{ "app": { "id": "dev.exact.test.tokio-net", "name": "TokioNet" } }"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[dependencies]\ntokio = { version = \"1\", features = [\"rt-multi-thread\", \"net\", \"io-util\", \"sync\"] }\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("app.contract"),
        r#"component App:
  mutation step as shape string
  action run(op: string):
    send step = tokioNet(op)
  view:
    column:
      text match step { case some(v) => v, case none => "none" } testId="step"
      button "Run" press=run("both") testId="run"
"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("app.test.contract"),
        r#"test "runs tokio TCP and UDP server and client bridged into Exact":
  tap "run"
  expect text "step" == "tokio-tcp:hi|tokio-udp:hi|foreground"
  expect no failures
"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("app.rs"),
        r#"use exact_app::{channel, life, Error};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};

struct TokioApp {
    rt: tokio::runtime::Runtime,
}

impl Default for TokioApp {
    fn default() -> Self {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime");
        Self { rt }
    }
}

exact_app::export!(TokioApp: tokioNet);

impl TokioApp {
    async fn tokio_net(&self, _op: String) -> Result<String, Error> {
        let (tx, mut rx) = channel::<Result<String, String>>(1);
        self.rt.spawn(async move {
            let outcome = async {
                let listener = TcpListener::bind("127.0.0.1:0").await.map_err(|e| e.to_string())?;
                let addr = listener.local_addr().map_err(|e| e.to_string())?;
                let srv = tokio::spawn(async move {
                    let (mut sock, _) = listener.accept().await.map_err(|e| e.to_string())?;
                    let mut buf = [0u8; 32];
                    let n = sock.read(&mut buf).await.map_err(|e| e.to_string())?;
                    let mut out = b"tokio-tcp:".to_vec();
                    out.extend_from_slice(&buf[..n]);
                    sock.write_all(&out).await.map_err(|e| e.to_string())?;
                    Ok::<(), String>(())
                });
                let mut cli = TcpStream::connect(addr).await.map_err(|e| e.to_string())?;
                cli.write_all(b"hi").await.map_err(|e| e.to_string())?;
                let mut buf = [0u8; 64];
                let n = cli.read(&mut buf).await.map_err(|e| e.to_string())?;
                srv.await.map_err(|e| e.to_string())??;
                let tcp = String::from_utf8_lossy(&buf[..n]).into_owned();

                let usrv = UdpSocket::bind("127.0.0.1:0").await.map_err(|e| e.to_string())?;
                let uaddr = usrv.local_addr().map_err(|e| e.to_string())?;
                let ucli = UdpSocket::bind("127.0.0.1:0").await.map_err(|e| e.to_string())?;
                ucli.send_to(b"hi", uaddr).await.map_err(|e| e.to_string())?;
                let (un, peer) = usrv.recv_from(&mut buf).await.map_err(|e| e.to_string())?;
                let mut uout = b"tokio-udp:".to_vec();
                uout.extend_from_slice(&buf[..un]);
                usrv.send_to(&uout, peer).await.map_err(|e| e.to_string())?;
                let (rn, _) = ucli.recv_from(&mut buf).await.map_err(|e| e.to_string())?;
                let udp = String::from_utf8_lossy(&buf[..rn]).into_owned();

                Ok::<String, String>(format!("{tcp}|{udp}"))
            }
            .await;
            let _ = tx.try_send(outcome);
        });
        let net = rx
            .recv()
            .await
            .ok_or_else(|| Error::code("E_TOKIO", "channel closed"))?
            .map_err(|e| Error::code("E_TOKIO", e))?;
        let phase = match life::state() {
            life::State::Foreground => "foreground",
            life::State::Background => "background",
        };
        Ok(format!("{net}|{phase}"))
    }
}
"#,
    )
    .unwrap();
    let env = exact(&["test"], dir.path());
    assert_all_tests_passed(&env, "tokio_tcp_udp_with_cargo_toml");
}
