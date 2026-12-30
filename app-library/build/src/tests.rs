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
    assert_eq!(sources_in(&indented).unwrap(), ["notes", "addNote"]);
    let first = "exact_app::export!(crate::Notes: notes);";
    assert_eq!(sources_in(first).unwrap(), ["notes"]);
    let twice = sources_in(&APP.replace("addNote", "notes")).unwrap_err();
    assert!(twice.contains("`notes` twice"), "{twice}");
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
    let pkg = Package {
        app: app.path(),
        root: &root,
        work: work.path(),
        target: &target,
        crate_type: CrateType::StaticLib,
        env: &[("MACOSX_DEPLOYMENT_TARGET", "14.0")],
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
        .join(format!("{arch}-apple-macos14.0"))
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
    if check_kotlin_wasm_tools().is_err() {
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
