use super::*;

#[cfg(target_os = "macos")]
#[test]
#[ignore = "compiles the AirPlay guide's Swift provider"]
fn airplay_picker_guide() {
    let app = root().join("apple/tool/tests/airplay");
    let guide = fs::read_to_string(root().join("modules/AUTHORING.md")).unwrap();
    let (_, recipe) = guide
        .split_once("### Put the AirPlay button beside a player")
        .unwrap();
    let (recipe, _) = recipe.split_once("\n### ").unwrap();
    for file in [
        "app.json",
        "app.contract",
        "modules/route-picker/module.contract",
        "modules/route-picker/ios/RoutePicker.swift",
    ] {
        let source = fs::read_to_string(app.join(file)).unwrap();
        assert!(
            recipe.contains(&source),
            "the AirPlay guide differs from {file}"
        );
    }
    compile("ios", &packages_for(&app, "ios"));
}

#[test]
fn seeded_ios_call_modes_follow_the_selected_transport() {
    use exact_apple_stamp::classify::{classify, ClassifyRequest, Target};
    use exact_apple_stamp::plist::{render_info_plist, PlistOptions};
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    let provider = app.join("modules/transport");
    fs::create_dir_all(provider.join("ios")).unwrap();
    fs::write(provider.join("ios/Transport.swift"), "").unwrap();
    let mut doc = serde_json::json!({
        "app":{"id":"org.example.calls","name":"Calls"},
        "packages":["local/transport"],
        "grants":["media.microphone"],
        "apple":{"permissions":{"NSMicrophoneUsageDescription":"Talk during calls."}}
    });
    let contract = r#"use start from "local/transport"
component App:
  mutation reply as shape bool
  action connect:
    send reply = start()
  view:
    column:
      button "Call" press=connect
"#;
    let entry = app.join("app.contract");
    let classify_app = || {
        classify(&ClassifyRequest {
            app_dir: app,
            overrides: Default::default(),
            sdk: exact_apple_stamp::SdkTarget::Simulator,
            host_target: Target::MacArm64,
            host_env: Default::default(),
            development_host: None,
            keeps_secrets: false,
        })
    };
    fs::write(&entry, contract).unwrap();
    for calls in [false, true] {
        let extra = if calls {
            doc["grants"] = serde_json::json!(["media.microphone", "device.calls"]);
            "  requires device.calls\n"
        } else {
            ""
        };
        fs::write(
            provider.join("module.contract"),
            format!("module:\n  requires media.microphone\n{extra}  present start() -> bool\n"),
        )
        .unwrap();
        fs::write(app.join("app.json"), doc.to_string()).unwrap();
        let plan = contract::compile_path(&entry).unwrap();
        crate::admit_ios_plan(&plan, app, false).unwrap();
        classify_app().unwrap();
        let pkg = ios(&plan, app).unwrap();
        let mut opts = PlistOptions::minimal("org.example.calls", "Calls");
        pkg.apply_plist(&mut opts);
        let xml = render_info_plist(&opts);
        assert_eq!(xml.contains("UIBackgroundModes"), calls);
        assert!(!xml.contains("BGTaskSchedulerPermittedIdentifiers"));
        assert!(!pkg.push_notifications());
        if calls {
            assert!(xml.contains("<key>UIBackgroundModes</key><array><string>audio</string><string>voip</string></array>"));
            opts.add_background_modes(["fetch".into(), "audio".into()]);
            assert_eq!(opts.background_modes, ["audio", "fetch", "voip"]);
        }
    }
    fs::write(
        &entry,
        format!("{contract}      audio \"https://example.org/call.mp3\"\n"),
    )
    .unwrap();
    let plan = contract::compile_path(&entry).unwrap();
    ios(&plan, app).unwrap();
    classify_app().unwrap();
    doc["audio_session"] = "playback".into();
    fs::write(app.join("app.json"), doc.to_string()).unwrap();
    for error in [
        ios(&plan, app).err(),
        classify_app().err().map(|e| e.message),
    ] {
        let error = error.expect("audio_session competes with device.calls");
        assert!(
            error.contains("audio_session") && error.contains("device.calls"),
            "{error}"
        );
    }
    doc.as_object_mut().unwrap().remove("audio_session");
    fs::write(app.join("app.json"), doc.to_string()).unwrap();
    fs::create_dir(app.join("assets")).unwrap();
    fs::write(app.join("assets/call.mp4"), []).unwrap();
    fs::write(
        &entry,
        format!("{contract}      video \"assets/call.mp4\"\n"),
    )
    .unwrap();
    let plan = contract::compile_path(&entry).unwrap();
    let error = ios(&plan, app).err().unwrap();
    assert!(
        error.contains("AVAudioSession") && error.contains("device.calls"),
        "{error}"
    );
    fs::write(&entry, "component App:\n  view:\n    text \"Idle\"\n").unwrap();
    let error = classify_app().unwrap_err();
    assert_eq!(error.code, "stamp.manifest-invalid");
    assert!(error.message.contains("device.calls"), "{error:?}");

    // A platform package that leaves the audio session alone stays beside the transport.
    let translation = local::translation::PACKAGE_ID;
    doc["packages"]
        .as_array_mut()
        .unwrap()
        .push(translation.into());
    fs::write(app.join("app.json"), doc.to_string()).unwrap();
    let status = contract.replace(
        "  view:",
        "  mutation pair as shape string\n  action check:\n    send pair = translationStatus(source=\"ja\", target=\"en\")\n  view:",
    );
    fs::write(&entry, format!("use translationStatus from \"{translation}\"\n{status}      button \"Check\" press=check\n")).unwrap();
    let contract::PortCompiled::Ordinary(plan, _) =
        contract::compile_path_ported_for_target(&entry, "ios").unwrap()
    else {
        panic!("expected an ordinary app")
    };
    classify_app().unwrap();
    ios(&plan, app).unwrap();

    let media = local::media::PACKAGE_ID;
    doc["packages"][1] = media.into();
    for grant in ["fs.read app:/tmp", "fs.write app:/tmp"] {
        doc["grants"].as_array_mut().unwrap().push(grant.into());
    }
    fs::write(app.join("app.json"), doc.to_string()).unwrap();
    let record = contract.replace(
        "  view:",
        "  action record:\n    startAudioRecording()\n  view:",
    );
    fs::write(&entry, format!("use startAudioRecording from \"{media}\"\n{record}      button \"Record\" press=record\n")).unwrap();
    let plan = contract::compile_path(&entry).unwrap();
    for error in [
        ios(&plan, app).err().unwrap(),
        classify_app().unwrap_err().message,
    ] {
        assert!(
            error.contains(media) && error.contains("device.calls"),
            "{error}"
        );
    }
}
