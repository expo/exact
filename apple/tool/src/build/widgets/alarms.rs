use super::*;

pub(in crate::build) const WEAK_LINK: &[&str] =
    &["-Xlinker", "-weak_framework", "-Xlinker", "AlarmKit"];

pub(crate) fn other_widgets(manifest: &contract::Manifest) -> bool {
    manifest.json["widgets"].get(0).is_some()
        || manifest.json["live_activities"].get(0).is_some()
        || manifest.json.get("controls").is_some()
        || own::folder(manifest).is_some()
}

pub(in crate::build) fn package(
    ctx: &native_views::local::Build<'_>,
    opts: &mut exact_apple_stamp::plist::PlistOptions,
    manifest: &contract::Manifest,
    entitlements: &exact_apple_stamp::plist::Entitlements,
    simulator: bool,
) -> Result<()> {
    reject_if!(other_widgets(manifest) => exact_apple_stamp::classify::ALARM_HOST_REQUIRED.into());
    let purpose = opts.usage_descriptions.get("NSAlarmKitUsageDescription");
    reject_if!(purpose.is_none_or(|s| s.trim().is_empty()) =>
        "Give device.alarms a purpose in apple.permissions.NSAlarmKitUsageDescription.");
    let bundle = ctx.resources.join(EXTENSION);
    let executable = bundle.join(NAME);
    let info = extension_info(opts, simulator);
    publication::prepare_extension(&bundle, &info)?;
    let mut args = strings(&["--sdk", ctx.sdk_name]);
    args.extend(swift_link::optimized_module(NAME, "6", ctx.sdk, ctx.triple));
    source_paths(&mut args, ctx.cache, ctx.sdk);
    for (name, source) in [
        (
            "Alarm.swift",
            include_str!("../../../../widgets/Alarm.swift"),
        ),
        (
            "AlarmAttributes.swift",
            include_str!(
                "../../../../../modules/schema/src/local/install/alarms/AlarmAttributes.swift"
            ),
        ),
    ] {
        let path = ctx.out.join(name);
        fs::write(&path, source)?;
        args.push(path.display().to_string());
    }
    args.extend(strings(WEAK_LINK));
    args.extend(strings(&["-o", &executable.display().to_string()]));
    let sections = swift_link::link_extension(
        &mut args,
        &bundle,
        simulator,
        &entitlements.alarm_extension(manifest),
    )?;
    run_swift(&args, ctx.cache)?;
    sections.remove()?;
    publication::finish_extension(&bundle, &executable, simulator)?;
    declare(opts);
    Ok(())
}

pub(in crate::build) fn declare(opts: &mut exact_apple_stamp::plist::PlistOptions) {
    opts.live_activities = true;
    opts.flags.insert("ExactAlarmCountdown");
}

#[test]
#[ignore = "links a WidgetKit extension with the iOS simulator SDK"]
fn countdown_links_without_other_widgets() -> Result<()> {
    use exact_apple_stamp::{
        plist::{Entitlements, PlistOptions},
        SdkTarget,
    };
    let dir = tempfile::tempdir()?;
    let out = dir.path();
    let manifest = contract::Manifest {
        json: json!({"widgets": [], "live_activities": []}),
        ..Default::default()
    };
    let id = "org.example.practice";
    let app = Entitlements::new(&manifest, id, SdkTarget::Simulator, true, true, false);
    let mut opts = PlistOptions::minimal(id, "Practice");
    opts.usage_descriptions.insert(
        "NSAlarmKitUsageDescription".into(),
        "Ring when practice ends.".into(),
    );
    let sdk_name = "iphonesimulator";
    let ctx = native_views::local::Build {
        out,
        cache: out,
        resources: &out.join("Practice.app"),
        sdk: &run("xcrun", &strings(&["--sdk", sdk_name, "--show-sdk-path"]))?,
        sdk_name,
        triple: &swift_link::triple(true, "17.0"),
        has_exact_modules: false,
    };
    package(&ctx, &mut opts, &manifest, &app, true)?;
    assert!(opts.live_activities && opts.flags.contains("ExactAlarmCountdown"));
    let widget = ctx.resources.join(EXTENSION);
    let plist = widget.join("Info.plist");
    let info: Value = serde_json::from_str(&run(
        "plutil",
        &strings(&["-convert", "json", "-o", "-", &plist.display().to_string()]),
    )?)?;
    assert_eq!(info["CFBundleIdentifier"], "org.example.practice.widgets");
    assert_eq!(
        info["NSExtension"]["NSExtensionPointIdentifier"],
        "com.apple.widgetkit-extension"
    );
    let binary = widget.join(NAME);
    let loads = run(
        "xcrun",
        &strings(&["otool", "-l", &binary.display().to_string()]),
    )?;
    assert!(loads.split("Load command").any(
        |cmd| cmd.contains("LC_LOAD_WEAK_DYLIB") && cmd.contains("AlarmKit.framework/AlarmKit")
    ));
    Ok(())
}

#[test]
fn only_a_development_module_host_can_package_the_countdown() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let app = dir.path();
    for (path, source) in local::install::files("alarms")? {
        let dest = app.join("modules/alarms").join(path);
        fs::create_dir_all(dest.parent().unwrap())?;
        fs::write(dest, source)?;
    }
    let mut doc = json!({
        "app":{"id":"org.example.practice","name":"Practice"},
        "packages":["local/alarms"], "grants":["device.alarms"],
        "apple":{"permissions":{"NSAlarmKitUsageDescription":"Ring when practice ends."}}
    });
    fs::write(app.join("app.json"), doc.to_string())?;
    let source = app.join("app.contract");
    fs::write(
        &source,
        r#"use scheduleAlarm from "local/alarms"
component Practice:
  action enable:
    scheduleAlarm(tag="practice", title="Practice", duration=60000, snooze=60000)
  view:
    button "Enable" press=enable
"#,
    )?;
    let plan = contract::compile_path(&source).unwrap();
    let check = |release| crate::admit::check_ios_product(&plan, app, false, false, true, release);
    check(false).unwrap();
    let refused = |release| {
        let errors = check(release).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("local/alarms") && e.message.contains("host pack")),
            "{errors:?}"
        );
    };
    refused(true);
    doc["host"]["ios"]["widgetBundle"] = "ios/Widgets".into();
    fs::create_dir_all(app.join("ios/Widgets"))?;
    fs::write(app.join("ios/Widgets/Shelf.swift"), "")?;
    fs::write(app.join("app.json"), doc.to_string())?;
    refused(false);
    Ok(())
}
