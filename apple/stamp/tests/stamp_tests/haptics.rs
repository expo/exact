use super::*;
use serde_json::json;

const SNAP: &[u8] = include_bytes!("../../../../apps/apple-gestures/haptics/snap.ahap");

#[test]
fn seeded_apple_gestures_needs_the_stock_pattern_reader() {
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/apple-gestures");
    for sdk in [SdkTarget::Device, SdkTarget::Simulator] {
        let mut host = HostPackManifest::default_for(sdk);
        let plan = classify_template(&app, sdk, &host);
        assert!(
            plan.stampable && !plan.module_link,
            "{sdk:?} {:?}",
            plan.native_reasons
        );

        host.hosts[0].haptic_patterns = false;
        let plan = classify_template(&app, sdk, &host);
        assert!(!plan.stampable && !plan.module_link);
        assert!(plan.native_reasons.iter().any(|reason| {
            reason.kind == "haptic_patterns_unsupported"
                && reason.key.as_deref() == Some("/apple/haptics")
                && reason.detail.contains("impact-rigid")
                && reason.detail.contains("haptics/snap.ahap")
        }));
    }
}

#[test]
fn seeded_press_pattern_needs_a_source_build_with_the_module_sdk() {
    let app = TempDir::new().unwrap();
    let mut manifest = json!({
        "app":{"id":"com.example.press","name":"Press"},
        "apple":{"haptics":{"impact-rigid":"haptics/snap.ahap"}}
    });
    fs::create_dir(app.path().join("haptics")).unwrap();
    fs::write(app.path().join("haptics/snap.ahap"), SNAP).unwrap();
    fs::write(
        app.path().join("app.contract"),
        r#"component App:
  view:
    Pad(enabled=false)
component Pad(enabled: bool):
  view:
    column:
      if enabled:
        button "Press" -exact-press-haptic="impact-rigid"
      else:
        text "Off"
"#,
    )
    .unwrap();
    let config = app.path().join("app.json");
    fs::write(&config, manifest.to_string()).unwrap();
    for sdk in [SdkTarget::Device, SdkTarget::Simulator] {
        let host = HostPackManifest::default_for(sdk);
        let plan = classify_template(app.path(), sdk, &host);
        assert!(plan.stampable, "{:?}", plan.native_reasons);
    }

    manifest["protocol_handlers"] = json!([{"protocol":"press", "url":"/open?source=%s"}]);
    fs::write(config, manifest.to_string()).unwrap();
    for sdk in [SdkTarget::Device, SdkTarget::Simulator] {
        let mut host = HostPackManifest::default_for(sdk);
        for reader in [true, false] {
            host.hosts[0].haptic_patterns = reader;
            let plan = classify_template(app.path(), sdk, &host);
            assert!(!plan.stampable && !plan.module_link);
            assert!(
                plan.native_reasons.iter().any(|reason| {
                    reason.key.as_deref() == Some("/apple/haptics")
                        && reason.detail.contains("module SDK")
                        && reason.detail.contains("source")
                }),
                "{:?}",
                plan.native_reasons
            );
        }
    }
}

#[test]
fn stock_patterns_require_a_reader_and_only_stage_validated_bindings() {
    let app = TempDir::new().unwrap();
    let mut manifest = json!({
        "app":{"id":"com.example.feedback","name":"Feedback"},
        "apple":{"haptics":{"impact":"haptics/snap.ahap"}}
    });
    let file = app.path().join("haptics/snap.ahap");
    fs::create_dir(file.parent().unwrap()).unwrap();
    fs::write(app.path().join("haptics/unused.ahap"), "unused").unwrap();
    for (sdk, engine) in [
        (SdkTarget::Device, "core"),
        (SdkTarget::Simulator, "interim"),
    ] {
        write_hello_app(app.path(), manifest.clone());
        fs::write(app.path().join("app.contract"), "component App\n  action tap\n    haptic(\"impact\")\n  view\n    button \"Tap\" press=tap\n").unwrap();
        fs::write(&file, SNAP).unwrap();
        let pack = TempDir::new().unwrap();
        let out = TempDir::new().unwrap();
        let host = build_host_pack(pack.path(), sdk, COMMIT_A, engine);
        let req = StampRequest {
            app_dir: app.path(),
            host_pack_dir: pack.path(),
            out_dir: out.path(),
            sdk,
            host_target: Target::LinuxX64,
            host_env: HostEnvironment::default(),
            expected_commit: Some(COMMIT_A),
            allow_unpinned_host_pack: false,
            bundle_id_override: None,
            version_override: None,
            build_number_override: None,
            part_pin: None,
        };
        let mut host = serde_json::to_value(host).unwrap();
        let save = |host: &serde_json::Value| {
            fs::write(pack.path().join(HOST_MANIFEST_REL_PATH), host.to_string()).unwrap()
        };
        host["hosts"][0]
            .as_object_mut()
            .unwrap()
            .remove("haptic_patterns");
        save(&host);
        let mut empty = manifest.clone();
        empty["apple"]["haptics"] = json!({});
        fs::write(app.path().join("app.json"), empty.to_string()).unwrap();
        let plain = stamp(&req, |_| {}).unwrap().bundle_path;
        assert!(!plain.join("haptics").exists());
        assert!(!fs::read_to_string(plain.join("Info.plist"))
            .unwrap()
            .contains("ExactHaptic"));
        fs::write(app.path().join("app.json"), manifest.to_string()).unwrap();
        assert!(stamp(&req, |_| {})
            .unwrap_err()
            .message
            .contains("apple.haptics"));
        let mut malformed = manifest.clone();
        malformed["apple"]["haptics"]["unknown"] = json!("unrelated".repeat(100));
        fs::write(app.path().join("app.json"), malformed.to_string()).unwrap();
        let error = stamp(&req, |_| {}).unwrap_err();
        assert!(
            error.message.contains("unknown") && !error.message.contains("unrelated"),
            "{error}"
        );
        fs::write(app.path().join("app.json"), manifest.to_string()).unwrap();
        fs::write(&file, "{}").unwrap();
        let invalid = stamp(&req, |_| {}).unwrap_err();
        assert_eq!(invalid.code, "stamp.haptics", "{invalid}");
        assert!(invalid.message.contains("snap.ahap"));
        fs::write(&file, SNAP).unwrap();
        host["hosts"][0]["haptic_patterns"] = json!(true);
        save(&host);
        let path_error = |path: &str| {
            let mut config = manifest.clone();
            config["apple"]["haptics"]["impact"] = json!(path);
            fs::write(app.path().join("app.json"), config.to_string()).unwrap();
            stamp(&req, |_| {}).unwrap_err()
        };
        for scalar in ['\u{fffe}', '\u{ffff}'] {
            let err = path_error(&format!("haptics/{scalar}.ahap"));
            assert!(err.message.contains("XML 1.0"), "{err}");
        }
        let err = path_error("haptics/Snap.ahap");
        assert!(
            err.message.contains("apple.haptics") && err.message.contains("Snap.ahap"),
            "{err}"
        );
        assert!(!err.message.contains("host pack"), "{err}");
        fs::write(app.path().join("app.json"), manifest.to_string()).unwrap();
        let bundle = stamp(&req, |_| {}).unwrap().bundle_path;
        assert_eq!(fs::read(bundle.join("haptics/snap.ahap")).unwrap(), SNAP);
        fs::write(&file, r#"{"Version":1,"Pattern":[{"Event":{"Time":0,"EventType":"AudioCustom","EventWaveformPath":"haptics/tap.wav"}}]}"#).unwrap();
        let audio = app.path().join("haptics/tap.wav");
        for invalid in [b"#!".as_slice(), b"\xcf\xfa\xed\xfe"] {
            fs::write(&audio, invalid).unwrap();
            assert!(stamp(&req, |_| {}).unwrap_err().message.contains("tap.wav"));
        }
        fs::write(&audio, b"RIFF").unwrap();
        let mixed = stamp(&req, |_| {}).unwrap().bundle_path;
        assert_eq!(fs::read(mixed.join("haptics/tap.wav")).unwrap(), b"RIFF");
        assert!(fs::read_to_string(mixed.join("Info.plist"))
            .unwrap()
            .contains("<key>ExactHapticAudio</key><true/>"));
        fs::write(&file, SNAP).unwrap();
        stamp(&req, |_| {}).unwrap();
        assert!(!bundle.join("haptics/unused.ahap").exists());
        assert!(!bundle.join("haptics/tap.wav").exists());
        let info = fs::read_to_string(bundle.join("Info.plist")).unwrap();
        assert!(info.contains("<key>impact-medium</key><string>haptics/snap.ahap</string>"));
        manifest["apple"]["other"] = json!(true);
        fs::write(app.path().join("app.json"), manifest.to_string()).unwrap();
        assert!(stamp(&req, |_| {}).is_err());
        manifest["apple"].as_object_mut().unwrap().remove("other");
        fs::write(app.path().join("app.json"), manifest.to_string()).unwrap();
        fs::write(&file, "{}").unwrap();
        let error = stamp(&req, |_| {}).unwrap_err();
        assert_eq!(error.code, "stamp.haptics");
        assert!(error.message.contains("snap.ahap"));
        assert_eq!(fs::read(bundle.join("haptics/snap.ahap")).unwrap(), SNAP);
    }
}
