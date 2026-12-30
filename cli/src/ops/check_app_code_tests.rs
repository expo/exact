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

    // Standalone app.c passes check android; app.swift and duplicate compiled files are refused.
    write("app.json", app_json);
    write(
        "app.c",
        "EXACT_EXPORT(app_open, app_turn, app_release, app_close, \"greeting\");\n",
    );
    let dup = run(&["check", "android"]);
    assert_eq!(dup.result["ok"], false);
    assert!(
        dup.findings
            .iter()
            .any(|f| f.message.contains("only one compiled code file")),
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

    // Restore clean contract and verify duplicate compiled files and `app.swift` are refused on web.
    std::fs::write(root.join("app.contract"), contract).unwrap();
    std::fs::write(
        root.join("app.c"),
        "EXACT_EXPORT(app_open, app_turn, app_release, app_close, \"greeting\");\n",
    )
    .unwrap();
    for verb in ["check", "build"] {
        let dup = crate::run(&[verb.into(), "web".into()], root);
        assert_ne!(dup.exit_code, 0, "{verb} web with app.rs + app.c must fail");
        assert!(
            dup.findings
                .iter()
                .any(|f| f.message.contains("only one compiled code file")),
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

    // All six hosts accept both direct-only and unused-source + direct app.rs.
    for target in ["macos", "ios", "android", "web", "linux", "windows"] {
        let ok = crate::run(&["check".into(), target.into()], root);
        assert_eq!(
            ok.exit_code, 0,
            "exact check {target} failed: {:?}",
            ok.findings
        );
    }
    write(
        "app.rs",
        r#"use exact_app::{Answering, App, Error, Rows, Table, Value};
use exact_types::Order;
use std::rc::Rc;
struct Orders;
exact_app::export!(Orders: desktopOnly; best);
impl App for Orders {
    fn open(_: bool) -> Self { Orders }
    fn call(self: Rc<Self>, source: &str, _: Vec<Value>, _: Vec<Table>) -> Answering {
        let source = source.to_owned();
        Box::pin(async move { Err(Error::code("E_ARGUMENTS", source)) })
    }
}
fn best(orders: Rows<'_, Order>, min_price: f64) -> f64 {
    let _ = (orders, min_price);
    0.0
}
"#,
    );
    for target in ["macos", "ios", "android", "web", "linux", "windows"] {
        let ok = crate::run(&["check".into(), target.into()], root);
        assert_eq!(
            ok.exit_code, 0,
            "exact check {target} with unused source + direct failed: {:?}",
            ok.findings
        );
    }

    // Non-Rust compiled files beside app.ts importing exact:app or exact:table are refused naming the file.
    std::fs::remove_file(root.join("app.rs")).unwrap();
    write(
        "app.json",
        r#"{"app":{"id":"dev.exact.directcheck","name":"DirectCheck"},"host":{"macos":{"minimumOS":"15.0"},"ios":{"minimumOS":"18.0"}}}"#,
    );
    let non_rust: &[(&str, &str, &[&str])] = &[
        (
            "app.c",
            "EXACT_EXPORT(a, b, c, d, \"desktopOnly\");\n",
            &["macos", "ios", "android", "web", "linux", "windows"],
        ),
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
    for &(file, body, targets) in non_rust {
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
fn desktop_app_code_check_admits_standalone_and_refuses_unsupported_combinations() {
    let app = tempfile::tempdir().unwrap();
    let root = app.path();
    let write = |name: &str, text: &str| std::fs::write(root.join(name), text).unwrap();
    let app_json = r#"{"app":{"id":"dev.exact.notes","name":"Notes"},"grants":["net.fetch http://127.0.0.1:4799"]}"#;
    let contract =
        "component App:\n  resource g = greeting() as shape string\n  view:\n    text g\n";
    let run = |args: &[&str]| {
        let args: Vec<_> = args.iter().map(|s| s.to_string()).collect();
        crate::run(&args, root)
    };

    write("app.json", app_json);
    write("app.contract", contract);
    write("app.rs", "exact_app::export!(Notes: greeting);\n");

    let release_runs = |host: &str| {
        (host == "linux" && cfg!(all(target_os = "linux", target_arch = "x86_64")))
            || (host == "windows" && cfg!(all(target_os = "windows", target_arch = "x86_64")))
    };

    for host in ["linux", "windows"] {
        let ok = run(&["check", host]);
        assert_eq!(ok.result["ok"], true, "check {host}: {:?}", ok.findings);
        if release_runs(host) {
            let rel = run(&["check", host, "--release"]);
            assert_eq!(
                rel.result["ok"], true,
                "check {host} --release: {:?}",
                rel.findings
            );
        }

        // Signed updates (`delivery.json`) refused naming app.rs.
        write("delivery.json", r#"{"version":1}"#);
        let del = run(&["check", host]);
        assert_eq!(del.result["ok"], false, "{host} delivery.json");
        assert!(
            del.findings
                .iter()
                .any(|f| f.message.contains("app.rs") && f.message.contains("delivery.json")),
            "{host}: {:?}",
            del.findings
        );
        std::fs::remove_file(root.join("delivery.json")).unwrap();

        // Collections refused naming app.rs.
        write(
            "app.contract",
            "type Note = { id: string, title: string }\ncollection notes: Note key id origin:\n  order (id asc)\n\ncomponent App:\n  resource g = greeting() as shape string\n  view:\n    column:\n      text g\n      list virtualized=true height=240 estimated-item-height=40:\n        for n in notes:\n          text n.title\n",
        );
        let coll = run(&["check", host]);
        assert_eq!(coll.result["ok"], false, "{host} collection");
        assert!(
            coll.findings
                .iter()
                .any(|f| f.message.contains("app.rs") && f.message.contains("collection")),
            "{host}: {:?}",
            coll.findings
        );
        write("app.contract", contract);

        // Legacy `rust.module.package` refused naming app.rs.
        write(
            "app.json",
            r#"{"app":{"id":"dev.exact.notes","name":"Notes"},"rust":{"module":{"package":"notes-logic"}}}"#,
        );
        let legacy = run(&["check", host]);
        assert_eq!(legacy.result["ok"], false, "{host} rust.module.package");
        assert!(
            legacy
                .findings
                .iter()
                .any(|f| f.message.contains("app.rs") && f.message.contains("rust.module.package")),
            "{host}: {:?}",
            legacy.findings
        );

        // `dataActor` refused naming app.rs.
        write(
            "app.json",
            r#"{"app":{"id":"dev.exact.notes","name":"Notes"},"dataActor":{"scope":"session-reset","sources":["greeting"]}}"#,
        );
        let actor = run(&["check", host]);
        assert_eq!(actor.result["ok"], false, "{host} dataActor");
        assert!(
            actor
                .findings
                .iter()
                .any(|f| f.message.contains("app.rs") && f.message.contains("dataActor")),
            "{host}: {:?}",
            actor.findings
        );
        write("app.json", app_json);

        // Missing source without app.ts refused naming app.rs and the source.
        write(
            "app.contract",
            "component App:\n  resource a = greeting() as shape string\n  resource b = other() as shape string\n  view:\n    text a\n",
        );
        let missing = run(&["check", host]);
        assert_eq!(missing.result["ok"], false, "{host} missing source");
        assert!(
            missing
                .findings
                .iter()
                .any(|f| f.message.contains("app.rs") && f.message.contains("other")),
            "{host}: {:?}",
            missing.findings
        );

        // Split sources across app.rs and app.ts are admitted; overlap is refused.
        write(
            "app.ts",
            "export function other(): string { return 'ts'; }\n",
        );
        let split = run(&["check", host]);
        assert_eq!(
            split.result["ok"], true,
            "{host} split: {:?}",
            split.findings
        );

        write(
            "app.ts",
            "export function greeting(): string { return 'ts'; }\nexport function other(): string { return 'ts'; }\n",
        );
        let overlap = run(&["check", host]);
        assert_eq!(overlap.result["ok"], false, "{host} overlap");
        assert!(
            overlap
                .findings
                .iter()
                .any(|f| f.message.contains("app.rs") && f.message.contains("greeting")),
            "{host}: {:?}",
            overlap.findings
        );
        std::fs::remove_file(root.join("app.ts")).unwrap();
        write("app.contract", contract);

        // Duplicate compiled files refused.
        write(
            "app.c",
            "EXACT_EXPORT(app_open, app_turn, app_release, app_close, \"greeting\");\n",
        );
        let dup = run(&["check", host]);
        assert_eq!(dup.result["ok"], false, "{host} duplicate");
        assert!(
            dup.findings
                .iter()
                .any(|f| f.message.contains("only one compiled code file")),
            "{host}: {:?}",
            dup.findings
        );
        std::fs::remove_file(root.join("app.c")).unwrap();
    }

    // Linux document store and host.linux.updates refused naming app.rs.
    write(
        "app.json",
        r#"{"app":{"id":"dev.exact.notes","name":"Notes"},"host":{"linux":{"store":{"adapter":"fieldbook","version":1,"sources":["greeting"]}}}}"#,
    );
    let store = run(&["check", "linux"]);
    assert_eq!(store.result["ok"], false);
    assert!(
        store
            .findings
            .iter()
            .any(|f| f.message.contains("app.rs") && f.message.contains("host.linux.store")),
        "{:?}",
        store.findings
    );
    write(
        "app.json",
        r#"{"app":{"id":"dev.exact.notes","name":"Notes"},"host":{"linux":{"updates":{"mode":"live","slots":{}}}}}"#,
    );
    let updates = run(&["check", "linux"]);
    assert_eq!(updates.result["ok"], false);
    assert!(
        updates
            .findings
            .iter()
            .any(|f| f.message.contains("app.rs") && f.message.contains("host.linux.updates")),
        "{:?}",
        updates.findings
    );
    write("app.json", app_json);

    // Standalone app.c passes on both Linux and Windows; app.swift and app.kt are refused with
    // one actionable sentence each.
    std::fs::remove_file(root.join("app.rs")).unwrap();
    write(
        "app.c",
        "EXACT_EXPORT(app_open, app_turn, app_release, app_close, \"greeting\");\n",
    );

    for host in ["linux", "windows"] {
        let ok = run(&["check", host]);
        assert_eq!(
            ok.result["ok"], true,
            "app.c check {host}: {:?}",
            ok.findings
        );
        if release_runs(host) {
            let rel = run(&["check", host, "--release"]);
            assert_eq!(
                rel.result["ok"], true,
                "app.c check {host} --release: {:?}",
                rel.findings
            );
        }
    }
    std::fs::remove_file(root.join("app.c")).unwrap();

    for (file, body) in [
        (
            "app.swift",
            "let exactApp = exactExport(Notes.self, \"greeting\")\n",
        ),
        (
            "app.kt",
            "val exactApp = exactExport(::Notes, \"greeting\")\n",
        ),
    ] {
        write(file, body);
        for (host, label) in [("linux", "Linux"), ("windows", "Windows")] {
            let out = run(&["check", host]);
            assert_eq!(out.result["ok"], false, "{host} {file}");
            assert!(
                out.findings
                    .iter()
                    .any(|f| f.message.contains(file) && f.message.contains(label)),
                "{host} {file}: {:?}",
                out.findings
            );
        }
        std::fs::remove_file(root.join(file)).unwrap();
    }
}
