#[test]
fn android_app_rs_refuses_unsupported_combinations_and_admits_standalone() {
    let app = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(app.path().join(name), text).unwrap();
    let app_json = r#"{"app":{"id":"dev.exact.notes","name":"Notes"},"grants":["net.fetch http://127.0.0.1:4799"]}"#;
    let contract =
        "component App:\n  resource g = greeting() as shape string\n  view:\n    text g\n";
    write("app.json", app_json);
    write("app.contract", contract);
    write(
        "app.rs",
        "use exact_app::Error;\n#[derive(Default)]\nstruct Notes;\nexact_app::export!(Notes: greeting);\nimpl Notes {\n    async fn greeting(&self) -> Result<String, Error> { Ok(\"hi\".into()) }\n}\n",
    );

    let run = |args: &[&str]| {
        let args: Vec<_> = args.iter().map(|s| s.to_string()).collect();
        crate::run(&args, app.path())
    };

    // Standalone app.rs passes both development and release checks.
    for args in [
        &["check", "android"][..],
        &["check", "android", "--release"][..],
    ] {
        let out = run(args);
        assert_eq!(out.result["ok"], true, "{args:?}: {:?}", out.findings);
    }

    // Signed updates (`delivery.json`) are refused in check and build.
    write("delivery.json", r#"{"target":"android-arm64"}"#);
    let delivery = run(&["check", "android"]);
    assert_eq!(delivery.result["ok"], false);
    assert!(
        delivery
            .findings
            .iter()
            .any(|f| f.message.contains("delivery.json")),
        "{:?}",
        delivery.findings
    );
    std::fs::remove_file(app.path().join("delivery.json")).unwrap();

    // Host pack is refused in check and build.
    let pack = run(&["check", "android", "--host-pack", "/tmp/pack"]);
    assert_eq!(pack.result["ok"], false);
    assert!(
        pack.findings
            .iter()
            .any(|f| f.message.contains("host pack")),
        "{:?}",
        pack.findings
    );
    let build_pack = run(&["build", "android", "--host-pack", "/tmp/pack"]);
    assert_eq!(build_pack.verdict, exact_op::Verdict::Findings);
    assert!(
        build_pack
            .findings
            .iter()
            .any(|f| f.message.contains("host pack")),
        "{:?}",
        build_pack.findings
    );

    // Collections with app.rs are refused.
    write(
        "app.contract",
        "type Note = { id: string, title: string }\ncollection notes: Note key id origin:\n  order (id asc)\n\ncomponent App:\n  resource g = greeting() as shape string\n  view:\n    text g\n",
    );
    let collection = run(&["check", "android"]);
    assert_eq!(collection.result["ok"], false);
    assert!(
        collection
            .findings
            .iter()
            .any(|f| f.message.contains("collection")),
        "{:?}",
        collection.findings
    );

    // Legacy `rust.module.package` alongside `app.rs` is refused.
    write("app.contract", contract);
    write(
        "app.json",
        r#"{"app":{"id":"dev.exact.notes","name":"Notes"},"rust":{"module":{"package":"notes-logic"}}}"#,
    );
    let legacy = run(&["check", "android"]);
    assert_eq!(legacy.result["ok"], false);
    assert!(
        legacy
            .findings
            .iter()
            .any(|f| f.message.contains("rust.module.package")),
        "{:?}",
        legacy.findings
    );

    // Standalone app.c passes check android; app.swift and duplicate source ownership are refused.
    write("app.json", app_json);
    write(
        "app.c",
        r#"#include "exact_types.h"
typedef struct { int unused; } App;
static void greeting(App *a, exact_call *call) { (void)a; exact_answer_greeting(call, exact_str_lit("ok")); }
EXACT_EXPORT(App, greeting);
"#,
    );
    let dup = run(&["check", "android"]);
    assert_eq!(dup.result["ok"], false);
    assert!(
        dup.findings.iter().any(|f| f.message.contains("app.rs")
            && f.message.contains("app.c")
            && f.message.contains("greeting")),
        "{:?}",
        dup.findings
    );
    std::fs::remove_file(app.path().join("app.rs")).unwrap();
    let c_ok = run(&["check", "android"]);
    assert_eq!(c_ok.result["ok"], true, "{:?}", c_ok.findings);
    let c_rel = run(&["check", "android", "--release"]);
    assert_eq!(c_rel.result["ok"], true, "{:?}", c_rel.findings);

    std::fs::remove_file(app.path().join("app.c")).unwrap();
    write(
        "app.swift",
        "let exactApp = exactExport(Notes.self, \"greeting\")\n",
    );
    for verb in ["check", "build"] {
        let swift = run(&[verb, "android"]);
        assert_ne!(
            swift.verdict,
            exact_op::Verdict::Pass,
            "{verb}: {:?}",
            swift.findings
        );
        assert!(
            swift
                .findings
                .iter()
                .any(|f| f.message.contains("app.swift") && f.message.contains("Android")),
            "{verb}: {:?}",
            swift.findings
        );
    }
}

#[test]
fn check_and_build_web_refuse_host_pack_and_unsupported_app_rs_features() {
    let app = tempfile::tempdir().unwrap();
    let root = app.path();
    let manifest = r#"{"app":{"id":"dev.exact.checkapp","name":"CheckApp"}}"#;
    let contract = "component App:\n  resource greeting = greeting() as shape string\n  view:\n    text greeting\n";
    let app_rs = r#"use exact_app::Error;
#[derive(Default)]
struct CheckApp;
exact_app::export!(CheckApp: greeting);
impl CheckApp {
    async fn greeting(&self) -> Result<String, Error> {
        Ok("ok".into())
    }
}
"#;
    std::fs::write(root.join("app.json"), manifest).unwrap();
    std::fs::write(root.join("app.contract"), contract).unwrap();
    std::fs::write(root.join("app.rs"), app_rs).unwrap();

    // Standalone app.rs passes `exact check web`.
    let ok = crate::run(&["check".into(), "web".into()], root);
    assert!(
        ok.findings.is_empty(),
        "check web failed: {:?}",
        ok.findings
    );

    // `--host-pack` is refused on both `exact check web` and `exact build web`.
    let pack = root.join("fake.pack");
    std::fs::write(&pack, b"").unwrap();
    for verb in ["check", "build"] {
        let out = crate::run(
            &[
                verb.into(),
                "web".into(),
                "--host-pack".into(),
                pack.to_string_lossy().into_owned(),
            ],
            root,
        );
        assert_ne!(out.exit_code, 0, "{verb} web --host-pack must fail");
        assert!(
            out.findings
                .iter()
                .any(|f| f.message.contains("host pack") && f.message.contains("omit --host-pack")),
            "{verb}: {:?}",
            out.findings
        );
    }

    // `delivery.json` is refused by `exact check web`.
    std::fs::write(root.join("delivery.json"), r#"{"version":1}"#).unwrap();
    let del = crate::run(&["check".into(), "web".into()], root);
    assert!(
        del.findings
            .iter()
            .any(|f| f.message.contains("delivery.json")),
        "{:?}",
        del.findings
    );
    std::fs::remove_file(root.join("delivery.json")).unwrap();

    // `dataActor` is refused by `exact check web`.
    std::fs::write(
        root.join("app.json"),
        r#"{"app":{"id":"dev.exact.checkapp","name":"CheckApp"},"dataActor":{"sources":["greeting"]}}"#,
    )
    .unwrap();
    let actor = crate::run(&["check".into(), "web".into()], root);
    assert!(
        actor
            .findings
            .iter()
            .any(|f| f.message.contains("dataActor")),
        "{:?}",
        actor.findings
    );
    std::fs::write(root.join("app.json"), manifest).unwrap();

    // `collection` is refused by `exact check web`.
    std::fs::write(
        root.join("app.contract"),
        "type Note = { id: string, title: string }\ncollection notes: Note key id origin:\n  order (id)\ncomponent App:\n  resource greeting = greeting() as shape string\n  view:\n    text greeting\n",
    )
    .unwrap();
    let coll = crate::run(&["check".into(), "web".into()], root);
    assert!(
        coll.findings
            .iter()
            .any(|f| f.message.contains("collection")),
        "{:?}",
        coll.findings
    );

    // Restore clean contract and verify duplicate source ownership and `app.swift` are refused on web.
    std::fs::write(root.join("app.contract"), contract).unwrap();
    std::fs::write(
        root.join("app.c"),
        r#"#include "exact_types.h"
typedef struct { int unused; } App;
static void greeting(App *a, exact_call *call) { (void)a; exact_answer_greeting(call, exact_str_lit("ok")); }
EXACT_EXPORT(App, greeting);
"#,
    )
    .unwrap();
    for verb in ["check", "build"] {
        let dup = crate::run(&[verb.into(), "web".into()], root);
        assert_ne!(
            dup.exit_code, 0,
            "{verb} web with duplicate greeting in app.rs + app.c must fail"
        );
        assert!(
            dup.findings.iter().any(|f| f.message.contains("app.rs")
                && f.message.contains("app.c")
                && f.message.contains("greeting")),
            "{verb}: {:?}",
            dup.findings
        );
    }

    std::fs::remove_file(root.join("app.rs")).unwrap();
    std::fs::remove_file(root.join("app.c")).unwrap();
    std::fs::write(
        root.join("app.swift"),
        "let exactApp = exactExport(CheckApp.self, \"greeting\")\n",
    )
    .unwrap();
    for verb in ["check", "build"] {
        let swift = crate::run(&[verb.into(), "web".into()], root);
        assert_ne!(swift.exit_code, 0, "{verb} web with app.swift must fail");
        assert!(
            swift
                .findings
                .iter()
                .any(|f| f.message.contains("app.swift") && f.message.contains("web")),
            "{verb}: {:?}",
            swift.findings
        );
    }
}

#[test]
fn all_hosts_accept_direct_functions_in_check() {
    let app = tempfile::tempdir().unwrap();
    let root = app.path();
    let write = |name: &str, text: &str| std::fs::write(root.join(name), text).unwrap();

    write(
        "app.json",
        r#"{"app":{"id":"dev.exact.directcheck","name":"DirectCheck"}}"#,
    );
    write(
        "app.contract",
        r#"type Order = { price: number, active: bool }
component App:
  resource total = score() as shape number
  view:
    text "{total}"
"#,
    );
    write(
        "app.rs",
        r#"use exact_app::Rows;
use exact_types::Order;
exact_app::export!(direct: best);
fn best(orders: Rows<'_, Order>, min_price: f64) -> f64 {
    let _ = (orders, min_price);
    0.0
}
"#,
    );
    write(
        "app.ts",
        r#"import { best } from "exact:app";
import { table } from "exact:table";
export function score(): number {
    return best(table.Order([{ price: 10, active: true }]), 5);
}
"#,
    );

    // macOS, iOS, Android, and Web accept both direct-only and unused-source + direct app.rs.
    for target in ["macos", "ios", "android", "web"] {
        let ok = crate::run(&["check".into(), target.into()], root);
        assert_eq!(
            ok.exit_code, 0,
            "exact check {target} failed: {:?}",
            ok.findings
        );
    }
    write(
        "app.rs",
        r#"use exact_app::{Error, Rows};
use exact_types::Order;
#[derive(Default)]
struct Orders;
exact_app::export!(Orders: desktopOnly; best);
impl Orders {
    async fn desktop_only(&self) -> Result<String, Error> {
        Ok(String::new())
    }
}
fn best(orders: Rows<'_, Order>, min_price: f64) -> f64 {
    let _ = (orders, min_price);
    0.0
}
"#,
    );
    for target in ["macos", "ios", "android", "web"] {
        let ok = crate::run(&["check".into(), target.into()], root);
        assert_eq!(
            ok.exit_code, 0,
            "exact check {target} with unused source + direct failed: {:?}",
            ok.findings
        );
    }

    // Direct-only app.c is also accepted by all four hosts.
    std::fs::remove_file(root.join("app.rs")).unwrap();
    write(
        "app.c",
        r#"#include "exact_types.h"
static double best(OrderRows orders, double min_price) {
    (void)orders; (void)min_price;
    return 0.0;
}
EXACT_EXPORT_DIRECT(best);
"#,
    );
    for target in ["macos", "ios", "android", "web"] {
        let ok = crate::run(&["check".into(), target.into()], root);
        assert_eq!(
            ok.exit_code, 0,
            "exact check {target} with app.c direct failed: {:?}",
            ok.findings
        );
    }
    std::fs::remove_file(root.join("app.c")).unwrap();

    // Non-direct compiled files (Swift, Kotlin) beside app.ts importing exact:app or exact:table are refused naming the file.
    write(
        "app.json",
        r#"{"app":{"id":"dev.exact.directcheck","name":"DirectCheck"},"host":{"macos":{"minimumOS":"15.0"},"ios":{"minimumOS":"18.0"}}}"#,
    );
    let non_direct: &[(&str, &str, &[&str])] = &[
        (
            "app.swift",
            "let exactApp = exactExport(Orders.self, \"desktopOnly\")\n",
            &["macos", "ios"],
        ),
        (
            "app.kt",
            "val exactApp = exactExport(::Orders, \"desktopOnly\")\n",
            &["android", "web"],
        ),
    ];
    for &(file, body, targets) in non_direct {
        write(file, body);
        for &target in targets {
            let out = crate::run(&["check".into(), target.into()], root);
            assert_ne!(
                out.exit_code, 0,
                "exact check {target} with {file} + exact:app must fail"
            );
            assert!(
                out.findings
                    .iter()
                    .any(|f| f.message.contains(file) && f.message.contains("exact:app")),
                "{target} {file}: {:?}",
                out.findings
            );
        }
        std::fs::remove_file(root.join(file)).unwrap();
    }
}

#[test]
fn typed_app_rs_signature_errors_contract_edit_platform_arms_and_cargo_toml_surface_in_cli() {
    use crate::ops::dev::server::DevServer;

    let temp = tempfile::tempdir().unwrap();
    let helper = temp.path().join("helper");
    std::fs::create_dir_all(helper.join("src")).unwrap();
    std::fs::write(
        helper.join("Cargo.toml"),
        "[package]\nname = \"cli-helper\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        helper.join("src/lib.rs"),
        "pub fn prefix(s: &str) -> String { format!(\"p:{s}\") }\n",
    )
    .unwrap();

    let app = temp.path().join("app");
    std::fs::create_dir_all(&app).unwrap();
    let write = |name: &str, text: &str| std::fs::write(app.join(name), text).unwrap();

    let manifest = r#"{"app":{"id":"dev.exact.typedcli","name":"TypedCli"}}"#;
    let contract = r#"type Page = { platform: string }
type Note = { id: string, title: string }
type MacInfo = { cores: number }

component App:
  resource page = exactPage() as shape Page
  resource notes = notes() as shape Note[]
  mutation added as shape Note
  action add:
    send added = addNote("milk")
  view:
    column:
      text `${notes.length}`
      if page.platform == "macos":
        MacPanel()

component MacPanel:
  resource info = macInfo() as shape MacInfo
  view:
    text `${info.cores}`
"#;
    let valid_rs = r#"#![deny(warnings)]
use exact_app::Error;
use exact_types::{MacInfo, Note};

exact_app::export!(App: notes, addNote, macInfo);

#[derive(Default)]
struct App;

impl App {
    async fn notes(&self) -> Result<Vec<Note>, Error> {
        Ok(vec![Note { id: "1".into(), title: "ok".into() }])
    }

    async fn add_note(&self, title: String) -> Result<Note, Error> {
        Ok(Note { id: "2".into(), title })
    }

    async fn mac_info(&self) -> Result<MacInfo, Error> {
        Ok(MacInfo { cores: 8.0 })
    }
}
"#;
    write("app.json", manifest);
    write("app.contract", contract);
    write("app.rs", valid_rs);

    let run = |args: &[&str]| {
        let argv: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        crate::run(&argv, &app)
    };
    let all_messages = |env: &exact_op::Envelope| {
        env.findings
            .iter()
            .map(|f| f.message.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    };

    // Valid app passes no-host `exact check`, `exact check macos`, and `exact check web`
    // (including `#![deny(warnings)]` with `mac_info` unused on web).
    for args in [
        &["check"][..],
        &["check", "macos"][..],
        &["check", "web"][..],
    ] {
        let out = run(args);
        assert_eq!(out.exit_code, 0, "{args:?}: {}", all_messages(&out));
    }

    // All 4 signature errors surface in `exact check`, `exact check web`, `exact build web`, and `exact dev` (DevServer).
    let mut dev_server = DevServer::bind(app.clone(), Some(0), false).unwrap();
    let initial = dev_server.refresh();
    assert!(initial.passed, "{}", initial.summary);

    let bad_cases: &[(&str, String, &str)] = &[
        (
            "wrong arg",
            valid_rs.replace(
                "async fn add_note(&self, title: String)",
                "async fn add_note(&self, title: f64)",
            ),
            "String",
        ),
        (
            "wrong result",
            valid_rs.replace(
                "async fn notes(&self) -> Result<Vec<Note>, Error> {\n        Ok(vec![Note { id: \"1\".into(), title: \"ok\".into() }])\n    }",
                "async fn notes(&self) -> Result<String, Error> { Ok(String::new()) }",
            ),
            "Vec<Note>",
        ),
        (
            "missing method",
            valid_rs.replace(
                "    async fn add_note(&self, title: String) -> Result<Note, Error> {\n        Ok(Note { id: \"2\".into(), title })\n    }\n",
                "",
            ),
            "add_note",
        ),
        (
            "non-async method",
            valid_rs.replace(
                "async fn notes(&self) -> Result<Vec<Note>, Error>",
                "fn notes(&self) -> Result<Vec<Note>, Error>",
            ),
            "future",
        ),
    ];

    let build_out = temp.path().join("web-out");
    for (label, broken_rs, expected_type) in bad_cases {
        write("app.rs", broken_rs);
        for args in [
            &["check"][..],
            &["check", "web"][..],
            &["build", "web", "--out", build_out.to_str().unwrap()][..],
        ] {
            let out = run(args);
            assert_ne!(out.exit_code, 0, "{label} {args:?} must fail");
            let msg = all_messages(&out);
            assert!(
                msg.contains("app.rs:")
                    && msg
                        .to_ascii_lowercase()
                        .contains(&expected_type.to_ascii_lowercase()),
                "{label} {args:?}: expected app.rs span and `{expected_type}`, got:\n{msg}"
            );
        }
        let refreshed = dev_server.refresh();
        assert!(!refreshed.passed, "{label}: dev refresh must fail");
        assert!(
            refreshed.summary.contains("app.rs:")
                && refreshed
                    .summary
                    .to_ascii_lowercase()
                    .contains(&expected_type.to_ascii_lowercase()),
            "{label}: dev refresh missing expected rustc diagnostic:\n{}",
            refreshed.summary
        );
    }

    // Restore valid app.rs, then edit app.contract to change `Note.title: string` -> `number`:
    // `exact dev` rebuilds app.rs and reports the type error.
    write("app.rs", valid_rs);
    assert!(dev_server.refresh().passed);
    write(
        "app.contract",
        &contract.replace("title: string", "title: number"),
    );
    let after_type_edit = dev_server.refresh();
    assert!(
        !after_type_edit.passed,
        "Contract type change must fail app.rs build in dev"
    );
    assert!(
        after_type_edit.summary.contains("app.rs") && after_type_edit.summary.contains("f64"),
        "expected app.rs type error after Contract edit:\n{}",
        after_type_edit.summary
    );
    write("app.contract", contract);

    // Cargo.toml beside app.rs: disallowed table refused; path dep works; check creates Cargo.lock;
    // release build enforces `--locked`.
    write("Cargo.toml", "[package]\nname = \"nope\"\n");
    let bad_toml = run(&["check"]);
    assert_ne!(bad_toml.exit_code, 0);
    assert!(
        all_messages(&bad_toml).contains("[package]"),
        "{}",
        all_messages(&bad_toml)
    );

    write(
        "Cargo.toml",
        "[dependencies]\ncli-helper = { path = \"../helper\" }\n",
    );
    write(
        "app.rs",
        &valid_rs.replace("\"ok\".into()", "cli_helper::prefix(\"ok\")"),
    );
    // Release web build without Cargo.lock must fail.
    let no_lock = run(&[
        "build",
        "web",
        "--release",
        "--out",
        build_out.to_str().unwrap(),
    ]);
    assert_ne!(no_lock.exit_code, 0);
    assert!(
        all_messages(&no_lock).contains("Cargo.lock"),
        "{}",
        all_messages(&no_lock)
    );

    // `exact check` updates Cargo.lock; release `exact build web --release` then passes under `--locked`.
    let checked = run(&["check"]);
    assert_eq!(checked.exit_code, 0, "{}", all_messages(&checked));
    assert!(app.join("Cargo.lock").is_file());
    let built = run(&[
        "build",
        "web",
        "--release",
        "--out",
        build_out.to_str().unwrap(),
    ]);
    assert_eq!(built.exit_code, 0, "{}", all_messages(&built));
}
