use super::*;

const APP: &str = r#"use exact_app::Error;

#[derive(Default)]
struct Notes;

exact_app::export!(Notes: notes, addNote);

impl Notes {
    async fn notes(&self) -> Result<(), Error> {
        Ok(())
    }

    async fn add_note(&self) -> Result<(), Error> {
        Ok(())
    }
}
"#;

fn app_plans() -> ContractPlans {
    let mut b = exact_plan::builder::PlanBuilder::new(0, 0);
    let unit = b.primitive(exact_plan::TypeKind::Unit);
    b.source("notes", &[], unit);
    b.source("addNote", &[], unit);
    ContractPlans::from_plan(b.finish().unwrap())
}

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
    let sources_in = |text: &str| Language::Rust.sources_in(text);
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
fn kotlin_refuses_package_line_and_keeps_file_annotations() {
    let with_pkg = "@file:Suppress(\"UNUSED_PARAMETER\")\n\
                    package demo.notes\n\
                    import exact.app.*\n\
                    val exactApp = exactExport(::Notes, \"notes\")\n";
    let err = Language::Kotlin.sources_in(with_pkg).unwrap_err();
    assert!(err.contains("package"), "{err}");

    let annotated = "\u{feff}@file:Suppress(\"UNUSED_PARAMETER\")\n\
                     import exact.app.*\n\
                     val exactApp = exactExport(::Notes, \"notes\")\n";
    assert_eq!(Language::Kotlin.sources_in(annotated).unwrap(), ["notes"]);
}

#[test]
fn check_sources_allows_extra_sources_and_refuses_overlap_or_siblings() {
    let dir = tempfile::tempdir().unwrap();
    let declared = vec!["greeting".to_owned(), "other".to_owned()];

    // Extra sources exported for another host, preview, or widget are allowed.
    fs::write(
        dir.path().join("app.c"),
        "EXACT_EXPORT(a, b, c, d, \"greeting\", \"iosOnly\");\n",
    )
    .unwrap();
    assert_eq!(
        check_sources(dir.path(), Language::C, &declared).unwrap(),
        ["greeting", "iosOnly"]
    );

    // Overlap with app.ts on a plan source is refused, including through `export *`.
    fs::write(
        dir.path().join("helpers.ts"),
        "export function greeting() { return 'ts'; }\n",
    )
    .unwrap();
    fs::write(dir.path().join("app.ts"), "export * from './helpers';\n").unwrap();
    let star_overlap = check_sources(dir.path(), Language::C, &declared).unwrap_err();
    assert_eq!(
        star_overlap,
        "app.c and app.ts both answer `greeting`. Remove it from one of them."
    );
    fs::remove_file(dir.path().join("helpers.ts")).unwrap();

    fs::write(
        dir.path().join("app.ts"),
        "export type greeting = string;\nexport function other() { return 'ts'; }\n",
    )
    .unwrap();
    assert_eq!(
        check_sources(dir.path(), Language::C, &declared).unwrap(),
        ["greeting", "iosOnly"]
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

    // `c_headers` asks clang (`-MM -MG`), returning existing, missing, and symlinked headers even
    // when app.c has a syntax error, while ignoring commented-out `#include` lines.
    #[cfg(target_os = "macos")]
    {
        let outer = tempfile::tempdir().unwrap();
        let shared = outer.path().join("shared");
        let app_dir = outer.path().join("app");
        fs::create_dir_all(&shared).unwrap();
        fs::create_dir_all(&app_dir).unwrap();
        let real = shared.join("real.h");
        fs::write(&real, "#define OK 1\n").unwrap();
        let link = shared.join("link.h");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let ignored = shared.join("ignored.h");
        fs::write(&ignored, "#define IGNORED 1\n").unwrap();
        fs::write(
            app_dir.join("app.c"),
            "/* #include \"../shared/ignored.h\" */\n\
             #include /* comment */ \"../shared/link.h\"\n\
             #include \"../shared/missing.h\"\n\
             int broken( { ;;;\n\
             EXACT_EXPORT(a, b, c, d, \"greeting\");\n",
        )
        .unwrap();
        let target = format!("{}-apple-darwin", std::env::consts::ARCH);
        let watched = c_headers(
            &app_dir,
            &root(),
            &target,
            &[("MACOSX_DEPLOYMENT_TARGET", "14.0")],
        );
        let canon_real = real.canonicalize().unwrap();
        let canon_ignored = ignored.canonicalize().unwrap();
        let canon_shared = shared.canonicalize().unwrap();
        assert!(watched.contains(&canon_real), "missing target: {watched:?}");
        assert!(
            watched.contains(&canon_shared.join("link.h")) || watched.contains(&link),
            "missing symlink path: {watched:?}"
        );
        assert!(
            watched.contains(&canon_shared.join("missing.h"))
                || watched.contains(&shared.join("missing.h")),
            "missing nonexistent header: {watched:?}"
        );
        assert!(
            !watched.contains(&canon_ignored),
            "commented #include should be ignored: {watched:?}"
        );
    }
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

    // Two concurrent Package::build calls sharing one work folder serialize cleanly via lock_work.
    #[cfg(target_os = "macos")]
    {
        let app = tempfile::tempdir().unwrap();
        fs::write(app.path().join("app.c"), APP_C).unwrap();
        let shared_work = tempfile::tempdir().unwrap();
        let root_dir = root();
        let target = format!("{}-apple-darwin", std::env::consts::ARCH);
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let app_path = app.path().to_path_buf();
                let work_path = shared_work.path().to_path_buf();
                let root_path = root_dir.clone();
                let target = target.clone();
                std::thread::spawn(move || {
                    let pkg = Package {
                        app: &app_path,
                        root: &root_path,
                        work: &work_path,
                        target: &target,
                        crate_type: CrateType::StaticLib,
                        env: &[("MACOSX_DEPLOYMENT_TARGET", "14.0")],
                        plans: None,
                    };
                    pkg.build(false)
                })
            })
            .collect();
        for h in handles {
            let built = h.join().unwrap().unwrap();
            assert!(built.library.is_file());
        }
    }
}

#[test]
fn detect_refuses_multiple_compiled_files() {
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
    for (host, name) in [(Host::Linux, "Linux"), (Host::Windows, "Windows")] {
        let err = detect_for(dir.path(), host).unwrap_err();
        assert!(err.contains("app.swift") && err.contains(name), "{err}");
    }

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
    for (host, name) in [(Host::Linux, "Linux"), (Host::Windows, "Windows")] {
        let err = detect_for(dir.path(), host).unwrap_err();
        assert!(err.contains("app.kt") && err.contains(name), "{err}");
    }
    assert_eq!(
        CrateType::StaticLib.artifact("x86_64-pc-windows-msvc"),
        "exact_app_code.lib"
    );
    assert_eq!(
        CrateType::StaticLib.artifact("x86_64-unknown-linux-gnu"),
        "libexact_app_code.a"
    );
}

#[test]
fn check_desktop_refuses_unsupported_combinations_and_names_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    let sources = vec!["notes".to_owned(), "addNote".to_owned()];
    let empty_manifest = serde_json::json!({"app":{"id":"dev.exact.notes","name":"Notes"}});
    fs::write(app.join("app.rs"), APP).unwrap();

    for host in [Host::Linux, Host::Windows] {
        let info = check_desktop(app, host, &empty_manifest, &sources, false)
            .unwrap()
            .unwrap();
        assert!(info.used);
        assert_eq!(info.owned, ["notes", "addNote"]);
        assert!(info.script_sources.is_empty());

        let coll = check_desktop(app, host, &empty_manifest, &sources, true).unwrap_err();
        assert!(
            coll.contains("app.rs") && coll.contains("collection"),
            "{coll}"
        );

        fs::write(app.join("delivery.json"), "{}").unwrap();
        let del = check_desktop(app, host, &empty_manifest, &sources, false).unwrap_err();
        assert!(
            del.contains("app.rs") && del.contains("delivery.json"),
            "{del}"
        );
        fs::remove_file(app.join("delivery.json")).unwrap();

        let rust_pkg = serde_json::json!({"rust":{"module":{"package":"notes-logic"}}});
        let legacy = check_desktop(app, host, &rust_pkg, &sources, false).unwrap_err();
        assert!(
            legacy.contains("app.rs") && legacy.contains("rust.module.package"),
            "{legacy}"
        );

        let actor = serde_json::json!({"dataActor":{"sources":["notes"]}});
        let actor_err = check_desktop(app, host, &actor, &sources, false).unwrap_err();
        assert!(
            actor_err.contains("app.rs") && actor_err.contains("dataActor"),
            "{actor_err}"
        );

        let missing = check_desktop(
            app,
            host,
            &empty_manifest,
            &["notes".to_owned(), "other".to_owned()],
            false,
        )
        .unwrap_err();
        assert!(
            missing.contains("other") && missing.contains("app.rs"),
            "{missing}"
        );
    }

    // Linux document store (`host.linux.store`) is admitted when store and app.rs own disjoint
    // sources, and refused when both claim the same source.
    let store = serde_json::json!({
        "host": { "linux": { "store": { "adapter": "fieldbook", "version": 1, "sources": ["listNotes"] } } }
    });
    let split_sources = vec!["listNotes".to_owned(), "notes".to_owned()];
    let store_ok = check_desktop(app, Host::Linux, &store, &split_sources, false)
        .unwrap()
        .unwrap();
    assert_eq!(store_ok.owned, vec!["notes".to_owned()]);
    assert!(store_ok.script_sources.is_empty());

    let overlap_store = serde_json::json!({
        "host": { "linux": { "store": { "adapter": "fieldbook", "version": 1, "sources": ["notes"] } } }
    });
    let overlap_err = check_desktop(app, Host::Linux, &overlap_store, &sources, false).unwrap_err();
    assert!(
        overlap_err.contains("app.rs")
            && overlap_err.contains("host.linux.store")
            && overlap_err.contains("notes"),
        "{overlap_err}"
    );

    let updates = serde_json::json!({"host":{"linux":{"updates":{"url":"https://a.test"}}}});
    let upd_err = check_desktop(app, Host::Linux, &updates, &sources, false).unwrap_err();
    assert!(
        upd_err.contains("app.rs") && upd_err.contains("host.linux.updates"),
        "{upd_err}"
    );

    // Non-Rust file names app.c in every refusal.
    fs::remove_file(app.join("app.rs")).unwrap();
    fs::write(app.join("app.c"), APP_C).unwrap();
    let coll_c = check_desktop(app, Host::Windows, &empty_manifest, &sources, true).unwrap_err();
    assert!(
        coll_c.contains("app.c") && coll_c.contains("collection"),
        "{coll_c}"
    );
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
        assert_eq!(
            plain_http(&app(grant)).map(|at| at != exact_grants::PlainHttp::NONE),
            Ok(plain),
            "{grant}"
        );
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
    let plans = app_plans();
    let pkg = Package {
        app: app.path(),
        root: &root,
        work: work.path(),
        target: "wasm32-unknown-unknown",
        crate_type: CrateType::Cdylib,
        env: &[],
        plans: Some(&plans),
    };
    let wasm = pkg.build(false).unwrap();
    assert!(fs::read(&wasm.library).unwrap().starts_with(b"\0asm"));
    let app_rs = app.path().canonicalize().unwrap().join(FILE);
    let files = wasm.files.iter().map(|file| file.canonicalize().unwrap());
    assert!(files.into_iter().any(|file| file == app_rs));

    fs::write(app.path().join(FILE), APP.replace("Ok(())", "missing")).unwrap();
    let error = pkg.build(false).err().unwrap();
    assert!(
        error.starts_with("compile app.rs:\nerror[E0425]"),
        "{error}"
    );
    assert!(error.contains("app.rs:10:"), "{error}");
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
        plans: None,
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
        plans: None,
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
        plans: None,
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
        plans: None,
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
        plans: None,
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

    // `@file:` annotations compile cleanly in the default package (`ExactAppEntry`), while a
    // `package` line is refused with one sentence.
    let annotated_kt = format!("@file:Suppress(\"UNUSED_PARAMETER\")\n{app_kt}");
    fs::write(app.path().join("app.kt"), &annotated_kt).unwrap();
    let annotated = pkg.build(false).unwrap();
    assert!(annotated.library.is_file());
    fs::write(
        app.path().join("app.kt"),
        format!("package demo.notes\n{app_kt}"),
    )
    .unwrap();
    let pkg_err = pkg.build(false).err().unwrap();
    assert!(pkg_err.contains("package"), "{pkg_err}");

    // Production `exact_library_app` takes the first class loader, encodes exports once, and
    // refuses any different loader or NULL loader afterwards.
    #[cfg(target_os = "macos")]
    {
        let tools = kotlin::find_kotlin_tools().unwrap();
        let harness_c = work.path().join("loader_harness.c");
        fs::write(
            &harness_c,
            r#"#include "exact_library.h"
#include <jni.h>
#include <stdio.h>
#include <string.h>
extern const exact_library *exact_library_app(const exact_platform *);
static jobject make_loader(JNIEnv *env, const char *jar_a, const char *jar_b, const char *jar_c) {
    jclass file_cls = (*env)->FindClass(env, "java/io/File");
    jmethodID file_init = (*env)->GetMethodID(env, file_cls, "<init>", "(Ljava/lang/String;)V");
    jmethodID to_uri = (*env)->GetMethodID(env, file_cls, "toURI", "()Ljava/net/URI;");
    jclass uri_cls = (*env)->FindClass(env, "java/net/URI");
    jmethodID to_url = (*env)->GetMethodID(env, uri_cls, "toURL", "()Ljava/net/URL;");
    jclass url_cls = (*env)->FindClass(env, "java/net/URL");
    jobjectArray urls = (*env)->NewObjectArray(env, 3, url_cls, NULL);
    const char *jars[3] = {jar_a, jar_b, jar_c};
    for (int i = 0; i < 3; i++) {
        jobject f = (*env)->NewObject(env, file_cls, file_init, (*env)->NewStringUTF(env, jars[i]));
        if ((*env)->ExceptionCheck(env)) return NULL;
        jobject uri = (*env)->CallObjectMethod(env, f, to_uri);
        if ((*env)->ExceptionCheck(env)) return NULL;
        jobject u = (*env)->CallObjectMethod(env, uri, to_url);
        if ((*env)->ExceptionCheck(env)) return NULL;
        (*env)->SetObjectArrayElement(env, urls, i, u);
        if ((*env)->ExceptionCheck(env)) return NULL;
    }
    jclass ucl = (*env)->FindClass(env, "java/net/URLClassLoader");
    jmethodID ucl_init = (*env)->GetMethodID(env, ucl, "<init>", "([Ljava/net/URL;Ljava/lang/ClassLoader;)V");
    jobject res = (*env)->NewObject(env, ucl, ucl_init, urls, NULL);
    return (*env)->ExceptionCheck(env) ? NULL : res;
}
int main(int argc, char **argv) {
    if (argc < 4) return 10;
    JavaVM *vm = NULL; JNIEnv *env = NULL;
    JavaVMOption opts[1] = { {"-Xcheck:jni", NULL} };
    JavaVMInitArgs args = { JNI_VERSION_1_6, 1, opts, JNI_FALSE };
    if (JNI_CreateJavaVM(&vm, (void **)&env, &args) != JNI_OK) return 11;
    jobject l1 = make_loader(env, argv[1], argv[2], argv[3]);
    jobject l2 = make_loader(env, argv[1], argv[2], argv[3]);
    if (!l1 || !l2) return 12;
    exact_platform p1 = { vm, l1 };
    exact_platform p2 = { vm, l2 };
    exact_platform pnull = { vm, NULL };
    const exact_library *lib1 = exact_library_app(&p1);
    if (!lib1 || lib1->exports.length <= 5) return 13;
    const uint8_t *exp_ptr = lib1->exports.data;
    const exact_library *lib1_again = exact_library_app(&p1);
    if (lib1_again != lib1 || lib1_again->exports.data != exp_ptr) return 14;
    if (exact_library_app(&p2) != NULL) return 15;
    if (exact_library_app(&pnull) != NULL) return 16;
    printf("EXACT_LIBRARY_APP_OK\n");
    return 0;
}
"#,
        )
        .unwrap();
        let harness_bin = work.path().join("loader_harness");
        let jvm_lib_dir = tools.java_home.join("lib/server");
        let mut cc = Command::new("xcrun");
        cc.args(["clang", "-std=c11", "-I"])
            .arg(root.join("app-library/abi/include"))
            .arg("-I")
            .arg(tools.java_home.join("include"))
            .arg("-I")
            .arg(tools.java_home.join("include/darwin"))
            .arg(&harness_c)
            .arg(&annotated.library)
            .arg(format!("-L{}", jvm_lib_dir.display()))
            .arg(format!("-Wl,-rpath,{}", jvm_lib_dir.display()))
            .args(["-ljvm", "-o"])
            .arg(&harness_bin);
        run(cc, "link exact_library_app loader harness").unwrap();
        let out = Command::new(&harness_bin)
            .arg(work.path().join("kotlin/exact-app.jar"))
            .arg(work.path().join("kotlin/app.jar"))
            .arg(&tools.stdlib_jar)
            .output()
            .unwrap();
        assert!(
            out.status.success()
                && String::from_utf8_lossy(&out.stdout).trim() == "EXACT_LIBRARY_APP_OK",
            "loader harness failed: status={:?} stdout={} stderr={}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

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
        plans: None,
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

    // Exercises string templates (`"Hello, $who!"`), SAM lambda (`Runnable`), and Kotlin lambda
    // (`.map { ... }`) in the default package (`ExactAppEntry`).
    let app_kt = r#"import exact.app.*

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

    // 2. Verify AppCodeKotlinDev.kt compiles against android.jar with ChildFirstDexLoader
    // subclassing PathClassLoader and overriding loadClass(String, Boolean).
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
    run(kc, "compile AppCodeKotlinDev against android.jar").unwrap();
    let javap = tools.java_home.join("bin/javap");
    let inspect = Command::new(&javap)
        .args(["-p", "-cp"])
        .arg(format!(
            "{}{sep}{}",
            loader_jar.display(),
            android_jar.display()
        ))
        .arg("exact.android.ChildFirstDexLoader")
        .output()
        .unwrap();
    let sig = String::from_utf8_lossy(&inspect.stdout);
    assert!(
        inspect.status.success()
            && sig.contains("extends dalvik.system.PathClassLoader")
            && sig.contains("loadClass(java.lang.String, boolean)"),
        "unexpected ChildFirstDexLoader signature:\nstdout={sig}\nstderr={}",
        String::from_utf8_lossy(&inspect.stderr)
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

#[test]
fn services_need_is_empty_when_compiled_code_uses_no_service() {
    let app = tempfile::tempdir().unwrap();
    fs::write(
        app.path().join("Cargo.toml"),
        "[dependencies]\nitoa = \"1\"\n",
    )
    .unwrap();
    fs::create_dir_all(app.path().join("assets")).unwrap();
    fs::write(app.path().join("assets/logo.txt"), "hello").unwrap();
    fs::write(
        app.path().join("app.ts"),
        "export function tsRefresh() { return 'ok'; }\n",
    )
    .unwrap();
    // Comments and string literals mentioning services must not pull any host service in.
    fs::write(
        app.path().join("app.rs"),
        r##"use exact_app::Error;

// secrets::read("tok") files::dirs() sleep(1) background::register("x") life::state()
/* exact_app::life() EXACT_SECRET_READ */
exact_app::export!(PureApp: greet);

#[derive(Default)]
struct PureApp;

impl PureApp {
    async fn greet(&self) -> Result<String, Error> {
        let _note = "secrets::read files::dirs sleep(1) background::register life::state";
        let _raw = r#"exact_app::secrets exact_app::background"#;
        Ok("plain".into())
    }
}
"##,
    )
    .unwrap();
    let manifest = serde_json::json!({
        "app": { "id": "dev.exact.pure", "name": "Pure" },
        "grants": ["secret.keep ts_token", "background.sync"],
        "background_tasks": [{ "id": "sync", "kind": "refresh", "handler": "tsRefresh" }]
    });
    assert_eq!(
        services_need(app.path(), &manifest),
        ServicesNeed::default()
    );
    check_service_grants(app.path(), &serde_json::Value::Null, Some(Host::Ios)).unwrap();
    check_service_grants(app.path(), &serde_json::Value::Null, Some(Host::Android)).unwrap();
    check_service_grants(app.path(), &serde_json::Value::Null, Some(Host::Web)).unwrap();
}

#[test]
fn services_need_detects_each_service_precisely_across_languages() {
    let manifest = serde_json::json!({});

    // Rust helper module under src/ activates only the service it calls.
    let rs = tempfile::tempdir().unwrap();
    fs::write(
        rs.path().join("app.rs"),
        "mod helper;\nexact_app::export!(A: ping);\n#[derive(Default)] struct A;\n",
    )
    .unwrap();
    fs::create_dir_all(rs.path().join("src")).unwrap();
    fs::write(
        rs.path().join("src/helper.rs"),
        "pub async fn go() { let _ = exact_app::files::dirs().await; }\n",
    )
    .unwrap();
    assert_eq!(
        services_need(rs.path(), &manifest),
        ServicesNeed {
            files: true,
            ..Default::default()
        }
    );

    // Exported background_tasks handler activates background even without calling background::*.
    let bg_manifest = serde_json::json!({
        "background_tasks": [{ "id": "sync", "kind": "refresh", "handler": "ping" }]
    });
    assert!(services_need(rs.path(), &bg_manifest).background);

    // C, Swift, and Kotlin each activate only the service they use.
    let c = tempfile::tempdir().unwrap();
    fs::write(
        c.path().join("app.c"),
        "/* EXACT_SECRET_READ */\nEXACT_EXPORT(a, b, c, d, \"t\")\nint f() { return EXACT_TIMER_SET; }\n",
    )
    .unwrap();
    assert_eq!(
        services_need(c.path(), &manifest),
        ServicesNeed {
            timers: true,
            ..Default::default()
        }
    );

    let swift = tempfile::tempdir().unwrap();
    fs::write(
        swift.path().join("app.swift"),
        "let exactApp = exactExport(A.self, \"s\")\nfunc f() async throws { _ = try await Secrets.read(\"k\") }\n",
    )
    .unwrap();
    assert_eq!(
        services_need(swift.path(), &manifest),
        ServicesNeed {
            secrets: true,
            ..Default::default()
        }
    );

    let kt = tempfile::tempdir().unwrap();
    fs::write(
        kt.path().join("app.kt"),
        "val exactApp = exactExport(::A, \"l\")\nsuspend fun f() { Life.state() }\n",
    )
    .unwrap();
    assert_eq!(
        services_need(kt.path(), &manifest),
        ServicesNeed {
            life: true,
            ..Default::default()
        }
    );
}

#[test]
fn check_service_grants_names_every_missing_grant_and_setting() {
    let dir = tempfile::tempdir().unwrap();
    let write_rs = |body: &str| {
        fs::write(
            dir.path().join("app.rs"),
            format!("exact_app::export!(A: run);\n{body}\n"),
        )
        .unwrap();
    };
    let empty = serde_json::json!({});

    // Missing net.fetch
    write_rs("async fn f() { let _ = exact_app::http::get(\"https://a.test\").send().await; }");
    let err = check_service_grants(dir.path(), &empty, None).unwrap_err();
    assert!(err.contains("net.fetch"), "{err}");
    let with_fetch = serde_json::json!({ "grants": ["net.fetch https://a.test"] });
    check_service_grants(dir.path(), &with_fetch, Some(Host::Ios)).unwrap();

    // Missing secret.keep + Web refusal
    write_rs("async fn f() { let _ = exact_app::secrets::read(\"tok\").await; }");
    let err = check_service_grants(dir.path(), &empty, Some(Host::Android)).unwrap_err();
    assert!(err.contains("secret.keep"), "{err}");
    let web_err = check_service_grants(dir.path(), &empty, Some(Host::Web)).unwrap_err();
    assert!(web_err.to_lowercase().contains("web"), "{web_err}");
    let with_secret = serde_json::json!({ "grants": ["secret.keep tok"] });
    check_service_grants(dir.path(), &with_secret, Some(Host::Ios)).unwrap();

    // Missing NSFaceIDUsageDescription on iOS for biometric unlock
    write_rs(
        "async fn f() { let o = exact_app::secrets::Options::new().unlock(exact_app::secrets::UnlockPolicy::UserPresence); let _ = exact_app::secrets::read_with(\"tok\", &o).await; }",
    );
    let err = check_service_grants(dir.path(), &with_secret, Some(Host::Ios)).unwrap_err();
    assert!(
        err.contains("apple.permissions.NSFaceIDUsageDescription"),
        "{err}"
    );
    check_service_grants(dir.path(), &with_secret, Some(Host::Android)).unwrap();
    let with_face = serde_json::json!({
        "grants": ["secret.keep tok"],
        "apple": { "permissions": { "NSFaceIDUsageDescription": "Unlock secret" } }
    });
    check_service_grants(dir.path(), &with_face, Some(Host::Ios)).unwrap();

    // Missing host.ios.keychainGroups for shared access group
    write_rs(
        "async fn f() { let o = exact_app::secrets::Options::new().access_group(\"TEAM.shared\"); let _ = exact_app::secrets::read_with(\"tok\", &o).await; }",
    );
    let err = check_service_grants(dir.path(), &with_secret, Some(Host::Ios)).unwrap_err();
    assert!(err.contains("host.ios.keychainGroups"), "{err}");
    let with_kc = serde_json::json!({
        "grants": ["secret.keep tok"],
        "host": { "ios": { "keychainGroups": ["org.example.shared"] } }
    });
    check_service_grants(dir.path(), &with_kc, Some(Host::Ios)).unwrap();

    // Missing host.ios.appGroups / host.macos.appGroups when reading dirs.shared
    write_rs("async fn f() { let d = exact_app::files::dirs().await.unwrap(); let _ = d.shared; }");
    let ios_err = check_service_grants(dir.path(), &empty, Some(Host::Ios)).unwrap_err();
    assert!(ios_err.contains("host.ios.appGroups"), "{ios_err}");
    let mac_err = check_service_grants(dir.path(), &empty, Some(Host::Macos)).unwrap_err();
    assert!(mac_err.contains("host.macos.appGroups"), "{mac_err}");
    let with_groups = serde_json::json!({
        "host": {
            "ios": { "appGroups": ["group.org.example.shared"] },
            "macos": { "appGroups": ["TEAM.group.org.example.shared"] }
        }
    });
    check_service_grants(dir.path(), &with_groups, Some(Host::Ios)).unwrap();
    check_service_grants(dir.path(), &with_groups, Some(Host::Macos)).unwrap();

    // Missing background.sync, missing background_tasks on iOS/Android, and Web refusal
    write_rs(
        "async fn f() { let _ = exact_app::background::register(\"sync\", &exact_app::background::TaskSpec::refresh(\"tick\")).await; }",
    );
    let err = check_service_grants(dir.path(), &empty, None).unwrap_err();
    assert!(err.contains("background.sync"), "{err}");
    let web_err = check_service_grants(dir.path(), &empty, Some(Host::Web)).unwrap_err();
    assert!(web_err.to_lowercase().contains("web"), "{web_err}");
    let bg_grant_only = serde_json::json!({ "grants": ["background.sync"] });
    check_service_grants(dir.path(), &bg_grant_only, None).unwrap();
    for host in [Host::Ios, Host::Android] {
        let err = check_service_grants(dir.path(), &bg_grant_only, Some(host)).unwrap_err();
        assert!(err.contains("background_tasks"), "{host:?}: {err}");
    }
    let bg_full = serde_json::json!({
        "grants": ["background.sync"],
        "background_tasks": [{ "id": "sync", "kind": "refresh", "handler": "tick" }]
    });
    check_service_grants(dir.path(), &bg_full, Some(Host::Ios)).unwrap();
    check_service_grants(dir.path(), &bg_full, Some(Host::Android)).unwrap();
}
