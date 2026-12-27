//! What `exact check ios` refuses because the build would drop or refuse it.
use std::fs;
use std::path::Path;
use tempfile::TempDir;

fn findings(app: &Path, host: &str) -> Vec<exact_diag::Diagnostic> {
    let out = exact_cli::run(&["check".into(), host.into()], app);
    let errors: Vec<_> = out
        .findings
        .into_iter()
        .filter(|finding| finding.severity == exact_diag::Severity::Error)
        .collect();
    assert_eq!(out.exit_code != 0, !errors.is_empty(), "{errors:?}");
    errors
}

#[test]
fn seeded_background_modes_without_host_code_are_refused_at_their_lines() {
    let app = TempDir::new().unwrap();
    let write = |modes: &str| {
        let text = format!(
            r#"{{
  "app": {{ "id": "org.example.modes", "name": "Modes" }},
  "host": {{ "ios": {{ "backgroundModes": [{modes}] }} }}
}}"#
        );
        fs::write(app.path().join("app.json"), text).unwrap();
    };
    let source = "component App\n  view\n    text \"Modes\"\n";
    fs::write(app.path().join("app.contract"), source).unwrap();
    write("");
    assert!(findings(app.path(), "ios").is_empty());
    write("\n\"fetch\",\n\"voip\",\n\"remote-notification\"");
    let refused = findings(app.path(), "ios");
    assert_eq!(refused.len(), 3, "{refused:?}");
    for (finding, (line, mode, repair)) in refused.iter().zip([
        (4, "fetch", "background_tasks"),
        (5, "voip", "device.calls"),
        (6, "remote-notification", "Only audio works"),
    ]) {
        let range = finding.range.as_ref().unwrap();
        assert_eq!((range.file.as_str(), range.line), ("app.json", line));
        assert!(
            finding.message.contains(mode) && finding.message.contains(repair),
            "{finding:?}"
        );
    }
}
