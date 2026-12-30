use super::*;

pub mod reader;

use exact_macos::{
    admit_plan,
    build::{emit_links, preview_recipe_args},
    select::select_for_plan,
    MacosAppConfig,
};

#[test]
fn mac_editor_reports_a_paste_only_where_it_can() {
    let app = |field: &str| {
        contract::compile(&format!(
            r#"component App:
  state hidden = true
  state log = ""
  action pasted(e: ClipboardEvent):
    log = e.text
  action selected(e: InputEvent):
    hidden = e.selectionStart == 0
  view:
    column:
      {field}
"#
        ))
        .unwrap()
    };
    let dir = tempfile::tempdir().unwrap();
    let config = MacosAppConfig::defaults_for("Paste");
    for (field, admitted) in [
        (r#"textarea aria-label="Note" paste=pasted"#, true),
        (r#"input aria-label="Title" paste=pasted"#, true),
        (
            r#"input type="email" multiple=false aria-label="Mail" paste=pasted"#,
            true,
        ),
        (
            r#"input type="password" aria-label="Key" paste=pasted"#,
            false,
        ),
        (
            r#"input type="SEARCH" aria-label="Find" paste=pasted"#,
            false,
        ),
        (
            r#"input type=(hidden ? "password" : "text") aria-label="Key" paste=pasted"#,
            false,
        ),
        (
            r#"input type="email" multiple=true aria-label="To" paste=pasted"#,
            false,
        ),
        (r#"button "Save" paste=pasted"#, false),
        (r#"column paste=pasted"#, false),
    ] {
        let plan = app(field);
        match admit_plan(&plan, dir.path(), false) {
            Ok(_) => assert!(admitted, "{field}"),
            Err(refusals) => {
                assert!(!admitted, "{field}: {refusals:?}");
                let refusal = (refusals.iter())
                    .find(|r| r.key.as_deref() == Some("handlers.event.paste"))
                    .unwrap();
                assert_eq!(refusal.sites.len(), 1);
                assert!(refusal.guidance.is_some());
            }
        }
    }
    let html = |action: &str| {
        contract::compile(&format!(
            "component App:\n  state log: string? = none\n  action pasted(e: ClipboardEvent):\n    {action}\n  view:\n    textarea aria-label=\"Note\" paste=pasted\n"
        ))
        .unwrap()
    };
    let text_only = html("log = some(e.text)");
    for (plan, linked) in [(&html("log = e.html"), true), (&text_only, false)] {
        assert_eq!(exact_core_plan::paste_html_required(plan), linked);
        for release in [false, true] {
            let selected = select_for_plan(plan, &config, release);
            assert_eq!(selected.archive_plan.paste_html, linked);
            let (_, swift) = emit_links(&selected);
            assert_eq!(swift.contains("board.changeCount"), linked);
        }
    }
    for sent in ["e", "[e]"] {
        let whole = contract::compile(&format!(
            "type Saved = {{ ok: bool }}\ncomponent App:\n  mutation keep as shape Saved\n  action pasted(e: ClipboardEvent):\n    send keep = store({sent})\n  view:\n    textarea aria-label=\"Note\" paste=pasted\n"
        ))
        .unwrap();
        assert!(exact_core_plan::paste_html_required(&whole), "{sent}");
    }
    let area = app(r#"textarea aria-label="Note" paste=pasted"#);
    let refusals = admit_plan(&area, dir.path(), true).err().unwrap();
    assert!(
        refusals.iter().any(|r| r.message.contains("Origin")),
        "{refusals:?}"
    );
    for (field, linked) in [
        (r#"textarea aria-label="Note" paste=pasted"#, true),
        (r#"textarea aria-label="Note""#, false),
        (
            r#"input aria-label="Title" selectionchange=selected"#,
            false,
        ),
    ] {
        let (selected, args) = preview_recipe_args(&app(field), &config, true).unwrap();
        let (_, swift) = emit_links(&selected);
        assert_eq!(args.join(" ").contains("exact_paste"), linked, "{field}");
        assert_eq!(swift.contains("class MacPastes"), linked, "{field}");
    }
}

/// Reads a private board in place of the reader's clipboard.
#[test]
#[ignore = "pastes files, pictures and text into AppKit editors"]
fn paste_hands_over_files_and_types_text() {
    let ws = workspace_root();
    let contract = include_str!("paste.contract");
    let html = contract
        .replace("  action pasted(e: ClipboardEvent):\n", "  state html = \"\"\n  action pasted(e: ClipboardEvent):\n    html = match e.html { case some(h) => h, case none => \"none\" }\n")
        .replace("      text log testId=\"log\"\n", "      text log testId=\"log\"\n      text (html.length > 99 ? `${html.length}` : html) testId=\"html\"\n");
    let markdown = html.replace("textarea ", "textarea markup=\"markdown\" ");
    for (name, worker, source) in [
        ("Paste", true, contract),
        ("PasteHTML", true, &html),
        ("PasteDirect", false, &markdown),
    ] {
        let app = tempfile::tempdir().unwrap();
        let mut manifest = serde_json::json!({
            "app": {"name": name, "id": format!("org.example.{}", name.to_lowercase())},
            "host": {"macos": {"workerEngine": worker}}
        });
        let mut source = source.to_owned();
        if name != "PasteHTML" {
            source = reader::read_first_file(app.path(), "macos", &source);
            reader::admit(&mut manifest);
        }
        fs::write(app.path().join("app.contract"), source).unwrap();
        fs::write(app.path().join("app.json"), manifest.to_string()).unwrap();
        exercise_window(
            app.path(),
            &ws.join(format!("target/macos-{}", name.to_lowercase())),
            name,
            &format!(
                "private let expectsWorker = {worker}\n{}",
                include_str!("PasteWindow.swift")
            ),
            false,
        );
    }
}

#[test]
fn mac_editor_and_list_paste_link_independently() {
    let config = MacosAppConfig::defaults_for("Cards");
    let source = r#"component App:
  state chosen: string[] = []
  state text = ""
  action receive(e: ClipboardEvent):
    text = e.text
  view:
    column:
      input aria-label="Title"
      list virtualized=true bind=chosen paste=receive height=90 estimated-item-height=30:
        for id in ["A", "B"] key=id:
          button id height=30
"#;
    for (read, items) in [
        ("e.text", false),
        ("e.items.map(i => i.data).join(\",\")", true),
    ] {
        let plan = contract::compile(&source.replace("e.text", read)).unwrap();
        let selected = select_for_plan(&plan, &config, true);
        assert!(selected.archive_plan.paste);
        assert_eq!(selected.archive_plan.paste_items, items);
        let (_, swift) = emit_links(&selected);
        assert!(swift.contains("@objc func paste("));
        assert!(!swift.contains("class MacPastes") && !swift.contains("import ExactClipboard"));
    }
}
