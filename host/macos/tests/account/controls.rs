use crate::build::*;

fn account_app(contract: &str) -> tempfile::TempDir {
    let app = tempfile::tempdir().unwrap();
    let notes = root().join("apps/notes/release");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(notes.join("app.json")).unwrap()).unwrap();
    manifest["host"]["macos"]["keyboardNavigation"] = true.into();
    fs::write(app.path().join("app.json"), manifest.to_string()).unwrap();
    fs::copy(
        format!("tests/account/{contract}.contract"),
        app.path().join("app.contract"),
    )
    .unwrap();
    app
}

#[test]
fn account_controls_post_to_the_mounted_view() {
    controls_post_to_the_mounted_view("platform");
    let header = controls_post_to_the_mounted_view("uniform");
    assert!(header.contains("exact_account_view_font_ref("));
}

fn controls_post_to_the_mounted_view(renderer: &str) -> String {
    let app = account_app("controls");
    let manifest = app.path().join("app.json");
    let mut json: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    json["renderer"] = renderer.into();
    fs::write(manifest, json.to_string()).unwrap();
    let presented = compile_presented_app(app.path(), None, false).unwrap();
    let mut config = MacosAppConfig::load(app.path()).unwrap();
    let selected = presented.select(&mut config, false);
    let (header, swift) = emit_links(&selected);
    assert!(swift.contains("exact_session_native_decision("));
    assert!(
        swift.contains("let exact_session_native_decision = exact_account_view_native_decision")
    );
    assert!(header.contains("bool exact_account_view_native("));
    assert!(swift.contains("exact_account_view_native(session, &t, kind, request"));
    assert!(!swift.contains("exact_origin_view_native("));
    header
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "links the AppKit account archive and its Swift controls"]
fn macos_account_controls_link() {
    let app = with_login_setting(account_app("controls"));
    build_app(
        app.path(),
        &crate::MacosBuildOptions {
            release: true,
            unsigned: true,
            ..Default::default()
        },
    )
    .unwrap();
}

/// The app with a switch above its sign-in that opens it at login.
fn with_login_setting(app: tempfile::TempDir) -> tempfile::TempDir {
    use exact_module_schema::local::login_item::PACKAGE_ID;
    let manifest = app.path().join("app.json");
    let mut json: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    json["packages"] = serde_json::json!([PACKAGE_ID]);
    fs::write(manifest, json.to_string()).unwrap();
    let path = app.path().join("app.contract");
    let mut source = fs::read_to_string(&path).unwrap();
    let import = format!("use loginItem, setLoginItem, LoginItem from \"{PACKAGE_ID}\"\n");
    let setting = r#"  resource opens = loginItem() as shape LoginItem
  mutation opening as shape LoginItem
  action toggle(enabled: bool):
    send opening = setLoginItem(enabled=enabled)
"#;
    let control = r#"      input type="checkbox" switch checked=opens.enabled input=toggle aria-label="Open at login" testId="toggle"
"#;
    for (at, added) in [
        ("type Note", import.as_str()),
        ("  action ", setting),
        ("      if account.state", control),
    ] {
        let place = source.find(at).unwrap();
        source.insert_str(place, added);
    }
    fs::write(path, source).unwrap();
    app
}

fn login_notes() -> tempfile::TempDir {
    let notes = tempfile::tempdir().unwrap();
    let from = root().join("modules/packages/login-item/tests/notes");
    for name in ["app.contract", "app.json"] {
        fs::copy(from.join(name), notes.path().join(name)).unwrap();
    }
    notes
}

#[test]
fn a_collection_links_the_login_setting() {
    let notes = login_notes();
    let account = with_login_setting(account_app("controls"));
    for app in [&notes, &account] {
        let presented = compile_presented_app(app.path(), None, false).unwrap();
        let mut config = MacosAppConfig::load(app.path()).unwrap();
        let selected = presented.select(&mut config, false);
        assert!(selected.origin && selected.archive_plan.app_modules);
        let (header, swift) = emit_links(&selected);
        for op in ["take", "live", "issuer", "publish", "reply"] {
            assert!(
                header.contains(&format!("exact_origin_modules_{op}(")),
                "{op}"
            );
            let alias = format!("let exact_app_modules_{op} = exact_origin_modules_{op}\n");
            assert_eq!(swift.matches(&alias).count(), 1, "{op}");
        }
        assert!(!header.contains("exact_app_modules_"));
        assert!(!header.contains("exact_origin_modules_retire"));
    }
}

#[test]
fn a_local_collection_accepts_swift_alongside_login_but_still_checks_packages() {
    let notes = login_notes();
    let dir = notes.path();
    let manifest = dir.join("app.json");
    let mut json: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    let entry = dir.join("app.contract");
    let source = fs::read_to_string(&entry).unwrap();
    let module = dir.join("modules/one");
    fs::create_dir_all(module.join("macos")).unwrap();
    fs::write(
        module.join("module.contract"),
        "module:\n  read status() -> string\n",
    )
    .unwrap();
    fs::write(
        module.join("macos/One.swift"),
        r#"import ExactAppModules
import struct ExactModules.CallContext

final class OneModule: ExactModule {
  func status(context: CallContext, args: LocalOne_StatusArgs) async throws -> String {
    "ready"
  }
}
"#,
    )
    .unwrap();
    json["packages"]
        .as_array_mut()
        .unwrap()
        .push("local/one".into());
    fs::write(&manifest, json.to_string()).unwrap();
    let add = |import: &str, resource: &str| {
        let mixed = source.replace(
            "  resource login",
            &format!("  resource {resource}\n  resource login"),
        );
        fs::write(&entry, format!("use {import}\n{mixed}")).unwrap();
    };
    add(
        r#"status from "local/one""#,
        "label = status() as shape string",
    );
    let (plan, map, origin, _) = compile_mapped_app(None, dir, None).unwrap();
    assert!(origin.is_some());
    crate::admit::check_build_plan(&plan, dir, &map, true, false, false).unwrap();

    let account = with_login_setting(account_app("controls"));
    let path = account.path().join("app.contract");
    let controls = fs::read_to_string(&path).unwrap();
    let controls = controls.replace(
        "  resource opens",
        "  resource label = status() as shape string\n  resource opens",
    );
    fs::write(path, format!("use status from \"local/one\"\n{controls}")).unwrap();
    let manifest_path = account.path().join("app.json");
    let mut account_json: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
    account_json["packages"] = json["packages"].clone();
    fs::write(manifest_path, account_json.to_string()).unwrap();
    fs::rename(dir.join("modules"), account.path().join("modules")).unwrap();
    let error = compile_mapped_app(None, account.path(), None)
        .err()
        .unwrap()
        .to_string();
    assert!(error.contains("app-owned Swift calls"), "{error}");

    let clipboard = exact_module_schema::local::clipboard::PACKAGE_ID;
    json["packages"][1] = clipboard.into();
    json["grants"] = serde_json::json!(["clipboard.read"]);
    fs::write(&manifest, json.to_string()).unwrap();
    add(
        &format!(r#"clipboardKinds, ClipboardKinds from "{clipboard}""#),
        "kinds = clipboardKinds() as shape ClipboardKinds",
    );
    let error = compile_mapped_app(None, dir, None)
        .err()
        .unwrap()
        .to_string();
    assert!(
        error.contains("clipboardKinds") && error.contains("without collections"),
        "{error}"
    );
}

#[test]
fn a_login_setting_does_not_admit_document_windows_in_a_collection() {
    for app in [login_notes(), with_login_setting(account_app("controls"))] {
        let dir = app.path();
        let manifest = dir.join("app.json");
        let mut json: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
        json["host"]["macos"]["document"] =
            serde_json::json!({"name":"Note","type":"dev.exact.login.note","extension":"note"});
        fs::write(manifest, json.to_string()).unwrap();
        let (plan, map, origin, account) = compile_mapped_app(None, dir, None).unwrap();
        assert!(origin.is_some());
        let refusal =
            crate::admit::check_build_plan(&plan, dir, &map, true, account.is_some(), false)
                .unwrap_err();
        assert_eq!(refusal[0].key.as_deref(), Some("host.macos.document"));
        assert!(
            refusal[0]
                .message
                .contains("needs a Swift module that calls openDocument"),
            "{refusal:?}"
        );
    }
}

#[test]
fn an_account_control_does_not_admit_other_inputs() {
    let app = account_app("controls");
    let path = app.path().join("app.contract");
    let source = fs::read_to_string(&path).unwrap().replace(
        "  action save:",
        "  action measure(w: number, h: number):\n    volume = w + h\n  action save:",
    );
    for (extra, expected) in [
        (
            r#"input type="date" value="2026-12-23" aria-label="Start""#,
            "Date",
        ),
        (r#"text "Size" resize=measure"#, "geometry observers"),
    ] {
        fs::write(
            &path,
            source.replace(
                "        button \"Save\"",
                &format!("        {extra}\n        button \"Save\""),
            ),
        )
        .unwrap();
        let compiled = contract::compile_path_collection_mapped(&path).unwrap();
        let error = crate::admit::admit_collection(&compiled).unwrap_err();
        assert!(error.contains(expected), "{error}");
    }
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "builds and clicks through the AppKit account product"]
fn account_list_clicks_open_links_and_select_rows() {
    use std::process::Command;
    let app = account_app("links");
    let compiled = compile_presented_app(app.path(), None, true).unwrap();
    let mut config = MacosAppConfig::load(app.path()).unwrap();
    let selected = compiled.select(&mut config, true);
    assert!(selected.archive_plan.account_windows && selected.archive_plan.list_selection);
    let work = compiler_work_dir(app.path()).unwrap();
    let envelope = compiled.origin_envelope.unwrap();
    let (archive, _, _) =
        build_origin(&work, &envelope, selected.clock, &selected.archive_plan).unwrap();
    fs::write(work.join("origin.plan"), envelope).unwrap();
    write_host_headers(&work, &selected, emit_links(&selected), false).unwrap();
    let (sdk, triple, clock) = compile_clock(&work, &config.minimum_os, false).unwrap();
    let mut sources = host_sources(&selected, &work, false);
    let entry = sources
        .iter_mut()
        .find(|p| p.ends_with("App.swift"))
        .unwrap();
    *entry = exact_apple_tool::build::embedded_delegate(entry, &work).unwrap();
    let probe = work.join("ListLinks");
    assert!(Command::new("xcrun")
        .args(swift_driver(&triple, &sdk))
        .args(swift_imports(&work))
        .args(swift_defines(&selected))
        .args(frameworks(&selected))
        .args(sources)
        .args([
            "tests/account/ListLinks.swift",
            "-whole-module-optimization",
            "-Xlinker",
            "-dead_strip"
        ])
        .args([clock, archive])
        .arg("-o")
        .arg(&probe)
        .status()
        .unwrap()
        .success());
    assert!(Command::new(probe)
        .env("HOME", &work)
        .env("CFFIXED_USER_HOME", &work)
        .current_dir(work)
        .arg("--exact-background")
        .status()
        .unwrap()
        .success());
}

#[test]
fn an_account_actor_accepts_separate_compiled_sources_and_refuses_direct_calls() {
    let app = account_app("controls");
    let dir = app.path();
    let manifest = dir.join("app.json");
    let mut json: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    json["dataActor"] = serde_json::json!({"scope":"session-reset","sources":["score"]});
    fs::write(manifest, json.to_string()).unwrap();
    let entry = dir.join("app.contract");
    let source = fs::read_to_string(&entry).unwrap();
    let mixed = source
        .replace("  resource wall", "  resource points = score() as shape number\n  resource label = fromRs() as shape string\n  resource wall")
        .replace(r#"text "Alerts""#, "text `${label} ${points}`");
    fs::write(entry, mixed).unwrap();
    fs::write(
        dir.join("app.rs"),
        "exact_app::export!(App: fromRs; best);\nfn best() -> f64 { 1.0 }\n",
    )
    .unwrap();
    let script = dir.join("app.ts");
    fs::write(&script, "export function score(): number { return 1 }").unwrap();
    let (plan, map, _, account) = compile_mapped_app(None, dir, None).unwrap();
    assert!(account.is_some());
    let check = || crate::admit::check_build_plan(&plan, dir, &map, true, true, true);
    check().unwrap();
    for (module, binding, expression) in [
        ("exact:app", "best", "best()"),
        ("exact:table", "table", "table.Note([]).length"),
    ] {
        fs::write(
            &script,
            format!("import {{ {binding} }} from '{module}';\nexport function score(): number {{ return {expression} }}"),
        ).unwrap();
        let error = check().unwrap_err();
        let reason = &error[0].message;
        assert!(
            reason.contains(module) && reason.contains("Contract"),
            "{reason}"
        );
    }
}

const RUST_SOURCES: &str = r#"#[derive(Default)]
struct App;
exact_app::export!(App: transcript, title);
impl App {
    async fn title(&self) -> Result<String, exact_app::Error> {
        Ok("Room".into())
    }
    async fn transcript(&self, out: exact_app::Stream <String>) -> Result<(), exact_app::Error> {
        out.send("general".into()).await
    }
}
"#;

#[test]
fn account_collection_refuses_compiled_streams_in_check_and_build() {
    check_account_export("transcript", &[("app.rs", RUST_SOURCES)]);
}

#[test]
fn account_collection_accepts_an_unused_compiled_stream() {
    check_account_export("title", &[("app.rs", RUST_SOURCES)]);
}

#[test]
fn account_collection_checks_the_rust_module_implementing_the_export() {
    check_account_export("transcript", &[
        ("app.rs", "mod streams;\n#[derive(Default)]\nstruct App;\nexact_app::export!(App: transcript);\n"),
        ("streams.rs", r#"impl super::App {
    pub async fn transcript(&self, out: exact_app::Stream<String>) -> Result<(), exact_app::Error> {
        out.send("general".into()).await
    }
}
"#),
    ]);
}

#[test]
fn a_rust_module_can_define_its_own_type_with_the_same_name() {
    let entry = format!("mod other;\n{RUST_SOURCES}");
    check_account_export(
        "title",
        &[
            ("app.rs", &entry),
            (
                "other.rs",
                r#"struct App;
impl App {
    async fn title(&self, out: exact_app::Stream<String>) -> Result<(), exact_app::Error> {
        out.send("Other".into()).await
    }
}
"#,
            ),
        ],
    );
}

const MIXED: &[(&str, &str)] = &[
    (
        "app.c",
        r#"#include "exact_types.h"
typedef struct { int unused; } Rooms;
static void title(Rooms *app, exact_call *call) {
    exact_answer_title(call, exact_str_lit("Room"));
}
EXACT_EXPORT(Rooms, title);
"#,
    ),
    (
        "app.cpp",
        r#"#include "exact_types.hpp"
struct Counts {
    exact::Task<void> ticks(exact::EveryStream<double> out) {
        co_await out.send(1.0);
    }
};
EXACT_EXPORT(Counts, ticks);
"#,
    ),
];

#[test]
fn account_collection_accepts_c_beside_a_cpp_stream() {
    check_account_export("title", MIXED);
}

#[test]
fn account_collection_refuses_the_cpp_stream_beside_c() {
    check_account_export("ticks", MIXED);
}

#[test]
fn account_collection_checks_only_the_exported_swift_class() {
    check_account_export(
        "title",
        &[
            (
                "app.swift",
                r#"import ExactApp
final class Rooms {
    func title() -> String { "Room" }
}
let exactApp = exactExport(Rooms.self, "title")
"#,
            ),
            (
                "Helper.swift",
                "import ExactApp\nfinal class Helper { func title(_ out: Stream<String>) {} }",
            ),
        ],
    );
}

#[test]
fn account_collection_finds_a_swift_stream_after_an_unrelated_method() {
    check_account_export(
        "transcript",
        &[(
            "app.swift",
            r#"import ExactApp
final class Helper { func transcript() -> String { "Room" } }
final class Rooms {}
extension Rooms {
    func transcript(_ out: Stream<String>) async throws { try await out.send("general") }
}
let exactApp = exactExport(Rooms.self, "transcript")
"#,
        )],
    );
}

#[test]
fn local_collection_selects_the_frame_pump_from_the_rust_export() {
    let app = tempfile::tempdir().unwrap();
    let dir = app.path();
    fs::write(
        dir.join("app.json"),
        r#"{"app":{"id":"dev.exact.mac.rooms","name":"Rooms"}}"#,
    )
    .unwrap();
    fs::write(dir.join("app.rs"), RUST_SOURCES).unwrap();
    fs::write(
        dir.join("app.contract"),
        r#"type Room = { id: string }
collection rooms: Room key id origin:
  order (id)
component App:
  resource caption = transcript() as shape string else empty()
  view:
    column:
      text caption
      list virtualized=true height=160 estimated-item-height=40:
        for room in rooms:
          row height=40:
            text room.id
"#,
    )
    .unwrap();
    let app = compile_presented_app(dir, None, true).unwrap();
    let mut config = MacosAppConfig::load(dir).unwrap();
    let manifest = contract::Manifest::read(dir).unwrap();
    let selected = select_session(&app, &mut config, true, dir, &manifest.json).unwrap();
    assert!(selected.archive_plan.app_services.streams);
    assert!(emit_links(&selected)
        .0
        .contains("exact_origin_app_calls_pump_frame"));
}

fn check_account_export(call: &str, files: &[(&str, &str)]) {
    let shape = if call == "ticks" { "number" } else { "string" };
    let app = account_app("controls");
    let dir = app.path();
    let entry = dir.join("app.contract");
    let source = fs::read_to_string(&entry)
        .unwrap()
        .replace(
            "  resource wall",
            &format!("  resource label = {call}() as shape {shape} else empty()\n  resource wall"),
        )
        .replace(r#"text "Alerts""#, "text `${label}`");
    fs::write(entry, source).unwrap();
    for (name, text) in files {
        fs::write(dir.join(name), text).unwrap();
    }
    let contract::PortCompiled::Collection(compiled) =
        contract::compile_path_ported_for_target(&dir.join("app.contract"), "macos").unwrap()
    else {
        panic!("expected collection")
    };
    if call == "title" {
        crate::admit::admit_collection(&compiled).unwrap();
        let presented = compile_presented_app(dir, None, true).unwrap();
        let mut config = MacosAppConfig::load(dir).unwrap();
        let manifest = contract::Manifest::read(dir).unwrap();
        let selected = select_session(&presented, &mut config, true, dir, &manifest.json).unwrap();
        assert!(selected.archive_plan.app_code);
        assert!(!selected.archive_plan.app_services.streams);
        return;
    }
    let message = crate::admit::admit_collection(&compiled).unwrap_err();
    assert!(
        message.contains("compiled streams")
            && message.contains("single value")
            && message.contains(call),
        "{message}"
    );
    let build = compile_presented_app(dir, None, true).err().unwrap();
    assert!(build.to_string().contains(&message), "{build}");
}

#[test]
fn a_collection_refuses_the_update_manifest_before_linking() {
    let app = login_notes();
    let dir = app.path();
    fs::write(dir.join("delivery.json"), "{}").unwrap();
    let (plan, map, origin, _) = compile_mapped_app(None, dir, None).unwrap();
    assert!(origin.is_some());
    let error = crate::admit::check_macos_product(&plan, dir, Some(&map), true, false, true, true)
        .unwrap_err();
    let message = &error[0].message;
    assert!(message.contains("Remove delivery.json"), "{message}");
    let build = compile_presented_app(dir, None, true).err().unwrap();
    assert!(build.to_string().contains(message), "{build}");
}
