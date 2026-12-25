use super::*;
use crate::admit_ios_plan;
use Target::{Ios, Macos};

#[test]
fn a_provider_that_starts_live_activities_needs_the_grant_and_gets_the_key() {
    use exact_apple_stamp::plist::{render_info_plist, PlistOptions};
    let app = tempfile::tempdir().unwrap();
    let root = app.path();
    let dir = root.join("modules/reading");
    fs::create_dir_all(dir.join("ios")).unwrap();
    fs::write(dir.join("ios/Provider.swift"), "").unwrap();
    let entry = root.join("app.contract");
    fs::write(
        &entry,
        r#"use start from "local/reading"
component App:
  mutation answer as shape string
  action read:
    send answer = start()
  view:
    button "Read" press=read
"#,
    )
    .unwrap();
    let grant = "device.live-activities";
    for (requires, grants, key) in [
        ("", vec![], Some(false)),
        ("  requires device.live-activities\n", vec![], None),
        (
            "  requires device.live-activities\n",
            vec![grant],
            Some(true),
        ),
    ] {
        fs::write(
            dir.join("module.contract"),
            format!("module:\n{requires}  async start() -> string\n"),
        )
        .unwrap();
        let manifest = serde_json::json!({
            "app": {"name": "Reading", "id": "test.reading"},
            "packages": ["local/reading"],
            "grants": grants,
        });
        fs::write(root.join("app.json"), manifest.to_string()).unwrap();
        let plan = contract::compile_path(&entry).unwrap();
        let built = resolve(&plan, root, Target::Ios);
        let Some(key) = key else {
            assert!(built.err().unwrap().contains(grant));
            continue;
        };
        let mut opts = PlistOptions::minimal("test.reading", "Reading");
        built.unwrap().apply_plist(&mut opts);
        let xml = render_info_plist(&opts);
        assert_eq!(
            xml.contains("<key>NSSupportsLiveActivities</key><true/>"),
            key
        );
    }
}

#[test]
fn a_call_requires_the_declared_apple_permission() {
    check_permissions(
        "scan",
        "present scan() -> string",
        r#"  mutation answer as shape string
  action capture:
    send answer = scan()
  view:
    button "Scan" press=capture
"#,
    );
}

#[test]
fn a_view_requires_the_declared_apple_permission() {
    check_permissions(
        "photo-card",
        "view photo-card:\n    prop index: number",
        "  view:\n    photo-card index=1 width=100 height=100\n",
    );
}

fn check_permissions(name: &str, api: &str, body: &str) {
    use SdkTarget::Device;
    const ID: &str = "test.scan";
    let app = tempfile::tempdir().unwrap();
    let root = app.path();
    let dir = root.join("modules/camera");
    for host in ["ios", "macos"] {
        let provider = dir.join(host);
        fs::create_dir_all(&provider).unwrap();
        fs::write(provider.join("Provider.swift"), "").unwrap();
    }
    let entry = root.join("app.contract");
    let source = format!(
        r#"use {name} from "local/camera"
routes nav:
  home "/"
  scanLink "/p" ?source: string = ""
component App:
{body}"#
    );
    fs::write(&entry, source).unwrap();
    let mut manifest =
        serde_json::json!({"app":{"name":"Scan","id":ID},"packages":["local/camera"]});
    let write =
        |doc: &serde_json::Value| fs::write(root.join("app.json"), doc.to_string()).unwrap();
    let request = |grant, manifest: &mut serde_json::Value| {
        let module = format!("module:\n  requires {grant}\n  {api}\n");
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

        for (reason, problem) in [
            (None, Some(grant)),
            (Some("Bad\0XML"), Some("U+0000")),
            (Some("  Sort receipts.  "), None),
        ] {
            if let Some(text) = reason {
                manifest["apple"]["permissions"][&key] = text.into();
                write(&manifest);
            }
            for target in [Ios, Macos] {
                let used = host.is_none_or(|h| h == target);
                let result = resolve(&plan, root, target);
                if let (true, Some(issue)) = (used, problem) {
                    let why = result.err().unwrap();
                    assert!(why.contains(&key) && why.contains(issue), "{why}");
                    if target == Ios {
                        check_and_build_refuse(root, &plan, issue, &key);
                    }
                    continue;
                }
                let pkg = result.unwrap();
                let approved = used.then(|| (key.clone(), "Sort receipts.".into()));
                let purposes = approved.into_iter().collect();
                assert_eq!(pkg.purposes, purposes, "{grant} {target:?} {reason:?}");
                let capture = matches!(purpose, "Camera" | "Microphone");
                assert_eq!(pkg.needs_capture_permission(), capture);
                if target == Ios {
                    admit_ios_plan(&plan, root, false).unwrap();
                    let profile = Default::default();
                    let app = pkg.ios_entitlements(&profile, ID, Device, false, false);
                    assert_eq!(app.healthkit, grant.starts_with("device.health-"));
                    assert!(!app.share_extension(&Default::default()).healthkit);
                }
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

fn check_and_build_refuse(root: &Path, plan: &Plan, issue: &str, key: &str) {
    use crate::build::{build_app_core_from, Options};
    let errors = admit_ios_plan(plan, root, false).unwrap_err();
    let [absent] = errors.as_slice() else {
        panic!("expected {key} to be invalid, got {errors:?}")
    };
    let field = format!("apple.permissions.{key}");
    assert_eq!(absent.key.as_deref(), Some(field.as_str()), "{absent:?}");
    assert!(absent.message.contains(issue), "{absent:?}");
    let fix = absent.guidance.as_deref().unwrap();
    assert!(fix.contains("app.json") && fix.contains(&field), "{fix}");

    let options = Options {
        simulator: true,
        development: true,
        reference: false,
    };
    let build = build_app_core_from(options, "scanner", &root.join("app.contract"))
        .unwrap_err()
        .outcome();
    let [finding] = build.findings.as_slice() else {
        panic!("{:?}", build.findings);
    };
    assert_eq!(finding.class, exact_diag::Class::Finding);
    assert_eq!(finding.actual, absent.key);
    assert_eq!(finding.expected, absent.guidance);
    assert_eq!(finding.message, absent.message);
}
