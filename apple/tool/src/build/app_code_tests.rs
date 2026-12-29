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

fn app(text: &str) -> tempfile::TempDir {
    let app = tempfile::tempdir().unwrap();
    fs::write(app.path().join(FILE), text).unwrap();
    app
}

#[test]
fn the_export_line_names_the_sources_of_app_rs() {
    assert_eq!(sources(app(APP).path()).unwrap(), ["notes", "addNote"]);
    let wrapped = APP.replace("notes, addNote", "\n    notes,\n    addNote,\n");
    assert_eq!(sources(app(&wrapped).path()).unwrap(), ["notes", "addNote"]);
    let commented = APP.replace("\nexact_app::export!", "\n// exact_app::export!");
    let refusal = sources(app(&commented).path()).unwrap_err();
    assert!(refusal.contains("exact_app::export!(Notes: notes, addNote);"));
    let empty = tempfile::tempdir().unwrap();
    assert!(sources(empty.path()).unwrap().is_empty());
}

/// Links the objects of a release into a C program, which calls the library as Exact does.
#[cfg(target_os = "macos")]
#[test]
fn a_release_links_app_rs_with_its_grants_and_hides_its_other_names() {
    let app = app(APP);
    let work = tempfile::tempdir().unwrap();
    let manifest = serde_json::json!({"grants": ["net.fetch https://notes.example", "x \"y\""]});
    assert!(sends(&manifest) && !sends(&serde_json::json!({"grants": ["x"]})));
    let target = "aarch64-apple-darwin";
    let build = Build {
        app: app.path(),
        manifest: &manifest,
        work: work.path().to_owned(),
        target,
        minimum: "14.0",
    };
    let [entry, object] = build.objects().unwrap();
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
        target: "aarch64-apple-darwin",
        minimum: "14.0",
    };
    let error = build.cargo(false).unwrap_err();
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
        let [entry, object] = device_build.objects_for(release).unwrap();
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
