use super::*;
use exact_library_build::FILE;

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

fn app(text: &str) -> tempfile::TempDir {
    let app = tempfile::tempdir().unwrap();
    fs::write(app.path().join(FILE), text).unwrap();
    app
}

/// Links the objects of a release into a C program, which calls the library as Exact does.
#[cfg(target_os = "macos")]
#[test]
fn a_release_links_app_rs_with_its_grants_and_hides_its_other_names() {
    let app = app(APP);
    let work = tempfile::tempdir().unwrap();
    let manifest = serde_json::json!({"grants": ["net.fetch https://notes.example", "x \"y\""]});
    assert!(sends(
        &serde_json::json!({"grants": ["net.fetch\thttps://x"]})
    ));
    assert!(sends(&manifest) && !sends(&serde_json::json!({"grants": ["x"]})));
    let target = &format!("{}-apple-darwin", std::env::consts::ARCH);
    let build = Build {
        app: app.path(),
        manifest: &manifest,
        work: work.path().to_owned(),
        target,
        minimum: "14.0",
    };
    let [entry, object] = build.objects(true).unwrap();
    let host = work.path().join("host.c");
    let text = r#"#include <stdio.h>
#include <stdint.h>
struct libraries { const uint32_t *(*const *entries)(const void *); size_t count; const char *grants; size_t length; };
const struct libraries *exact_app_libraries(void);
int main(void) {
  const struct libraries *app = exact_app_libraries();
  printf("%zu %u %.*s", app->count, *app->entries[0](&(void *[2]){0}), (int)app->length, app->grants);
}
"#;
    fs::write(&host, text).unwrap();
    let mut link = build.clang().unwrap();
    link.args([&host, &entry, &object])
        .args(["-liconv", "-o"])
        .arg(work.path().join("host"));
    run(link, "link").unwrap();
    let host = work.path().join("host").display().to_string();
    assert_eq!(
        crate::run(&host, &[]).unwrap(),
        "1 1 net.fetch https://notes.example\nx \"y\""
    );
    let names = crate::run(
        "xcrun",
        &strings(&["nm", "-gUj", &object.display().to_string()]),
    );
    let names = names.unwrap();
    let mut names: Vec<_> = names.lines().collect();
    names.sort_unstable();
    assert_eq!(names, ["_exact_library_app", "_rust_eh_personality"]);
}

#[test]
fn an_error_in_app_rs_is_the_compilers_own() {
    let app = app(&APP.replace("Value::Unit", "missing"));
    let work = tempfile::tempdir().unwrap();
    let build = Build {
        app: app.path(),
        manifest: &serde_json::Value::Null,
        work: work.path().to_owned(),
        target: &format!("{}-apple-darwin", std::env::consts::ARCH),
        minimum: "14.0",
    };
    let error = build.cargo(false).err().unwrap();
    assert!(
        error.starts_with("compile app.rs:\nerror[E0425]"),
        "{error}"
    );
    assert!(error.contains("app.rs:14:"), "{error}");
}

#[test]
fn check_ios_refuses_unsupported_combinations() {
    let dir = app(APP);
    let plain = contract::Manifest::default();
    assert_eq!(
        check_ios(dir.path(), &plain, false, false).unwrap(),
        ["notes", "addNote"]
    );
    assert_eq!(
        check_ios(dir.path(), &plain, true, false).unwrap_err(),
        NO_COLLECTIONS
    );
    assert_eq!(
        check_ios(dir.path(), &plain, false, true).unwrap_err(),
        NO_CANVAS
    );

    let with_manifest = |mut json: serde_json::Value| {
        json["app"] = serde_json::json!({"id": "dev.exact.test", "name": "Test"});
        fs::write(dir.path().join("app.json"), json.to_string()).unwrap();
        contract::Manifest::read(dir.path()).unwrap()
    };
    assert_eq!(
        check_ios(
            dir.path(),
            &with_manifest(serde_json::json!({"rust": {"module": {"package": "data"}}})),
            false,
            false
        )
        .unwrap_err(),
        NO_QUERIES
    );
    assert_eq!(
        check_ios(
            dir.path(),
            &with_manifest(
                serde_json::json!({"dataActor": {"scope": "session-reset", "sources": ["notes"]}})
            ),
            false,
            false
        )
        .unwrap_err(),
        NO_DATA_ACTOR
    );
    assert_eq!(
        check_ios(
            dir.path(),
            &with_manifest(serde_json::json!({"worlds": {"world": "game"}})),
            false,
            false
        )
        .unwrap_err(),
        NO_CANVAS
    );
    assert_eq!(
        check_ios(
            dir.path(),
            &with_manifest(serde_json::json!({
                "background_tasks": [{"id": "sync", "kind": "refresh", "handler": "sync"}]
            })),
            false,
            false
        )
        .unwrap_err(),
        NO_BACKGROUND_TASKS
    );

    fs::write(dir.path().join("delivery.json"), "{}").unwrap();
    assert_eq!(
        check_ios(dir.path(), &plain, false, false).unwrap_err(),
        NO_DELIVERY
    );
}

#[cfg(target_os = "macos")]
#[test]
fn ios_simulator_bundles_a_reusable_dylib_and_device_isolates_static_objects() {
    let app = app(APP);
    let work = tempfile::tempdir().unwrap();
    let manifest = serde_json::json!({"grants": ["net.fetch http://127.0.0.1:9"]});

    let sim_build = Build {
        app: app.path(),
        manifest: &manifest,
        work: work.path().join("sim"),
        target: "aarch64-apple-ios-sim",
        minimum: "16.0",
    };
    let first = work.path().join("First.app");
    let second = work.path().join("Second.app");
    sim_build.bundle(&first).unwrap();
    sim_build.bundle(&second).unwrap();
    let dylib = first.join(IOS_BUNDLED);
    assert!(dylib.is_file());
    assert_eq!(
        fs::read(&dylib).unwrap(),
        fs::read(second.join(IOS_BUNDLED)).unwrap()
    );
    let exported = crate::run(
        "xcrun",
        &strings(&["nm", "-gUj", &dylib.display().to_string()]),
    )
    .unwrap();
    assert_eq!(
        exported.lines().collect::<Vec<_>>(),
        ["_exact_app_libraries"]
    );

    let device_build = Build {
        app: app.path(),
        manifest: &manifest,
        work: work.path().join("device"),
        target: "aarch64-apple-ios",
        minimum: "16.0",
    };
    for release in [false, true] {
        let [entry, object] = device_build.objects(release).unwrap();
        assert!(entry.is_file());
        let names = crate::run(
            "xcrun",
            &strings(&["nm", "-gUj", &object.display().to_string()]),
        )
        .unwrap();
        let mut names: Vec<_> = names.lines().collect();
        names.sort_unstable();
        assert_eq!(names, ["_exact_library_app", "_rust_eh_personality"]);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_development_library_is_signed_and_names_what_it_was_compiled_from() {
    let app = app(&APP.replace(
        "use std::rc::Rc;",
        "use std::rc::Rc;\n#[path = \"shared part.rs\"]\nmod shared;",
    ));
    let app = app.path().canonicalize().unwrap();
    fs::write(app.join("shared part.rs"), "").unwrap();
    let work = tempfile::tempdir().unwrap();
    let build = Build {
        app: &app,
        manifest: &serde_json::Value::Null,
        work: work.path().to_owned(),
        target: &format!("{}-apple-darwin", std::env::consts::ARCH),
        minimum: "14.0",
    };
    let bundle = work.path().join("A.app");
    let files = build.bundle(&bundle).unwrap();
    assert!(files.contains(&app.join("shared part.rs")), "{files:?}");
    let library = bundle.join(BUNDLED).display().to_string();
    crate::run("codesign", &strings(&["--verify", "--strict", &library])).unwrap();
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
#[test]
fn a_c_release_links_with_grants_and_hides_other_names_and_dev_dylib_is_signed() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("app.c"), APP_C).unwrap();
    let work = tempfile::tempdir().unwrap();
    let manifest = serde_json::json!({"grants": ["net.fetch http://127.0.0.1:4799"]});
    let target = &format!("{}-apple-darwin", std::env::consts::ARCH);
    let build = Build {
        app: dir.path(),
        manifest: &manifest,
        work: work.path().to_owned(),
        target,
        minimum: "14.0",
    };

    let [entry, object] = build.objects(true).unwrap();
    let host = work.path().join("host.c");
    let text = r#"#include <stdio.h>
#include <stdint.h>
struct libraries { const uint32_t *(*const *entries)(const void *); size_t count; const char *grants; size_t length; };
const struct libraries *exact_app_libraries(void);
int main(void) {
  const struct libraries *app = exact_app_libraries();
  printf("%zu %u %.*s", app->count, *app->entries[0](&(void *[2]){0}), (int)app->length, app->grants);
}
"#;
    fs::write(&host, text).unwrap();
    let mut link = build.clang().unwrap();
    link.args([&host, &entry, &object])
        .arg("-o")
        .arg(work.path().join("host"));
    run(link, "link").unwrap();
    assert_eq!(
        crate::run(&work.path().join("host").display().to_string(), &[]).unwrap(),
        "1 1 net.fetch http://127.0.0.1:4799"
    );
    let names = crate::run(
        "xcrun",
        &strings(&["nm", "-gUj", &object.display().to_string()]),
    )
    .unwrap();
    assert_eq!(names.lines().collect::<Vec<_>>(), ["_exact_library_app"]);

    let bundle = work.path().join("C.app");
    let files = build.bundle(&bundle).unwrap();
    let app_c = dir.path().canonicalize().unwrap().join("app.c");
    assert!(
        files
            .iter()
            .filter_map(|p| p.canonicalize().ok())
            .any(|p| p == app_c),
        "{files:?}"
    );
    let library = bundle.join(BUNDLED).display().to_string();
    crate::run("codesign", &strings(&["--verify", "--strict", &library])).unwrap();
}

const APP_SWIFT: &str = r#"import ExactApp

final class Notes: App {
  init(afterFailure: Bool) {}

  func call(source: String, args: [Value], tables: [Table]) async throws -> Value {
    .text("hello")
  }
}

let exactApp = exactExport(Notes.self, "notes", "addNote")
"#;

#[cfg(target_os = "macos")]
#[test]
fn a_swift_release_links_with_grants_and_hides_other_names_and_dev_dylib_is_signed() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("app.swift"), APP_SWIFT).unwrap();
    let work = tempfile::tempdir().unwrap();
    let manifest = serde_json::json!({"grants": ["net.fetch http://127.0.0.1:4799"]});
    let target = &format!("{}-apple-darwin", std::env::consts::ARCH);
    let build = Build {
        app: dir.path(),
        manifest: &manifest,
        work: work.path().to_owned(),
        target,
        minimum: "14.0",
    };

    let [entry, object] = build.objects(true).unwrap();
    let host = work.path().join("host.c");
    let text = r#"#include <stdio.h>
#include <stdint.h>
struct libraries { const uint32_t *(*const *entries)(const void *); size_t count; const char *grants; size_t length; };
const struct libraries *exact_app_libraries(void);
int main(void) {
  const struct libraries *app = exact_app_libraries();
  printf("%zu %u %.*s", app->count, *app->entries[0](&(void *[2]){0}), (int)app->length, app->grants);
}
"#;
    fs::write(&host, text).unwrap();
    let sdk = build.sdk_path().unwrap();
    let mut link = build.clang().unwrap();
    link.args([&host, &entry, &object])
        .arg("-L")
        .arg(sdk.join("usr/lib/swift"))
        .args(["-L", "/usr/lib/swift", "-Wl,-rpath,/usr/lib/swift"])
        .arg("-o")
        .arg(work.path().join("host"));
    run(link, "link").unwrap();
    assert_eq!(
        crate::run(&work.path().join("host").display().to_string(), &[]).unwrap(),
        "1 1 net.fetch http://127.0.0.1:4799"
    );
    let names = crate::run(
        "xcrun",
        &strings(&["nm", "-gUj", &object.display().to_string()]),
    )
    .unwrap();
    assert_eq!(names.lines().collect::<Vec<_>>(), ["_exact_library_app"]);

    let bundle = work.path().join("Swift.app");
    let files = build.bundle(&bundle).unwrap();
    let app_swift = dir.path().canonicalize().unwrap().join("app.swift");
    assert!(
        files
            .iter()
            .filter_map(|p| p.canonicalize().ok())
            .any(|p| p == app_swift),
        "{files:?}"
    );
    let library = bundle.join(BUNDLED).display().to_string();
    crate::run("codesign", &strings(&["--verify", "--strict", &library])).unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn ios_simulator_and_device_build_c_and_swift_and_refuse_kotlin_or_duplicates() {
    let manifest = serde_json::json!({"grants": ["net.fetch http://127.0.0.1:9"]});
    for (file, body) in [("app.c", APP_C), ("app.swift", APP_SWIFT)] {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(file), body).unwrap();
        let parsed = contract::Manifest::default();
        assert_eq!(
            check_ios(dir.path(), &parsed, false, false).unwrap(),
            ["notes", "addNote"]
        );

        let work = tempfile::tempdir().unwrap();
        let sim_build = Build {
            app: dir.path(),
            manifest: &manifest,
            work: work.path().join("sim"),
            target: "aarch64-apple-ios-sim",
            minimum: "16.0",
        };
        let bundle = work.path().join("Sim.app");
        let files = sim_build.bundle(&bundle).unwrap();
        let canonical = dir.path().canonicalize().unwrap().join(file);
        assert!(
            files
                .iter()
                .filter_map(|p| p.canonicalize().ok())
                .any(|p| p == canonical),
            "{file}: {files:?}"
        );
        let dylib = bundle.join(IOS_BUNDLED);
        assert!(dylib.is_file(), "{file}: missing dylib");
        let exported = crate::run(
            "xcrun",
            &strings(&["nm", "-gUj", &dylib.display().to_string()]),
        )
        .unwrap();
        assert_eq!(
            exported.lines().collect::<Vec<_>>(),
            ["_exact_app_libraries"],
            "{file}"
        );

        let device_build = Build {
            app: dir.path(),
            manifest: &manifest,
            work: work.path().join("device"),
            target: "aarch64-apple-ios",
            minimum: "16.0",
        };
        let [entry, object] = device_build.objects(true).unwrap();
        assert!(entry.is_file(), "{file}: missing entry");
        let names = crate::run(
            "xcrun",
            &strings(&["nm", "-gUj", &object.display().to_string()]),
        )
        .unwrap();
        assert_eq!(
            names.lines().collect::<Vec<_>>(),
            ["_exact_library_app"],
            "{file}"
        );
    }

    // Refusals on iOS: app.kt and two compiled files together.
    let parsed = contract::Manifest::default();
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("app.kt"),
        "val exactApp = exactExport(::Notes, \"notes\")\n",
    )
    .unwrap();
    let kt_err = check_ios(dir.path(), &parsed, false, false).unwrap_err();
    assert!(
        kt_err.contains("app.kt") && kt_err.contains("iOS"),
        "{kt_err}"
    );

    fs::remove_file(dir.path().join("app.kt")).unwrap();
    fs::write(dir.path().join("app.c"), APP_C).unwrap();
    fs::write(dir.path().join("app.swift"), APP_SWIFT).unwrap();
    let dup_err = check_ios(dir.path(), &parsed, false, false).unwrap_err();
    assert!(
        dup_err.contains("app.c") && dup_err.contains("app.swift"),
        "{dup_err}"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn resident_preflight_accepts_app_swift_as_compiled_app_code_not_loose_swift() {
    use crate::build::resident::{InteractiveHost, Resident};
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("app.contract"),
        "component App:\n  resource greeting = notes() as shape string\n  view:\n    text greeting\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("app.json"),
        r#"{"app":{"id":"dev.exact.swift.resident","name":"SwiftResident"}}"#,
    )
    .unwrap();
    fs::write(dir.path().join("app.swift"), APP_SWIFT).unwrap();
    let preview = Resident::preflight_interactive("test-swift", dir.path()).unwrap();
    assert!(
        matches!(preview.host, InteractiveHost::Resident),
        "expected Resident host for app.swift, got {:?}",
        preview.host
    );

    // Another loose .swift file beside app.contract is still rejected by the resident host.
    fs::write(dir.path().join("Helper.swift"), "struct Helper {}\n").unwrap();
    let preview = Resident::preflight_interactive("test-swift", dir.path()).unwrap();
    assert!(
        matches!(preview.host, InteractiveHost::Standalone(_)),
        "loose Helper.swift should not use Resident host: {:?}",
        preview.host
    );
}
