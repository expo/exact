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
    for (maps, keys) in [
        (false, Some("signal")),
        (false, Some("immediate")),
        (true, None),
        (true, Some("immediate")),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("app");
        super::language_model::write_packages(&app, false, maps, false, keys);
        if keys == Some("signal") {
            check_stage(&app, &dir.path().join("without"), false);
        }
        add_age_request(&app);
        check_stage(&app, &dir.path().join("with"), true);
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

fn check_stage(app: &std::path::Path, out: &std::path::Path, used: bool) {
    stage_package(app, out);
    let jars = std::fs::read_to_string(out.join("ExactLibraries.json")).unwrap();
    assert_eq!(jars.contains("com.google.android.play:age-signals"), used);
    assert_eq!(out.join("PlayAge.kt").exists(), used);
    assert!(jars.contains("com.google.android.gms:play-services-tasks"));
    assert!(!jars.contains("com.google.mlkit:"));
}
