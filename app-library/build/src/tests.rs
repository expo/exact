use super::*;

const APP: &str = r#"use exact_app::{Answering, App, Table, Value};
use std::rc::Rc;

struct Notes;

exact_app::export!(Notes: notes, addNote);

impl App for Notes {
    fn open(_: bool) -> Self {
        Notes
    }

    fn call(self: Rc<Self>, _: &str, _: Vec<Value>, _: Vec<Table>) -> Answering {
        Box::pin(async { Ok(Value::Unit) })
    }
}
"#;

const APP_C: &str = r#"#include "exact_app.h"

static void *app_open(const exact_host *host) { (void)host; return (void *)1; }
static int32_t app_turn(void *app, const exact_batch *events, exact_batch *work) {
    (void)app; (void)events;
    work->records.data = NULL;
    work->records.length = 0;
    work->views = NULL;
    work->view_count = 0;
    return 0;
}
static void app_release(void *app) { (void)app; }
static void app_close(void *app) { (void)app; }

EXACT_EXPORT(app_open, app_turn, app_release, app_close, "notes", "addNote");
"#;

#[cfg(target_os = "macos")]
const APP_SWIFT: &str = r#"import ExactApp

final class Notes: App {
  init(afterFailure: Bool) {}

  func call(source: String, args: [Value], tables: [Table]) async throws -> Value {
    .text("hello")
  }
}

let exactApp = exactExport(Notes.self, "notes", "addNote")
"#;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .canonicalize()
        .unwrap()
}

#[test]
fn the_export_line_names_the_sources_of_app_rs() {
    assert_eq!(sources_in(APP).unwrap(), ["notes", "addNote"]);
    let wrapped = APP.replace("notes, addNote", "\n    notes,\n    addNote,\n");
    assert_eq!(sources_in(&wrapped).unwrap(), ["notes", "addNote"]);
    let noted = APP.replace(
        "notes, addNote",
        "\n    notes, // first, of two\n    addNote,\n",
    );
    assert_eq!(sources_in(&noted).unwrap(), ["notes", "addNote"]);
    let indented = APP.replace("\nexact_app::export!", "\n    exact_app::export!");
    assert!(sources_in(&indented)
        .unwrap_err()
        .contains("exact_app::export!"));
    let first = "exact_app::export!(crate::Notes: notes);";
    assert_eq!(sources_in(first).unwrap(), ["notes"]);
    let twice = sources_in(&APP.replace("addNote", "notes")).unwrap_err();
    assert!(twice.contains("`notes` twice"), "{twice}");
    let second_line = format!("{APP}\nexact_app::export!(Notes: extra);\n");
    assert!(sources_in(&second_line)
        .unwrap_err()
        .contains("more than one"));
    let empty_slot = sources_in("exact_app::export!(Notes: notes, , addNote);").unwrap_err();
    assert!(empty_slot.contains("empty slot"), "{empty_slot}");
    let leading_comma = sources_in("exact_app::export!(Notes: , notes);").unwrap_err();
    assert!(leading_comma.contains("empty slot"), "{leading_comma}");
    let commented = APP.replace("\nexact_app::export!", "\n// exact_app::export!");
    let refusal = sources_in(&commented).unwrap_err();
    assert!(refusal.contains("exact_app::export!(Notes: notes, addNote);"));
    let empty = tempfile::tempdir().unwrap();
    assert!(sources(empty.path()).unwrap().is_empty());
}

#[test]
fn export_lines_parse_and_validate_c_swift_and_kotlin() {
    // C
    assert_eq!(Language::C.sources_in(APP_C).unwrap(), ["notes", "addNote"]);
    let wrapped = APP_C.replace(
        "\"notes\", \"addNote\"",
        "\n    \"notes\", /* first */\n    \"addNote\",\n",
    );
    assert_eq!(
        Language::C.sources_in(&wrapped).unwrap(),
        ["notes", "addNote"]
    );
    assert!(Language::C
        .sources_in(&APP_C.replace("\"addNote\"", "\"notes\""))
        .unwrap_err()
        .contains("`notes` twice"));
    assert!(Language::C
        .sources_in(&APP_C.replace(", \"notes\", \"addNote\"", ""))
        .unwrap_err()
        .contains("exports no source"));
    assert!(Language::C
        .sources_in(&APP_C.replace("EXACT_EXPORT(", "// EXACT_EXPORT("))
        .unwrap_err()
        .contains("EXACT_EXPORT("));
    assert!(Language::C
        .sources_in(&APP_C.replace("EXACT_EXPORT(", "  EXACT_EXPORT("))
        .unwrap_err()
        .contains("EXACT_EXPORT("));
    assert!(Language::C
        .sources_in(&format!("{APP_C}\nEXACT_EXPORT(a, b, c, d, \"extra\");\n"))
        .unwrap_err()
        .contains("more than one"));
    assert!(Language::C
        .sources_in("EXACT_EXPORT(a, b, c, d, \"notes\", , \"addNote\");\n")
        .unwrap_err()
        .contains("empty slot"));

    // Swift
    let swift = "import ExactApp\nlet exactApp = exactExport(Notes.self, \"notes\", \"addNote\")\n";
    assert_eq!(
        Language::Swift.sources_in(swift).unwrap(),
        ["notes", "addNote"]
    );
    assert!(Language::Swift
        .sources_in(&swift.replace("\"addNote\"", "\"notes\""))
        .unwrap_err()
        .contains("`notes` twice"));
    assert!(Language::Swift
        .sources_in("let exactApp = exactExport(Notes.self)\n")
        .unwrap_err()
        .contains("exports no source"));
    assert!(Language::Swift
        .sources_in("// let exactApp = exactExport(Notes.self, \"notes\")\n")
        .unwrap_err()
        .contains("exactExport(Notes.self"));
    assert!(Language::Swift
        .sources_in("  let exactApp = exactExport(Notes.self, \"notes\")\n")
        .unwrap_err()
        .contains("exactExport(Notes.self"));
    assert!(Language::Swift
        .sources_in(&format!(
            "{swift}let exactApp = exactExport(Notes.self, \"extra\")\n"
        ))
        .unwrap_err()
        .contains("more than one"));
    assert!(Language::Swift
        .sources_in("let exactApp = exactExport(Notes.self, \"notes\", , \"addNote\")\n")
        .unwrap_err()
        .contains("empty slot"));

    // Kotlin
    let kotlin =
        "import exact.app.*\nval exactApp = exactExport(::Notes, \"notes\", \"addNote\")\n";
    assert_eq!(
        Language::Kotlin.sources_in(kotlin).unwrap(),
        ["notes", "addNote"]
    );
    assert!(Language::Kotlin
        .sources_in(&kotlin.replace("\"addNote\"", "\"notes\""))
        .unwrap_err()
        .contains("`notes` twice"));
    assert!(Language::Kotlin
        .sources_in("val exactApp = exactExport(::Notes)\n")
        .unwrap_err()
        .contains("exports no source"));
    assert!(Language::Kotlin
        .sources_in("// val exactApp = exactExport(::Notes, \"notes\")\n")
        .unwrap_err()
        .contains("exactExport(::Notes"));
    assert!(Language::Kotlin
        .sources_in("  val exactApp = exactExport(::Notes, \"notes\")\n")
        .unwrap_err()
        .contains("exactExport(::Notes"));
    assert!(Language::Kotlin
        .sources_in(&format!(
            "{kotlin}val exactApp = exactExport(::Notes, \"extra\")\n"
        ))
        .unwrap_err()
        .contains("more than one"));
    assert!(Language::Kotlin
        .sources_in("val exactApp = exactExport(::Notes, \"notes\", , \"addNote\")\n")
        .unwrap_err()
        .contains("empty slot"));
}

#[test]
fn kotlin_package_skips_file_annotations_bom_and_nested_comments() {
    let text = "\u{feff}/* outer /* inner */ */\n\
                @file:Suppress(\"UNUSED_PARAMETER\", \"UNCHECKED_CAST\")\n\
                @file:[JvmName(\"Notes\") OptIn(kotlin.ExperimentalStdlibApi::class)]\n\
                package demo.notes; import exact.app.*\n\
                val exactApp = exactExport(::Notes, \"notes\")\n";
    assert_eq!(kotlin::kotlin_package(text).as_deref(), Some("demo.notes"));
    assert_eq!(
        kotlin::kotlin_package("@file:Suppress(\"X\")\nimport exact.app.*\n"),
        None
    );
}

#[test]
fn check_sources_refuses_undeclared_or_overlapping_sources() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("app.c"),
        "EXACT_EXPORT(a, b, c, d, \"greeting\", \"typo\");\n",
    )
    .unwrap();
    let declared = vec!["greeting".to_owned(), "other".to_owned()];
    let undeclared = check_sources(dir.path(), Language::C, &declared).unwrap_err();
    assert!(
        undeclared.contains("typo") && undeclared.contains("app.contract"),
        "{undeclared}"
    );

    fs::write(
        dir.path().join("app.c"),
        "EXACT_EXPORT(a, b, c, d, \"greeting\");\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("app.ts"),
        "export type Unused = string;\nexport function greeting() { return 'ts'; }\n",
    )
    .unwrap();
    let overlap = check_sources(dir.path(), Language::C, &declared).unwrap_err();
    assert_eq!(
        overlap,
        "app.c and app.ts both answer `greeting`. Remove it from one of them."
    );

    fs::write(
        dir.path().join("app.ts"),
        "export type greeting = string;\nexport function other() { return 'ts'; }\n",
    )
    .unwrap();
    assert_eq!(
        check_sources(dir.path(), Language::C, &declared).unwrap(),
        ["greeting"]
    );

    // Sibling `.swift` or `.kt` file directly beside `app.swift` / `app.kt` is refused in one sentence.
    fs::remove_file(dir.path().join("app.c")).unwrap();
    fs::remove_file(dir.path().join("app.ts")).unwrap();
    fs::write(
        dir.path().join("app.swift"),
        "let exactApp = exactExport(Notes.self, \"greeting\")\n",
    )
    .unwrap();
    fs::write(dir.path().join("Helper.swift"), "struct Helper {}\n").unwrap();
    let sw_sib = check_sources(dir.path(), Language::Swift, &declared).unwrap_err();
    assert!(
        sw_sib.contains("app.swift") && sw_sib.contains("Helper.swift"),
        "{sw_sib}"
    );
    fs::remove_file(dir.path().join("Helper.swift")).unwrap();
    assert_eq!(
        check_sources(dir.path(), Language::Swift, &declared).unwrap(),
        ["greeting"]
    );

    fs::remove_file(dir.path().join("app.swift")).unwrap();
    fs::write(
        dir.path().join("app.kt"),
        "val exactApp = exactExport(::Notes, \"greeting\")\n",
    )
    .unwrap();
    fs::write(dir.path().join("Extra.kt"), "class Extra\n").unwrap();
    let kt_sib = check_sources(dir.path(), Language::Kotlin, &declared).unwrap_err();
    assert!(
        kt_sib.contains("app.kt") && kt_sib.contains("Extra.kt"),
        "{kt_sib}"
    );
    fs::remove_file(dir.path().join("Extra.kt")).unwrap();
    assert_eq!(
        check_sources(dir.path(), Language::Kotlin, &declared).unwrap(),
        ["greeting"]
    );

    // `c_watch_files` finds external `#include "../shared/h.h"` even without compiling.
    let outer = tempfile::tempdir().unwrap();
    let shared = outer.path().join("shared");
    let app_dir = outer.path().join("app");
    fs::create_dir_all(&shared).unwrap();
    fs::create_dir_all(&app_dir).unwrap();
    let header = shared.join("h.h");
    fs::write(&header, "SYNTAX ERROR\n").unwrap();
    fs::write(
        app_dir.join("app.c"),
        "#include \"../shared/h.h\"\nEXACT_EXPORT(a, b, c, d, \"greeting\");\n",
    )
    .unwrap();
    let watched = c_watch_files(&app_dir);
    let canon_header = header.canonicalize().unwrap();
    assert!(watched.contains(&canon_header), "{watched:?}");
}

#[test]
fn fingerprint_tracks_tool_metadata_and_wasm_clang_probe_is_concurrent_safe() {
    let dir = tempfile::tempdir().unwrap();
    let tool = dir.path().join("compiler.jar");
    let src = dir.path().join("src.kt");
    fs::write(&tool, b"v1").unwrap();
    fs::write(&src, b"class A").unwrap();

    let s1 = fingerprint(&["jvm"], &[&tool], &[src.clone()]).unwrap();
    fs::write(&tool, b"v1-longer").unwrap();
    let s2 = fingerprint(&["jvm"], &[&tool], &[src.clone()]).unwrap();
    assert_ne!(s1, s2, "tool size change must invalidate stamp");

    // Concurrent find_wasm_clang calls in the same scratch directory must not race on probe files.
    let scratch = dir.path().join("shared-scratch");
    if c::find_wasm_clang(&scratch).is_ok() {
        let handles: Vec<_> = (0..6)
            .map(|_| {
                let scratch = scratch.clone();
                std::thread::spawn(move || c::find_wasm_clang(&scratch))
            })
            .collect();
        for h in handles {
            assert!(h.join().unwrap().is_ok());
        }
    }
}

#[test]
fn detect_refuses_multiple_compiled_files_and_unsupported_hosts() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(detect(dir.path()).unwrap(), None);

    fs::write(dir.path().join("app.c"), APP_C).unwrap();
    assert_eq!(detect(dir.path()).unwrap().unwrap().0, Language::C);

    fs::write(dir.path().join("app.rs"), APP).unwrap();
    let both = detect(dir.path()).unwrap_err();
    assert!(both.contains("app.rs") && both.contains("app.c"), "{both}");
    assert!(sources(dir.path()).unwrap_err().contains("only one"));

    fs::remove_file(dir.path().join("app.rs")).unwrap();
    fs::remove_file(dir.path().join("app.c")).unwrap();

    fs::write(
        dir.path().join("app.swift"),
        "let exactApp = exactExport(Notes.self, \"notes\")\n",
    )
    .unwrap();
    assert!(detect_for(dir.path(), Host::Macos).is_ok());
    assert!(detect_for(dir.path(), Host::Ios).is_ok());
    assert!(detect_for(dir.path(), Host::Android)
        .unwrap_err()
        .contains("app.swift"));
    assert!(detect_for(dir.path(), Host::Web)
        .unwrap_err()
        .contains("app.swift"));

    fs::remove_file(dir.path().join("app.swift")).unwrap();
    fs::write(
        dir.path().join("app.kt"),
        "val exactApp = exactExport(::Notes, \"notes\")\n",
    )
    .unwrap();
    assert!(detect_for(dir.path(), Host::Android).is_ok());
    assert!(detect_for(dir.path(), Host::Web).is_ok());
    assert!(detect_for(dir.path(), Host::Macos)
        .unwrap_err()
        .contains("app.kt"));
    assert!(detect_for(dir.path(), Host::Ios)
        .unwrap_err()
        .contains("app.kt"));
}

#[test]
fn a_grant_tells_whether_the_code_sends_and_whether_in_plain_text() {
    let app = |grant: &str| serde_json::json!({"grants": ["fs.read app:/data", grant]});
    for (grant, sends_any, plain) in [
        ("net.fetch http://127.0.0.1:4799", true, true),
        ("  net.fetch\tlocal-network", true, true),
        ("net.fetch https://notes.example", true, false),
        ("net.fetch http://notes.example", true, false),
        ("net.websocket local-network", false, false),
    ] {
        assert_eq!(sends(&app(grant)), sends_any, "{grant}");
        assert_eq!(sends_plain_http(&app(grant)), Ok(plain), "{grant}");
    }
    for wrong in ["net.fetch local-network development", "net.fetch nowhere"] {
        assert!(grants(&app(wrong)).unwrap_err().starts_with("app.json: "));
    }
}

#[test]
fn compiles_app_rs_to_wasm32_cdylib_and_reports_errors() {
    let app = tempfile::tempdir().unwrap();
    fs::write(app.path().join(FILE), APP).unwrap();
    let work = tempfile::tempdir().unwrap();
    let root = root();
    let pkg = Package {
        app: app.path(),
        root: &root,
        work: work.path(),
        target: "wasm32-unknown-unknown",
        crate_type: CrateType::Cdylib,
        env: &[],
    };
    let wasm = pkg.build(false).unwrap();
    assert!(fs::read(&wasm.library).unwrap().starts_with(b"\0asm"));
    let app_rs = app.path().canonicalize().unwrap().join(FILE);
    let files = wasm.files.iter().map(|file| file.canonicalize().unwrap());
    assert!(files.into_iter().any(|file| file == app_rs));

    fs::write(app.path().join(FILE), APP.replace("Value::Unit", "missing")).unwrap();
    let error = pkg.build(false).err().unwrap();
    assert!(
        error.starts_with("compile app.rs:\nerror[E0425]"),
        "{error}"
    );
    assert!(error.contains("app.rs:14:"), "{error}");
}

#[cfg(target_os = "macos")]
#[test]
fn compiles_app_c_for_macos_and_wasm32_and_reports_errors() {
    let app = tempfile::tempdir().unwrap();
    fs::write(app.path().join("app.c"), APP_C).unwrap();
    let work = tempfile::tempdir().unwrap();
    let root = root();
    let target = format!("{}-apple-darwin", std::env::consts::ARCH);
    let pkg = Package {
        app: app.path(),
        root: &root,
        work: work.path(),
        target: &target,
        crate_type: CrateType::StaticLib,
        env: &[("MACOSX_DEPLOYMENT_TARGET", "14.0")],
    };
    let native = pkg.build(false).unwrap();
    assert!(native.library.is_file());
    let app_c = app.path().canonicalize().unwrap().join("app.c");
    assert!(native
        .files
        .iter()
        .filter_map(|p| p.canonicalize().ok())
        .any(|p| p == app_c));

    let wasm_pkg = Package {
        app: app.path(),
        root: &root,
        work: work.path(),
        target: "wasm32-unknown-unknown",
        crate_type: CrateType::Cdylib,
        env: &[],
    };
    let wasm = wasm_pkg.build(false).unwrap();
    assert!(fs::read(&wasm.library).unwrap().starts_with(b"\0asm"));

    // Verify exact_app.h wasm32 fixes: exact_view_read rejects NULL dst/view, double free aborts,
    // host->wake calls exact.wake, and memmove handles overlapping copies under -nostdlib.
    let probe_c = r#"#include "exact_app.h"

typedef struct {
    exact_host host;
} probe_t;

static void *app_open(const exact_host *host) {
    if (!host || !host->wake) return NULL;
    probe_t *p = (probe_t *)calloc(1, sizeof *p);
    if (!p) return NULL;
    p->host = *host;
    host->wake(host->context, host->opening);
    return p;
}

static int32_t app_turn(void *app, const exact_batch *events, exact_batch *work) {
    (void)app;
    work->records.data = NULL;
    work->records.length = 0;
    work->views = NULL;
    work->view_count = 0;
    exact_view dummy = {1, {NULL, 4}};
    uint8_t buf[8] = {0};
    if (exact_view_read(NULL, 0, 0, buf)) return 10;
    if (exact_view_read(&dummy, 0, 4, NULL)) return 11;
    char s[12] = "abcdef";
    memmove(s + 2, s, 4);
    if (memcmp(s, "ababcd", 6) != 0) return 12;
    memmove(s, s + 2, 4);
    if (memcmp(s, "abcdcd", 6) != 0) return 13;
    if (events && events->records.length == 99) {
        void *x = malloc(32);
        free(x);
        free(x);
    }
    return 0;
}

static void app_release(void *app) { (void)app; }
static void app_close(void *app) { free(app); }

EXACT_EXPORT(app_open, app_turn, app_release, app_close, "probe");
"#;
    fs::write(app.path().join("app.c"), probe_c).unwrap();
    let probe_wasm = wasm_pkg.build(false).unwrap();
    let node_script = format!(
        r#"
import {{ readFileSync }} from 'node:fs';
const bytes = readFileSync({wasm});
let wakes = [];
let reads = 0;
const mod = new WebAssembly.Module(bytes);
const inst = new WebAssembly.Instance(mod, {{
  exact: {{
    wake(opening) {{ wakes.push(opening); }},
    read() {{ reads++; return 0; }},
  }},
}});
const mem = new Uint8Array(inst.exports.memory.buffer);
mem.set([0xAA, 0xBB, 0xCC, 0xDD], 0);
const hostPtr = inst.exports.exact_reserve(16) >>> 0;
const dv = new DataView(inst.exports.memory.buffer);
dv.setBigUint64(hostPtr, 42n, true);
dv.setUint32(hostPtr + 8, 0, true);
dv.setUint32(hostPtr + 12, 0, true);
const openPtr = inst.exports.exact_open(hostPtr) >>> 0;
if (!openPtr) throw new Error('open returned null (host->wake missing?)');
if (wakes.length !== 1 || wakes[0] !== 42n) throw new Error('expected wake(42n), got ' + wakes);

// Normal turn checks exact_view_read(NULL / NULL dst) and overlapping memmove.
const base = inst.exports.exact_reserve(32) >>> 0;
const dv2 = new DataView(inst.exports.memory.buffer);
dv2.setUint32(base, 0, true);
dv2.setUint32(base + 4, 0, true);
dv2.setUint32(base + 8, 0, true);
dv2.setUint32(base + 12, 0, true);
const rc = inst.exports.exact_turn(openPtr, base, base + 16);
if (rc !== 0) throw new Error('probe turn failed with rc=' + rc);
if (reads !== 0) throw new Error('exact_view_read called import with NULL dst');
const head = Array.from(new Uint8Array(inst.exports.memory.buffer, 0, 4));
if (head.join(',') !== '170,187,204,221') throw new Error('address 0 overwritten: ' + head);

// Trigger double free -> must trap (abort), not hang in a free-list self-loop.
dv2.setUint32(base + 4, 99, true);
let trapped = false;
try {{
  inst.exports.exact_turn(openPtr, base, base + 16);
}} catch (e) {{
  trapped = true;
}}
if (!trapped) throw new Error('double free did not trap');
console.log('EXACT_APP_H_OK');
"#,
        wasm = serde_json::to_string(&probe_wasm.library.to_string_lossy().as_ref()).unwrap()
    );
    let node_out = Command::new("bun")
        .args(["-e", &node_script])
        .output()
        .expect("run bun probe for exact_app.h");
    assert!(
        node_out.status.success(),
        "exact_app.h wasm probe failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&node_out.stdout),
        String::from_utf8_lossy(&node_out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&node_out.stdout).trim(),
        "EXACT_APP_H_OK"
    );

    fs::write(
        app.path().join("app.c"),
        APP_C.replace("return 0;", "return missing;"),
    )
    .unwrap();
    let error = pkg.build(false).err().unwrap();
    assert!(error.starts_with("compile app.c:\n"), "{error}");
    assert!(error.contains("app.c:"), "{error}");
}

#[cfg(target_os = "macos")]
#[test]
fn compiles_app_swift_reusing_exact_app_module_and_reports_errors() {
    let app = tempfile::tempdir().unwrap();
    fs::write(app.path().join("app.swift"), APP_SWIFT).unwrap();
    let work = tempfile::tempdir().unwrap();
    let root = root();
    let target = format!("{}-apple-darwin", std::env::consts::ARCH);
    let pkg_old = Package {
        app: app.path(),
        root: &root,
        work: work.path(),
        target: &target,
        crate_type: CrateType::StaticLib,
        env: &[("MACOSX_DEPLOYMENT_TARGET", "14.0")],
    };
    let old_err = pkg_old.build(false).err().unwrap();
    assert!(
        old_err.contains("host.macos.minimumOS") && old_err.contains("15.0"),
        "{old_err}"
    );

    let pkg = Package {
        app: app.path(),
        root: &root,
        work: work.path(),
        target: &target,
        crate_type: CrateType::StaticLib,
        env: &[("MACOSX_DEPLOYMENT_TARGET", "15.0")],
    };
    let first = pkg.build(false).unwrap();
    assert!(first.library.is_file());
    let app_swift = app.path().canonicalize().unwrap().join("app.swift");
    assert!(first
        .files
        .iter()
        .filter_map(|p| p.canonicalize().ok())
        .any(|p| p == app_swift));

    // Verify ExactApp is reused without recompiling on an app.swift edit.
    let arch = std::env::consts::ARCH.replace("aarch64", "arm64");
    let sdk_dir = work
        .path()
        .join("swift-sdk")
        .join(format!("{arch}-apple-macos15.0"))
        .join("debug");
    let sdk_lib = sdk_dir.join("libExactApp.a");
    let sdk_stamp = sdk_dir.join("stamp");
    let before_lib = fs::metadata(&sdk_lib).unwrap().modified().unwrap();
    let before_stamp = fs::metadata(&sdk_stamp).unwrap().modified().unwrap();
    fs::write(
        app.path().join("app.swift"),
        APP_SWIFT.replace("\"hello\"", "\"edited\""),
    )
    .unwrap();
    let second = pkg.build(false).unwrap();
    assert!(second.library.is_file());
    let after_lib = fs::metadata(&sdk_lib).unwrap().modified().unwrap();
    let after_stamp = fs::metadata(&sdk_stamp).unwrap().modified().unwrap();
    assert_eq!(
        before_lib, after_lib,
        "libExactApp.a should be reused on edit"
    );
    assert_eq!(
        before_stamp, after_stamp,
        "swift.stamp should not be rewritten on edit"
    );

    // Compile error reports app.swift location.
    fs::write(
        app.path().join("app.swift"),
        APP_SWIFT.replace(".text(\"hello\")", ".text(missing)"),
    )
    .unwrap();
    let error = pkg.build(false).err().unwrap();
    assert!(error.starts_with("compile app.swift:\n"), "{error}");
    assert!(error.contains("app.swift:"), "{error}");
}

#[test]
fn compiles_app_kt_for_jvm_reusing_exact_app_jar_and_reports_errors() {
    if check_kotlin_tools().is_err() {
        return;
    }
    let app_kt = r#"import exact.app.*

class Notes(private val afterFailure: Boolean) : App {
    override suspend fun call(source: String, args: List<Value>, tables: List<Table>): Value =
        Value.Text("hello")
}

val exactApp = exactExport(::Notes, "notes", "addNote")
"#;
    let app = tempfile::tempdir().unwrap();
    fs::write(app.path().join("app.kt"), app_kt).unwrap();
    let work = tempfile::tempdir().unwrap();
    let root = root();
    let target = format!("{}-apple-darwin", std::env::consts::ARCH);
    let pkg = Package {
        app: app.path(),
        root: &root,
        work: work.path(),
        target: &target,
        crate_type: CrateType::StaticLib,
        env: &[],
    };
    let first = pkg.build(false).unwrap();
    assert!(first.library.is_file());
    assert!(work.path().join("kotlin/exact-app.jar").is_file());
    assert!(work.path().join("kotlin/app.jar").is_file());

    // Editing app.kt reuses exact-app.jar without recompiling exact.app.
    let sdk_jar = work.path().join("kotlin-sdk/exact-app.jar");
    let before = fs::metadata(&sdk_jar).unwrap().modified().unwrap();
    fs::write(
        app.path().join("app.kt"),
        app_kt.replace("\"hello\"", "\"edited\""),
    )
    .unwrap();
    let second = pkg.build(false).unwrap();
    assert!(second.library.is_file());
    let after = fs::metadata(&sdk_jar).unwrap().modified().unwrap();
    assert_eq!(before, after, "exact-app.jar should be reused on edit");

    // `@file:` annotations before `package` compile with the generated ExactEntry.kt.
    let annotated_kt =
        format!("@file:Suppress(\"UNUSED_PARAMETER\")\npackage demo.notes\n{app_kt}");
    fs::write(app.path().join("app.kt"), &annotated_kt).unwrap();
    let annotated = pkg.build(false).unwrap();
    assert!(annotated.library.is_file());
    assert_eq!(
        kotlin_entry_class(app.path()).unwrap(),
        "demo.notes.ExactAppEntry"
    );

    // Compile error reports app.kt.
    fs::write(
        app.path().join("app.kt"),
        app_kt.replace("Value.Text(\"hello\")", "Value.Text(missing)"),
    )
    .unwrap();
    let error = pkg.build(false).err().unwrap();
    assert!(error.starts_with("compile app.kt:\n"), "{error}");
    assert!(error.contains("app.kt:"), "{error}");
}

#[test]
fn compiles_app_kt_for_wasm_reusing_exact_app_klib_and_reports_errors() {
    if kotlin::check_kotlin_wasm_tools().is_err() {
        return;
    }
    let app_kt = r#"import exact.app.*

class Notes(private val afterFailure: Boolean) : App {
    override suspend fun call(source: String, args: List<Value>, tables: List<Table>): Value =
        Value.Text("hello wasm")
}

val exactApp = exactExport(::Notes, "notes", "addNote")
"#;
    let app = tempfile::tempdir().unwrap();
    fs::write(app.path().join("app.kt"), app_kt).unwrap();
    let work = tempfile::tempdir().unwrap();
    let root = root();
    let pkg = Package {
        app: app.path(),
        root: &root,
        work: work.path(),
        target: "wasm32-unknown-unknown",
        crate_type: CrateType::Cdylib,
        env: &[],
    };
    let first = pkg.build(false).unwrap();
    assert!(fs::read(&first.library).unwrap().starts_with(b"\0asm"));
    let out_dir = first.library.parent().unwrap();
    assert!(out_dir.join("exact_app_code.import-object.mjs").is_file());
    assert!(out_dir.join("exact_app_code.js-builtins.mjs").is_file());

    let stamp = work.path().join("kotlin-sdk/wasm.stamp");
    let before = fs::metadata(&stamp).unwrap().modified().unwrap();
    fs::write(
        app.path().join("app.kt"),
        app_kt.replace("\"hello wasm\"", "\"edited wasm\""),
    )
    .unwrap();
    let second = pkg.build(false).unwrap();
    assert!(fs::read(&second.library).unwrap().starts_with(b"\0asm"));
    let after = fs::metadata(&stamp).unwrap().modified().unwrap();
    assert_eq!(
        before, after,
        "exact_app_wasm klib should be reused on edit"
    );

    fs::write(
        app.path().join("app.kt"),
        app_kt.replace("Value.Text(\"hello wasm\")", "Value.Text(missing)"),
    )
    .unwrap();
    let error = pkg.build(false).err().unwrap();
    assert!(error.starts_with("compile app.kt:\n"), "{error}");
    assert!(error.contains("app.kt:"), "{error}");
}

#[test]
fn kotlin_dev_worker_desugars_templates_and_lambdas_reports_d8_errors_and_restarts_after_death() {
    if check_kotlin_tools().is_err() {
        return;
    }
    let sdk = std::env::var_os("ANDROID_HOME")
        .or_else(|| std::env::var_os("ANDROID_SDK_ROOT"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Android/sdk")));
    let Some(sdk) = sdk.filter(|p| p.is_dir()) else {
        return;
    };
    let mut d8_jars: Vec<PathBuf> = fs::read_dir(sdk.join("build-tools"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("lib/d8.jar"))
        .filter(|p| p.is_file())
        .collect();
    d8_jars.sort();
    let Some(d8_jar) = d8_jars.pop() else {
        return;
    };
    let dexdump = d8_jar.parent().unwrap().parent().unwrap().join("dexdump");
    let mut android_jars: Vec<PathBuf> = fs::read_dir(sdk.join("platforms"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("android.jar"))
        .filter(|p| p.is_file())
        .collect();
    android_jars.sort();
    let Some(android_jar) = android_jars.pop() else {
        return;
    };

    // Exercises string templates (`"Hello, $who!"`), SAM lambda (`Runnable`), Kotlin lambda
    // (`.map { ... }`), AND a user class inside `package exact.app`.
    let app_kt = r#"package exact.app

class UserHelper {
    fun format(who: String): String {
        var tag = ""
        val run = Runnable { tag = "ok" }
        run.run()
        val parts = listOf(who, tag).map { it.uppercase() }
        return "Hello, ${parts.joinToString(":")}!"
    }
}

class Notes(private val afterFailure: Boolean) : App {
    override suspend fun call(source: String, args: List<Value>, tables: List<Table>): Value =
        Value.Text(UserHelper().format(source))
}

val exactApp = exactExport(::Notes, "greeting")
"#;
    let app = tempfile::tempdir().unwrap();
    fs::write(app.path().join("app.kt"), app_kt).unwrap();
    let work = tempfile::tempdir().unwrap();
    let root = root();
    let mut worker = KotlinDevCompiler::start(&root, work.path(), &d8_jar, &android_jar).unwrap();

    // 1. Compile at Exact's lowest Android API level (29) and prove D8 desugared both string
    // templates and lambdas (zero invoke-custom / StringConcatFactory / LambdaMetafactory).
    let dex_dir = work.path().join("dex-out");
    let (dex, _) = worker.compile_dex(app.path(), 29, &dex_dir).unwrap();
    assert!(dex.is_file());
    if dexdump.is_file() {
        let dump = Command::new(&dexdump)
            .args(["-d"])
            .arg(&dex)
            .output()
            .unwrap();
        assert!(dump.status.success());
        let disasm = String::from_utf8_lossy(&dump.stdout);
        assert!(
            !disasm.contains("invoke-custom"),
            "classes.dex must not contain un-desugared invoke-custom:\n{disasm}"
        );
        assert!(
            !disasm.contains("StringConcatFactory"),
            "classes.dex must not reference StringConcatFactory:\n{disasm}"
        );
        assert!(
            !disasm.contains("LambdaMetafactory"),
            "classes.dex must not reference LambdaMetafactory:\n{disasm}"
        );
        assert!(
            disasm.contains("UserHelper") && disasm.contains("ExactAppEntry"),
            "expected compiled classes in classes.dex"
        );
    }

    // 2. Verify AppCodeKotlinDev.kt's `dexClassNames` + `ChildFirstDexParent` load user classes
    // (even in `package exact.app` and synthetic lambdas) child-first while delegating APK /
    // framework / org.w3c.dom classes without any prefix allowlist.
    let tools = kotlin::find_kotlin_tools().unwrap();
    let loader_dir = work.path().join("loader-test");
    fs::create_dir_all(&loader_dir).unwrap();
    let stubs_kt = loader_dir.join("Stubs.kt");
    fs::write(
        &stubs_kt,
        r#"package exact.android
import android.content.Context
class AuthFenceWaker
object AppCodeNative { fun install(h: Long, p: String?, cl: ClassLoader, w: AuthFenceWaker, t: Long) = true }
fun editedAppCode(context: Context): String? = null
fun main(args: Array<String>) {
    val names = dexClassNames(java.io.File(args[0]).readBytes())
    check("exact.app.UserHelper" in names) { "missing UserHelper: $names" }
    check("exact.app.ExactAppEntry" in names) { "missing ExactAppEntry: $names" }
    check(names.any { it.startsWith("exact.app.UserHelper$") }) { "missing desugared lambda class: $names" }
    val parent = ChildFirstDexParent(names, ClassLoader.getSystemClassLoader())
    val helperBlocked = try { parent.loadClass("exact.app.UserHelper"); false } catch (_: ClassNotFoundException) { true }
    check(helperBlocked) { "UserHelper must load from edited DEX, not parent" }
    val domLoaded = parent.loadClass("org.w3c.dom.Document")
    check(domLoaded.name == "org.w3c.dom.Document")
    println("DEX_LOADER_OK")
}
"#,
    )
    .unwrap();
    let loader_jar = loader_dir.join("loader.jar");
    let kt_dev =
        root.join("android/hybrid/app/src/main/java/exact/android/appcode/AppCodeKotlinDev.kt");
    let sep = if cfg!(windows) { ";" } else { ":" };
    let mut kc = Command::new(&tools.java);
    kc.args(["-cp"])
        .arg(&tools.compiler_jar)
        .args([
            "org.jetbrains.kotlin.cli.jvm.K2JVMCompiler",
            "-no-stdlib",
            "-no-reflect",
            "-cp",
            &format!(
                "{}{sep}{}",
                tools.stdlib_jar.display(),
                android_jar.display()
            ),
        ])
        .arg("-d")
        .arg(&loader_jar)
        .arg(&kt_dev)
        .arg(&stubs_kt);
    run(kc, "compile AppCodeKotlinDev test").unwrap();
    let out = Command::new(&tools.java)
        .args([
            "-cp",
            &format!(
                "{}{sep}{}{sep}{}",
                loader_jar.display(),
                tools.stdlib_jar.display(),
                android_jar.display()
            ),
            "exact.android.StubsKt",
        ])
        .arg(&dex)
        .output()
        .unwrap();
    assert!(
        out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "DEX_LOADER_OK",
        "stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    // 3. D8's own diagnostic reaches the caller (min_api = 0 triggers D8's DiagnosticsHandler).
    let d8_err = worker.compile_dex(app.path(), 0, &dex_dir).unwrap_err();
    assert!(
        d8_err.contains("compile app.kt:") && d8_err.to_lowercase().contains("api"),
        "expected D8 diagnostic in error, got: {d8_err}"
    );

    // 4. Killing the worker process transparently restarts it on the next edit.
    worker.kill_for_test();
    fs::write(
        app.path().join("app.kt"),
        app_kt.replace("Hello,", "Restarted,"),
    )
    .unwrap();
    let (dex2, _) = worker.compile_dex(app.path(), 29, &dex_dir).unwrap();
    assert!(dex2.is_file());
}
