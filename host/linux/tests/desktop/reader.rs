use exact_linux_api::{decode, describe, encode};
use std::fs;

fn frame(src: &str, sandbox: &str) -> exact_plan::Plan {
    contract::compile(&format!(
        "component App:\n  view:\n    iframe \"{src}\" sandbox=\"{sandbox}\" width=480\n"
    ))
    .unwrap()
}

fn check(handlers: &str) -> exact_plan::Plan {
    contract::compile(&format!(
        r#"component App:
  state seen = 0
  action loaded:
    seen = seen + 1
  action received(text: string):
    seen = seen + text.length
  action moved:
    seen = seen + 1
  action send:
    postMessage("Hi", "page")
  action again:
    reload("page")
  view:
    column:
      iframe {handlers} id="page" width=240 height=200
      button "Send" press=send
      button "Again" press=again
"#
    ))
    .unwrap()
}

#[test]
fn seeded_a_window_opens_with_the_documents_and_pages_it_can_show() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    fs::write(
        root.join("app.json"),
        r#"{"app":{"id":"org.example.notes","name":"Notes"}}"#,
    )
    .unwrap();
    fs::write(root.join("note.html"), "<p>Draft</p>").unwrap();
    let data = "data:text/html;charset=utf-8;base64,SGk=";
    for (handlers, files) in [
        (r#""/note.html" sandbox="" load=loaded"#.to_owned(), 1),
        (
            r#""/note.html" sandbox="allow-scripts" message=received close=loaded"#.into(),
            1,
        ),
        (format!(r#""{data}" sandbox="""#), 0),
        (
            r#""https://example.invalid/" sandbox="" load=loaded"#.into(),
            0,
        ),
        (
            r#""https://example.invalid/" sandbox="allow-scripts""#.into(),
            0,
        ),
        (
            r#""https://example.invalid/" sandbox="allow-scripts allow-same-origin""#.into(),
            0,
        ),
        (
            r#""https://example.invalid/" sandbox="allow-popups allow-forms""#.into(),
            0,
        ),
    ] {
        let plan = check(&handlers);
        let app = describe(root, &plan, false).unwrap_or_else(|e| panic!("{handlers}: {e}"));
        // The files travel with the app.
        let (app, _) = decode(&encode(&app, &plan).unwrap()).unwrap();
        let shipped: Vec<_> = app.images.documents.into_values().collect();
        assert_eq!(shipped, vec!["<p>Draft</p>"; files], "{handlers}");
    }
}

#[test]
fn seeded_a_window_refuses_a_page_it_cannot_show() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let refused = |plan: &exact_plan::Plan, reason: &str| {
        let message = describe(root, plan, false).map(drop).unwrap_err();
        assert!(message.contains(reason), "{message}");
    };
    let file = frame("/note.html", "");
    refused(&file, "cannot read");
    fs::write(root.join("note.html"), [0xff]).unwrap();
    refused(&file, "UTF-8");
    fs::write(root.join("note.html"), "x".repeat(4 * 1024 * 1024 + 1)).unwrap();
    refused(&file, "at most 4 MB");
    fs::write(root.join("note.html"), "<p>Draft</p>").unwrap();
    refused(
        &frame("note.html", "allow-scripts"),
        "with a message handler",
    );
    for src in [
        "../note.html",
        "http://example.invalid/note.html",
        "file:///etc/passwd",
        "data:text/plain,Hi",
    ] {
        refused(&frame(src, ""), "local HTML");
    }
    let web = "https://example.invalid/";
    refused(&frame(web, "allow-modals"), "with a web page needs");
    // Without an id, two apps would share the cookies that their pages keep.
    refused(&frame(web, "allow-same-origin"), "set app.id");
    refused(
        &check(r#""note.html" sandbox="" close=moved"#),
        "sandbox=\"\"",
    );
    for handler in ["message=received", "close=moved", "navigate=moved"] {
        let plan = check(&format!(r#""{web}" sandbox="allow-scripts" {handler}"#));
        refused(&plan, handler.split('=').next().unwrap());
    }
    fs::write(root.join("delivery.json"), "{}").unwrap();
    refused(&file, "delivery.json");
    fs::remove_file(root.join("delivery.json")).unwrap();
    let collection = |view: &str| {
        let source = format!(
            r#"type Note = {{
  id: string,
}}
collection notes: Note key id origin:
  order (id)
component App:
  view:
    column:
      list virtualized=true height=384 estimated-item-height=48:
        for note in notes:
          text note.id
      {view}
"#
        );
        let file = root.join("app.contract");
        fs::write(&file, source).unwrap();
        let compiled = contract::compile_path_collection_mapped(&file).unwrap();
        exact_linux_api::origin::describe(root, compiled.envelope, false).map(drop)
    };
    fs::write(
        root.join("app.json"),
        r#"{"app":{"id":"org.example.notes","name":"Notes"}}"#,
    )
    .unwrap();
    collection(r#"text "End""#).unwrap();
    let message = collection(r#"iframe "/note.html" sandbox="""#).unwrap_err();
    assert!(message.contains("has no `iframe`"), "{message}");
}
