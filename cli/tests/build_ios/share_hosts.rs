//! One `app.json` with a `share_target` serves every host.
use std::fs;
use tempfile::TempDir;

#[test]
fn a_share_target_warns_on_a_host_that_receives_no_shares() {
    let app = TempDir::new().unwrap();
    let dir = app.path();
    fs::write(
        dir.join("app.contract"),
        r#"routes nav:
  home "/"
  inbox "/inbox"
component App:
  view:
    main:
      text searchParam(top(nav), "text")
"#,
    )
    .unwrap();
    let run = |cmd: &str, target: serde_json::Value| {
        let manifest = serde_json::json!({
            "app": {"id": "org.example.shelf", "name": "Shelf"},
            "share_target": target,
        });
        fs::write(dir.join("app.json"), manifest.to_string()).unwrap();
        let args: Vec<_> = cmd.split_whitespace().map(str::to_string).collect();
        exact_cli::run(&args, dir)
    };
    let text = serde_json::json!({"action": "/inbox", "params": {"text": "text"}});
    let with = |key: &str, value: &str| {
        let mut target = text.clone();
        target[key] = value.into();
        target
    };
    let ios_only = [with("claim", "acknowledged"), with("handle", "submit")];
    for host in ["macos", "windows", "linux"] {
        for target in [&text, &ios_only[0], &ios_only[1]] {
            let out = run(&format!("check {host}"), target.clone());
            let said = format!("`share_target` in app.json has no effect on {host}.");
            let one = matches!(&out.findings[..], [one] if one.message == said);
            assert!(one && out.exit_code == 0, "{host}: {:?}", out.findings);
        }
        let plan = run(&format!("build {host} --plan"), text.clone());
        assert!(
            plan.findings
                .iter()
                .all(|f| f.id == "check.warning" || !f.message.contains("share_target")),
            "{host}: {:?}",
            plan.findings
        );
    }
    let out = run("check android", text.clone());
    assert!(out.findings.is_empty(), "{:?}", out.findings);
    let out = run("check android", ios_only[1].clone());
    assert_eq!(out.exit_code, 0, "{:?}", out.findings);
    assert!(out.findings[0].message.contains("share_target.handle"));
    let out = run("check android", ios_only[0].clone());
    assert_eq!(out.exit_code, 1, "{:?}", out.findings);
    assert!(out.findings[0].message.contains("share_target.claim"));
}
