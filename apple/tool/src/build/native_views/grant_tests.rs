use super::*;
use Target::{Ios, Macos};

#[test]
fn permission_requires_an_app_declared_purpose_for_the_selected_grant() {
    let app = tempfile::tempdir().unwrap();
    let root = app.path();
    let dir = root.join("modules/camera");
    for host in ["ios", "macos"] {
        let provider = dir.join(host);
        fs::create_dir_all(&provider).unwrap();
        fs::write(provider.join("Provider.swift"), "").unwrap();
    }
    let entry = root.join("app.contract");
    fs::write(
        &entry,
        r#"use scan from "local/camera"
routes nav:
  home "/"
  scanLink "/p" ?source: string = ""
component App:
  mutation answer as shape string
  action capture:
    send answer = scan()
  view:
    button "Scan" press=capture
"#,
    )
    .unwrap();
    let mut manifest =
        serde_json::json!({"app":{"name":"Scan","id":"test.scan"},"packages":["local/camera"]});
    let write =
        |doc: &serde_json::Value| fs::write(root.join("app.json"), doc.to_string()).unwrap();
    let request = |grant, manifest: &mut serde_json::Value| {
        let module = format!("module:\n  requires {grant}\n  present scan() -> string\n");
        fs::write(dir.join("module.contract"), module).unwrap();
        manifest["grants"] = serde_json::json!([grant]);
        write(manifest);
        contract::compile_path(&entry).unwrap()
    };
    for (grant, purpose, host) in [
        ("media.camera", "Camera", None),
        ("media.microphone", "Microphone", None),
        ("contacts.read", "Contacts", None),
        ("reminders.write", "RemindersFullAccess", None),
        ("speech.recognize", "SpeechRecognition", None),
        ("photos.library", "PhotoLibrary", None),
        ("geolocation", "LocationWhenInUse", Some(Ios)),
        ("local-auth", "FaceID", Some(Ios)),
        ("device.photos-add", "PhotoLibraryAdd", Some(Ios)),
        ("device.health-read", "HealthShare", Some(Ios)),
        ("device.health-write", "HealthUpdate", Some(Ios)),
        ("device.system-audio-recording", "AudioCapture", Some(Macos)),
    ] {
        let key = format!("NS{purpose}UsageDescription");
        // Leave a purpose for another grant. Keep reading and adding photos distinct.
        let other = if grant == "photos.library" {
            "NSPhotoLibraryAddUsageDescription"
        } else {
            "NSPhotoLibraryUsageDescription"
        };
        manifest["apple"]["permissions"] = serde_json::json!({(other):"Use photos."});
        let plan = request(grant, &mut manifest);
        if host != Some(Macos) {
            let errors = crate::admit::admit_ios_plan(&plan, root, false).unwrap_err();
            let [absent] = errors.as_slice() else {
                panic!("{grant} {errors:?}")
            };
            let field = format!("apple.permissions.{key}");
            assert_eq!(absent.key.as_deref(), Some(field.as_str()));
            assert!(absent.message.contains(grant), "{absent:?}");
            let fix = absent.guidance.as_deref().unwrap();
            assert!(fix.contains("app.json") && fix.contains(&field), "{fix}");
        }
        let helper = matches!(purpose, "Camera" | "Microphone");
        for target in [Ios, Macos] {
            let used = host.is_none_or(|h| h == target);
            let mut read = |reason: &str| {
                manifest["apple"]["permissions"][&key] = reason.into();
                write(&manifest);
                resolve(&plan, root, target)
            };
            match (used, read(" \n ")) {
                (true, Err(why)) => assert!(why.contains(&key) && why.contains(grant), "{why}"),
                (false, Ok(pkg)) => assert!(pkg.purposes.is_empty()),
                _ => panic!("{target:?} mishandled a blank purpose for {grant}"),
            }
            let pkg = read("  Read the label. ").unwrap();
            let want = used.then(|| (key.clone(), "Read the label.".into()));
            assert_eq!(
                pkg.purposes,
                want.into_iter().collect(),
                "{grant} {target:?}"
            );
            assert_eq!(pkg.needs_capture_permission(), helper);
            if target == Ios {
                let app = pkg.ios_entitlements(
                    &Default::default(),
                    "test.scan",
                    SdkTarget::Device,
                    false,
                    false,
                );
                assert_eq!(app.healthkit, grant.starts_with("device.health-"));
                assert!(!app.share_extension(&Default::default()).healthkit);
            }
        }
    }

    let plan = request("auth.redirect", &mut manifest);
    let refused = resolve(&plan, root, Ios).err().unwrap();
    assert!(refused.contains("urlSchemes"), "{refused}");
    manifest["host"] = serde_json::json!({"ios":{"urlSchemes":["appauth"]}});
    write(&manifest);
    let package = resolve(&plan, root, Ios).unwrap();
    assert!(package.callbacks.contains("appauth") && package.purposes.is_empty());
    manifest["protocol_handlers"] = serde_json::json!([
        {"protocol":"sample","url":"/p?source=%s"},
        {"protocol":"appauth","url":"/unexpected/%s"}
    ]);
    write(&manifest);
    let ios = resolve(&plan, root, Ios).unwrap();
    assert_eq!(ios.url_schemes(), ["sample", "appauth"]);
    assert!(!ios.routes.contains_key("appauth"));
    let sdk = SdkTarget::Simulator;
    use exact_apple_stamp::{
        classify::{classify, ClassifyRequest, DevelopmentHost},
        host_manifest::HostPackManifest,
    };
    classify(&ClassifyRequest {
        app_dir: root,
        sdk,
        overrides: Default::default(),
        host_target: exact_apple_stamp::classify::Target::MacArm64,
        host_env: Default::default(),
        development_host: Some(DevelopmentHost {
            manifest: &HostPackManifest::default_for(sdk),
            part_pin: None,
        }),
    })
    .unwrap();
    let fallback = resolve(&plan, root, Macos).unwrap();
    assert_eq!(fallback.callbacks.len(), 2);
    assert!(fallback.routes.is_empty());
    manifest["host"]["macos"] = serde_json::json!({"urlSchemes":["appauth"]});
    write(&manifest);
    let mac = resolve(&plan, root, Macos).unwrap();
    assert_eq!(mac.url_schemes(), ios.url_schemes());
    assert_eq!(mac.routes, ios.routes);
}
