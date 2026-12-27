use super::run;
use sha2::{Digest, Sha256};

#[test]
fn migration_updates_fit_and_record_copies_together() {
    let source = br#"shape Row
  id: string
  label: string

fn relabel(r: Row) -> Row = Row(r, label="next")

component App
  state item = Row(id="1", label="hello")
  view
    text item.label -exact-fit="shrink"
"#;
    let (out, dir) = run(
        "exact migrate app.contract --write",
        &[("app.contract", source)],
    );
    assert_eq!(out.exit_code, 0, "{:?}", out.findings);
    let after = std::fs::read_to_string(dir.0.join("app.contract")).unwrap();
    assert!(after.contains(r#"text-fit="shrink 50%""#), "{after}");
    assert!(after.contains(r#"r with { label: "next" }"#), "{after}");
    let checked = exact_cli::run(&["check".into(), "app.contract".into()], &dir.0);
    assert_eq!(checked.exit_code, 0, "{:?}", checked.findings);
}

#[test]
fn migration_refuses_a_computed_fit_without_writing() {
    let source =
        b"component App\n  state fit = \"shrink\"\n  view\n    text \"Title\" -exact-fit=fit\n";
    let (out, dir) = run(
        "exact migrate app.contract --write",
        &[("app.contract", source)],
    );
    assert_eq!(out.exit_code, 1);
    assert!(out.findings[0].message.contains("[syntax-migrate-fit]"));
    assert_eq!(std::fs::read(dir.0.join("app.contract")).unwrap(), source);
}

#[test]
fn migration_checklist_inspects_the_named_project_without_writing() {
    let old = b"shape Entry\n  id: string\n\ncomponent App\n  view\n    text \"Hello\"\n";
    let copy = b"type Entry = { id: string }\ncomponent App:\n  state entry = Entry(id=\"a\")\n  derive next = Entry(entry, id=\"b\")\n  view:\n    text next.id\n";
    let manifest = br#"{
        "app": {"id": "example.diary", "name": "Diary"},
        "intents": {"tools": {"log": {
            "title": "Log",
            "apple": {"systemImage": "pencil", "openOnFailure": true, "tool": "log"},
            "parameters": {"meal": {"title": "Meal", "prompt": "Which meal?"}}
        }}}
    }"#;
    let digest = format!("{:x}", Sha256::digest(manifest));
    let (out, dir) = run(
        "exact migrate port --from-exact2",
        &[
            ("port/app.json", manifest),
            ("port/.shells/app-source.sha256", digest.as_bytes()),
            (
                "port/.shells/app.json",
                br#"{"app":{"id":"example.diary","name":"Diary"}}"#,
            ),
            ("port/views/welcome.contract", old),
            ("port/copy.contract", copy),
            ("port/broken.contract", b"component :\n"),
            (
                "port/current.contract",
                b"component App:\n  view:\n    text \"Hi\"\n",
            ),
            ("port/views/.vendor/sub/module.contract", b"module:\n"),
            ("port/node_modules/old.contract", old),
            ("outside.contract", old),
        ],
    );
    let steps = out.result["checklist"].as_array().unwrap();
    let steps = steps
        .iter()
        .map(|s| s.as_str().unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    for keyword in [
        "hold",
        "expect request",
        "scrollIntoView",
        "expect layout",
        "auth.web.origin",
        "auth.web.additionalClients",
        "auth.apple.additionalClients",
    ] {
        assert!(steps.contains(keyword), "{keyword}: {steps}");
    }
    assert!(!steps.contains(".vendor"), "{steps}");
    let manifest_steps: Vec<_> = steps
        .lines()
        .filter(|s| s.starts_with("app.json"))
        .collect();
    assert_eq!(manifest_steps.len(), 4, "{steps}");
    assert!(
        manifest_steps.iter().all(|step| !step.contains("Replace")),
        "{steps}"
    );
    for pointer in [
        "apple/openOnFailure",
        "apple/systemImage",
        "apple/tool",
        "parameters/meal/prompt",
    ] {
        assert!(
            manifest_steps
                .iter()
                .any(|s| s.starts_with(&format!("app.json#/intents/tools/log/{pointer}: "))),
            "{steps}"
        );
    }
    assert_eq!(
        std::fs::read(dir.0.join("port/app.json")).unwrap(),
        manifest
    );
    assert!(steps.contains("views/welcome.contract: ready"), "{steps}");
    assert!(steps.contains("broken.contract:1:"), "{steps}");
    assert!(steps.contains("copy.contract: ready"), "{steps}");
    assert_eq!(
        std::fs::read(dir.0.join("port/copy.contract")).unwrap(),
        copy
    );
    assert!(steps.contains("current.contract: unchanged"), "{steps}");
    for absent in ["outside.contract", "node_modules"] {
        assert!(!steps.contains(absent), "{steps}");
    }
    assert_eq!(
        std::fs::read(dir.0.join("port/views/welcome.contract")).unwrap(),
        old
    );
}
