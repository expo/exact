use super::{ran_with_kotlin, run_generated_calls, stage_package};

#[test]
#[ignore = "requires Gradle, Android SDK, Kotlin and Java 17 or newer"]
fn through_generated_calls() {
    if ran_with_kotlin("native_views_tests::play_age_signals::through_generated_calls") {
        return;
    }
    run_generated_calls("age-range", "play", "exact.android.PlayAgeTestKt");
}

#[test]
#[ignore = "requires Gradle and the Android SDK"]
fn only_link_when_called_and_share_play_services() {
    if ran_with_kotlin(
        "native_views_tests::play_age_signals::only_link_when_called_and_share_play_services",
    ) {
        return;
    }
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../modules/packages/age-range/tests/play");
    let dir = tempfile::tempdir().unwrap();
    let offline = dir.path().join("offline");
    crate::native_views::stage_or_check(
        &super::android_plan(&fixture),
        &fixture,
        Some(&offline),
        None,
        true,
    )
    .unwrap();
    let manifest = std::fs::read_to_string(offline.join("AndroidManifest.xml")).unwrap();
    assert!(!manifest.contains("android.permission.INTERNET"));
    assert!(!manifest.contains("android.permission.ACCESS_NETWORK_STATE"));
    assert!(offline.join("PlayAge.kt").exists());

    for (maps, keys, push, readers) in [
        (false, Some("signal"), false, false),
        (false, Some("immediate"), false, false),
        (true, None, false, false),
        (true, Some("signal"), false, false),
        (true, Some("signal"), true, false),
        (true, None, true, true),
        (true, Some("immediate"), false, false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("app");
        super::language_model::write_readers(&app, readers, maps, push, keys, readers);
        if !maps && keys == Some("signal") {
            check_stage(&app, &dir.path().join("without"), false, false);
        }
        add_age_request(&app);
        check_stage(&app, &dir.path().join("with"), true, readers);
    }
}

fn add_age_request(app: &std::path::Path) {
    let mut manifest = crate::hybrid_verify::app_config(app).unwrap();
    manifest["packages"]
        .as_array_mut()
        .unwrap()
        .push("@exact/age-range".into());
    manifest["grants"]
        .as_array_mut()
        .unwrap()
        .push("device.age-range".into());
    std::fs::write(app.join("app.json"), manifest.to_string()).unwrap();
    let entry = std::fs::read_to_string(app.join("app.contract")).unwrap();
    let with_age = format!(
        r#"use requestPlayAgeSignals, PlayAgeSignals from "@exact/age-range"
{entry}"#
    )
    .replace(
        "  view:",
        r#"  mutation age as shape PlayAgeSignals
  action ask:
    send age = requestPlayAgeSignals(mandatoryOnly=true)
  view:"#,
    )
    .replace("    column:", "    column:\n      button \"Age\" press=ask");
    std::fs::write(app.join("app.contract"), with_age).unwrap();
}

fn check_stage(app: &std::path::Path, out: &std::path::Path, used: bool, readers: bool) {
    stage_package(app, out);
    let modules = super::language_model::pinned_modules(out);
    assert_eq!(
        modules.contains("com.google.android.play:age-signals"),
        used
    );
    assert_eq!(out.join("PlayAge.kt").exists(), used);
    assert!(modules.contains("com.google.android.gms:play-services-tasks"));
    assert_eq!(
        modules.iter().any(|id| id.starts_with("com.google.mlkit:")),
        readers
    );
}

#[test]
fn release_pins_shared_age_dependencies() {
    let digest = |maps| {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("app");
        super::language_model::write_packages(&app, false, maps, false, Some("immediate"));
        add_age_request(&app);
        crate::native_views::inspect(&app, &super::android_plan(&app))
            .unwrap()
            .implementations["@exact/age-range"]
            .clone()
    };
    assert_ne!(digest(false), digest(true));
}
