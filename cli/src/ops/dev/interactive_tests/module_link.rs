use super::*;

pub(super) fn check_module_link(runner: &mut IosRunner, module: &Path, source: &str) {
    let app = runner.app.clone();
    for (path, contents) in exact_module_schema::local::install::files("alarms").unwrap() {
        let path = app.join("modules/alarms").join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }
    let manifest = app.join("app.json");
    let mut config: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    config["packages"] = json!(["local/meter", "local/alarms"]);
    config["grants"] = json!(["device.alarms"]);
    config["apple"] = json!({"permissions":{"NSAlarmKitUsageDescription":"Ring at the end."}});
    fs::write(manifest, config.to_string()).unwrap();
    let view = app.join("display.ios.contract");
    let body = fs::read_to_string(&view).unwrap().replace(
        "  view:",
        r#"  action enable:
    scheduleAlarm(tag="timer", title="Timer", duration=60000)
  view:"#,
    );
    fs::write(view, format!("use scheduleAlarm from \"local/alarms\"\n{body}      button \"Set alarm\" press=enable\n")).unwrap();

    let framework = module.join("ios/Frameworks/iphonesimulator/MeterKit.framework");
    fs::create_dir_all(&framework).unwrap();
    fs::write(framework.join("Info.plist"), r#"<plist version="1.0"><dict><key>CFBundleExecutable</key><string>MeterKit</string><key>CFBundleIdentifier</key><string>org.example.meterkit</string><key>CFBundlePackageType</key><string>FMWK</string><key>CFBundleVersion</key><string>1</string></dict></plist>"#).unwrap();
    let compile = |value| {
        fs::write(
            app.join("meter.c"),
            format!("int meter(void) {{ return {value}; }}"),
        )
        .unwrap();
        let path = framework.join("MeterKit");
        exact_apple_tool::run_in(
            &app,
            "xcrun",
            &[
                "--sdk",
                "iphonesimulator",
                "clang",
                "-dynamiclib",
                "-target",
                "arm64-apple-ios16.0-simulator",
                "-install_name",
                "@rpath/MeterKit.framework/MeterKit",
                "meter.c",
                "-o",
                path.to_str().unwrap(),
            ]
            .map(String::from),
        )
        .unwrap();
    };
    compile(1);
    let old = runner.launched_pid;
    runner.reload(None).unwrap();
    let linked = runner.launched_pid.unwrap();
    assert_ne!(old, Some(linked));
    assert!(runner.edit_key.is_some());
    fs::write(app.join("app.contract"), source).unwrap();
    runner.reload(None).unwrap();
    assert_eq!(runner.launched_pid, Some(linked));
    assert!(pid_alive(linked));
    compile(2);
    runner.reload(None).unwrap();
    assert_ne!(runner.launched_pid, Some(linked));
}
