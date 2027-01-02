use super::*;

#[test]
fn ios_warns_when_it_cannot_save_settings_without_an_app_id() {
    let manifest = json!({"app": {"id": "org.example.units", "name": "Units"}});
    for command in ["check ios", "build ios --plan"] {
        for (flags, exit) in [("", 0), (" --strict", 1)] {
            let command = format!("{command}{flags}");
            let out = run_with_manifest(&command, None);
            assert_eq!(out.exit_code, exit, "{command}: {:?}", out.findings);
            let [warning] = out.findings.as_slice() else {
                panic!("{command}: {:?}", out.findings);
            };
            assert_eq!(warning.id, ids::CHECK_WARNING.name);
            assert_eq!(warning.actual.as_deref(), Some("app.id"));
            assert!(warning.message.contains("app.json"));
            let named = run_with_manifest(&command, Some(manifest.clone()));
            assert_eq!(named.exit_code, 0, "{command}: {:?}", named.findings);
            assert!(named.findings.is_empty(), "{command}: {:?}", named.findings);
        }
    }
}

#[test]
fn apple_checks_need_an_app_id_only_for_settings() {
    let app = tempfile::tempdir().unwrap();
    for (mark, expected) in [(" persist", true), ("", false)] {
        let source = format!(
            "component App:\n  state units = \"metric\"{mark}\n  view:\n    text \"Units\"\n"
        );
        std::fs::write(app.path().join("app.contract"), source).unwrap();
        for host in ["ios", "macos"] {
            let out = crate::run(&["check".into(), host.into()], app.path());
            assert_eq!(out.exit_code, 0, "{host}: {:?}", out.findings);
            let warned = out
                .findings
                .iter()
                .any(|d| d.actual.as_deref() == Some("app.id"));
            assert_eq!(warned, expected, "{host}{mark}: {:?}", out.findings);
        }
    }
}
