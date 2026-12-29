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
    let first = "exact_app::export!(crate::Notes: notes);";
    assert_eq!(sources(app(first).path()).unwrap(), ["notes"]);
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
    let mut link = build.clang();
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
    let error = build.cargo(false).unwrap_err();
    assert!(
        error.starts_with("compile app.rs:\nerror[E0425]"),
        "{error}"
    );
    assert!(error.contains("app.rs:14:"), "{error}");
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
