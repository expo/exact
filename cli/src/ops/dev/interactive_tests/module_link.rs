use super::*;

pub(super) fn with_countdown(app: &Path, module: &Path) -> impl Fn(u32) {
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
    // A C source beside app.contract would select the standalone host.
    let sources = tempfile::tempdir().unwrap();
    move |value| {
        fs::write(
            sources.path().join("meter.c"),
            format!("int meter(void) {{ return {value}; }}"),
        )
        .unwrap();
        let path = framework.join("MeterKit");
        exact_apple_tool::run_in(
            sources.path(),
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
    }
}
