use std::fs;
use tempfile::TempDir;

#[test]
fn a_watch_app_needs_a_source_build_and_a_profile_of_its_own() {
    let app = TempDir::new().unwrap();
    let write = |name: &str, text: &str| fs::write(app.path().join(name), text).unwrap();
    write(
        "app.json",
        r#"{"app": {"id": "org.example.gym", "name": "Gym"},
            "watch": {"source": "watch.contract", "component": "Workout"}}"#,
    );
    write("app.contract", "component Gym\n  view\n    text \"Gym\"\n");
    let entry = |view: &str| {
        let text = format!("component Workout\n  view\n    {view}\n");
        write("watch.contract", &text);
    };
    let run = |cmd: &str| {
        let args: Vec<_> = cmd.split_whitespace().map(str::to_string).collect();
        exact_cli::run(&args, app.path())
    };
    entry("text \"Set 1\"");
    assert!(run("check ios --strict").findings.is_empty());
    let plan = run("build ios --plan --sdk simulator");
    assert_eq!(plan.result["build_mode"], "local-xcode", "{plan:?}");
    for (cmd, said) in [
        ("check ios --host-pack pack", "an Exact checkout"),
        (
            "build ios --sdk device --sign-identity me --provisioning-profile gym",
            "`org.example.gym.watchkitapp` needs its own provisioning profile",
        ),
    ] {
        let findings = run(cmd).findings;
        let named = findings.iter().any(|f| f.message.contains(said));
        assert!(named, "{cmd}: {findings:?}");
    }
    entry("progress value=1 max=2");
    assert!(run("check web").findings.is_empty());
    let findings = run("check ios").findings;
    let range = findings[0].range.as_ref().unwrap();
    assert_eq!((range.file.as_str(), range.line), ("watch.contract", 3));
}
