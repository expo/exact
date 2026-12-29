#[test]
fn android_app_rs_refuses_unsupported_combinations_and_admits_standalone() {
    let app = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(app.path().join(name), text).unwrap();
    let app_json = r#"{"app":{"id":"dev.exact.notes","name":"Notes"},"grants":["net.fetch http://127.0.0.1:4799"]}"#;
    let contract =
        "component App:\n  resource g = greeting() as shape string\n  view:\n    text g\n";
    write("app.json", app_json);
    write("app.contract", contract);
    write("app.rs", "exact_app::export!(Notes: greeting);\n");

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
}

#[test]
fn check_and_build_web_refuse_host_pack_and_unsupported_app_rs_features() {
    let app = tempfile::tempdir().unwrap();
    let root = app.path();
    let manifest = r#"{"app":{"id":"dev.exact.checkapp","name":"CheckApp"}}"#;
    let contract =
        "component App:\n  resource greeting = greeting() as shape string\n  view:\n    text greeting\n";
    let app_rs = r#"use exact_app::{Answering, App, Error, Table, Value};
use std::rc::Rc;
struct CheckApp;
exact_app::export!(CheckApp: greeting);
impl App for CheckApp {
    fn open(_: bool) -> Self { CheckApp }
    fn call(self: Rc<Self>, source: &str, args: Vec<Value>, _: Vec<Table>) -> Answering {
        let source = source.to_owned();
        Box::pin(async move {
            match (source.as_str(), &args[..]) {
                ("greeting", []) => Ok(Value::Text("ok".into())),
                _ => Err(Error::code("E_ARGUMENTS", source)),
            }
        })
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
}

#[test]
fn ios_android_and_web_refuse_direct_functions_with_one_sentence() {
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

    for (target, expected) in [
        (
            "ios",
            "Direct functions in app.rs are not supported on iOS yet.",
        ),
        (
            "android",
            "Direct functions in app.rs are not supported on Android yet.",
        ),
        (
            "web",
            "Direct functions in app.rs are not supported on the web yet.",
        ),
    ] {
        let out = crate::run(&["check".into(), target.into()], root);
        assert_ne!(
            out.exit_code, 0,
            "exact check {target} must refuse direct functions"
        );
        assert!(
            out.findings.iter().any(|f| f.message.contains(expected)),
            "exact check {target}: expected {expected:?}, got {:?}",
            out.findings
        );
    }

    // macOS accepts the exact same app cleanly.
    let mac = crate::run(&["check".into(), "macos".into()], root);
    assert_eq!(
        mac.exit_code, 0,
        "exact check macos failed: {:?}",
        mac.findings
    );
}
