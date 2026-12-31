//! An app with a collection opens at login.
use super::*;

const NOTES: &str = "modules/packages/login-item/tests/notes";

#[test]
#[ignore = "builds and launches a collection app with a double of the login service"]
fn a_collection_app_changes_the_login_setting_and_knows_a_launch_at_login() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    let double = app.join("modules/double/apple/launch");
    fs::create_dir_all(&double).unwrap();
    fs::write(
        double.join("Double.swift"),
        include_str!("LoginDouble.swift"),
    )
    .unwrap();
    let notes = workspace_root().join(NOTES);
    let source = fs::read_to_string(notes.join("app.contract")).unwrap();
    let source = source
        .replace(
            "  action toggle:",
            "  action set(enabled: bool):\n    send saved = setLoginItem(enabled=enabled)\n  action toggle:",
        )
        .replace(
            "press=toggle",
            r#"press=toggle testId="toggle"
        input type="checkbox" switch checked=login.enabled input=set aria-label="Start at login" testId="switch""#,
        )
        .replace("press=add", "press=add testId=\"add\"");
    fs::write(app.join("app.contract"), source).unwrap();
    let manifest = fs::read(notes.join("app.json")).unwrap();
    let mut manifest: serde_json::Value = serde_json::from_slice(&manifest).unwrap();
    manifest["launch"] = serde_json::json!(["double"]);
    fs::write(app.join("app.json"), manifest.to_string()).unwrap();

    let host =
        exact_macos::build::build_or_stamp_dev_host(&app, &dir.path().join("cache")).unwrap();
    let release = build_app(&app, &release_in(dir.path().join("out"))).unwrap();
    let on = "wait-for:toggle:5000;press:toggle;wait:300";
    let off = format!("{on};press:switch;press:add;wait:300");
    for (at, executable) in [&host.executable, &release.executable]
        .into_iter()
        .enumerate()
    {
        for (flag, script, status, opened, calls) in [
            ("--by-hand", on, "status enabled", "by hand", "register\n"),
            (
                "--by-login",
                off.as_str(),
                "status notRegistered",
                "by the login",
                "register\nunregister\n",
            ),
        ] {
            let report = dir.path().join("probe.json");
            let log = dir.path().join("calls");
            let mut cmd = Command::new(executable);
            cmd.args([flag, "--exact-background", "--exact-exit-after-probe"])
                .args(["--exact-script", script, "--exact-probe"])
                .arg(&report)
                .arg("--exact-origin-dir")
                .arg(dir.path().join(format!("data{at}")))
                .stdout(fs::File::create(&log).unwrap());
            assert!(run_probe_command(executable, &mut cmd).success(), "{flag}");
            let probe = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
            let texts = probe_texts(&probe);
            assert_eq!(texts[..2], [status, opened], "{texts:?}");
            assert_eq!(texts.contains(&"Tea"), flag == "--by-login", "{texts:?}");
            assert_eq!(fs::read_to_string(&log).unwrap(), calls, "{flag}");
        }
    }
}
