//! `aria-keyshortcuts` only announces a chord on the web until app.json has
//! `web_shortcuts`. The web compile warns once, and only where nothing else
//! can answer the key.

use crate::folder::Folder;

fn warned(manifest: &str, attrs: &str, field: &str) -> Vec<(u32, String)> {
    let dir = Folder::new();
    let path = dir.join("app.contract");
    std::fs::write(dir.join("app.json"), manifest).unwrap();
    std::fs::write(
        &path,
        format!(
            "component App:\n  state n = 0\n  action go:\n    n = n + 1\n  action typed(key: string):\n    n = key.length\n  view:\n    column:\n      input aria-label=\"Name\"{field}\n      button \"Go\" press=go {attrs}\n      button \"Again\" press=go {attrs}\n"
        ),
    )
    .unwrap();
    let (compiled, warnings) = contract::compile_web_source_captured(&path, None, true, None);
    assert!(compiled.is_ok(), "{:?}", compiled.err());
    warnings
        .into_iter()
        .filter(|w| w.id == "analyze-shortcut-web-off")
        .map(|w| (w.span.line, w.message))
        .collect()
}

const PLAIN: &str = r#"{"app":{"id":"com.example.keys","name":"Keys"}}"#;

#[test]
fn a_shortcut_the_browser_never_hears_names_the_setting() {
    for chord in ["Mod+K", "Meta+K Control+K", "/"] {
        let found = warned(PLAIN, &format!("aria-keyshortcuts=\"{chord}\""), "");
        let [(10, message)] = found.as_slice() else {
            panic!("{chord}: {found:?}")
        };
        assert!(message.contains(r#"`"web_shortcuts": {}`"#), "{message}");
    }
}

#[test]
fn a_shortcut_that_something_answers_is_quiet() {
    let key = "aria-keyshortcuts=\"Mod+K\"";
    let on = PLAIN.replacen('{', r#"{"web_shortcuts":{},"#, 1);
    let script = PLAIN.replacen(
        '{',
        r#"{"host":{"web":{"head":[{"script":{"src":"/assets/keys.js"}}]}},"#,
        1,
    );
    for (manifest, attrs, field) in [
        (on.as_str(), key, ""),
        (&script, key, ""),
        (PLAIN, key, " keydown=typed"),
        // Command and a comma opens a Mac app's settings, and a browser's own.
        (PLAIN, "aria-keyshortcuts=\"Meta+,\"", ""),
        (PLAIN, "", ""),
    ] {
        assert_eq!(
            warned(manifest, attrs, field),
            [],
            "{manifest} {attrs}{field}"
        );
    }
}
