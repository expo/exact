use std::fs;
use tempfile::TempDir;

#[test]
fn seeded_protocol_handler_requires_a_declared_query_parameter() {
    let app = TempDir::new().unwrap();
    let manifest = serde_json::json!({
        "app": {"id": "org.example.orders", "name": "Orders"},
        "protocol_handlers": [{"protocol": "orders", "url": "/open?source=%s"}]
    });
    fs::write(app.path().join("app.json"), manifest.to_string()).unwrap();
    for (destination, problem) in [
        (r#"order "/open""#, Some("UnknownParameter")),
        (r#"order "/open" ?source: int = 0"#, Some("Type")),
        (r#"notfound ?source: string = """#, Some("notfound")),
        (r#"order "/open" ?source: string = """#, None),
    ] {
        let source = format!(
            r#"routes nav
  home "/"
  {destination}
component App
  view
    text top(nav).name
"#
        );
        fs::write(app.path().join("app.contract"), source).unwrap();
        for host in ["ios", "macos", "android"] {
            let check = ["check".into(), host.into()];
            let plan = ["build".into(), host.into(), "--plan".into()];
            for args in [check.as_slice(), plan.as_slice()] {
                let out = exact_cli::run(args, app.path());
                let Some(reason) = problem else {
                    assert_eq!(out.exit_code, 0, "{args:?}: {:?}", out.findings);
                    continue;
                };
                let expected = ["protocol_handlers", "orders", "/open?source=%s", reason];
                assert!(
                    out.exit_code != 0
                        && out
                            .findings
                            .iter()
                            .any(|f| expected.iter().all(|part| f.message.contains(part))),
                    "{args:?}: {:?}",
                    out.findings
                );
            }
        }
    }
}
