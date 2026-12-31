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
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    std::fs::create_dir(&app).unwrap();
    let account = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../modules/packages/passkeys/tests/details");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(account.join("app.json")).unwrap()).unwrap();
    manifest["packages"]
        .as_array_mut()
        .unwrap()
        .push("@exact/age-range".into());
    manifest["grants"]
        .as_array_mut()
        .unwrap()
        .push("device.age-range".into());
    std::fs::write(app.join("app.json"), manifest.to_string()).unwrap();
    let entry = std::fs::read_to_string(account.join("app.contract")).unwrap();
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
    for (fixture, used) in [(&account, false), (&app, true)] {
        let out = dir.path().join(used.to_string());
        stage_package(fixture, &out);
        let jars = std::fs::read_to_string(out.join("ExactLibraries.json")).unwrap();
        assert_eq!(jars.contains("com.google.android.play:age-signals"), used);
        assert_eq!(out.join("PlayAge.kt").exists(), used);
    }
}
