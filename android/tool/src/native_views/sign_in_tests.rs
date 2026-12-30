//! Sign in with Google through Android's Credential Manager.

use super::{android_plan, ran_with_kotlin, run_staged, stage_package};
use crate::native_views::stage_android_native_views;
use std::{fs, path::Path};

#[test]
fn google_sign_in_links_no_library_and_names_the_server_client() {
    let app =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../modules/packages/sign-in/tests/google");
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("google");
    stage_package(&app, &out);
    assert!(out.join("GoogleSignIn.kt").is_file());
    let client = fs::read_to_string(out.join("GoogleClient.kt")).unwrap();
    assert!(
        client.contains(r#"SERVER_CLIENT_ID = "1234-server.apps.googleusercontent.com""#),
        "{client}"
    );
    // The release record exists only for an app that links a library or declares a component.
    assert!(!out.join("ExactModules.json").exists());
    assert!(!out.join("LegacyGoogle.kt").exists());

    let settings = fs::read_to_string(app.join("app.json")).unwrap();
    let plan = android_plan(&app);
    for (from, to, message) in [
        (
            "1234-server.apps.googleusercontent.com",
            " ",
            "google.serverClientId",
        ),
        (r#""signin.google""#, "", "signin.google"),
    ] {
        let copy = tempfile::tempdir().unwrap();
        let changed = settings.replace(from, to);
        assert_ne!(changed, settings);
        fs::write(copy.path().join("app.json"), changed).unwrap();
        let staged = dir.path().join("refused");
        let error = stage_android_native_views(&plan, copy.path(), &staged).unwrap_err();
        assert!(error.contains(message), "{error}");
    }
}

#[test]
#[ignore = "requires the Android SDK, Gradle, Kotlin and Java 17 or newer"]
fn google_through_generated_calls() {
    if ran_with_kotlin("native_views_tests::sign_in::google_through_generated_calls") {
        return;
    }
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../modules/packages/sign-in/tests");
    let mut doubles = vec![tests.join("android")];
    doubles.extend(
        ["Android", "Context", "Credentials", "Json", "Os"]
            .map(|name| tests.join(format!("../../passkeys/tests/android/{name}.kt"))),
    );
    let settings = fs::read_to_string(tests.join("google/app.json")).unwrap();
    for legacy in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("app");
        fs::create_dir(&app).unwrap();
        fs::copy(tests.join("google/app.contract"), app.join("app.contract")).unwrap();
        let mut config: serde_json::Value = serde_json::from_str(&settings).unwrap();
        let main = if legacy {
            config["config"]["@exact/sign-in"]["google.androidLegacy"] = "play-services".into();
            "exact.android.LegacyGoogleTest"
        } else {
            "exact.android.GoogleSignInTestKt"
        };
        fs::write(app.join("app.json"), config.to_string()).unwrap();
        let staged = dir.path().join("staged");
        stage_package(&app, &staged);
        if legacy {
            let manifest = super::linked_manifest(&staged, "dev.exact.alarm");
            assert!(manifest.contains("identityauth.HiddenActivity"));
            assert!(manifest.contains("identitycredentials.IdentityCredentialApiHiddenActivity"));
        }
        run_staged(&staged, main, &doubles);
    }
}

#[test]
fn legacy_google_and_immediate_passkeys_share_the_play_services_project() {
    let app = tempfile::tempdir().unwrap();
    let app = app.path();
    let mut config = serde_json::json!({
        "app": {"id": "dev.example.preview", "name": "Preview"},
        "packages": ["@exact/sign-in", "@exact/passkeys"],
        "grants": ["signin.google", "passkeys"],
        "config": {"@exact/sign-in": {"google.serverClientId": "client.apps.googleusercontent.com"}}
    });
    fs::write(
        app.join("app.contract"),
        r#"use signInWithGoogle, SignInCredential from "@exact/sign-in"
use get, PasskeyResult from "@exact/passkeys"

component App:
  mutation cred as shape SignInCredential
  action start:
    send cred = signInWithGoogle(nonce="0123456789abcdef0123456789abcdef")
  mutation login as shape PasskeyResult
  action enter:
    send login = get(options="{}", preferImmediatelyAvailableCredentials=true)
  view:
    column:
      button("Continue", press=start)
      button("Passkey", press=enter)
"#,
    )
    .unwrap();
    let record = |settings: &serde_json::Value| {
        fs::write(app.join("app.json"), settings.to_string()).unwrap();
        crate::native_views::inspect(app, &android_plan(app))
            .unwrap()
            .implementations
    };
    let standard = record(&config);
    assert!(!standard.contains_key("@exact/sign-in"));
    config["config"]["@exact/sign-in"]["google.androidLegacy"] = "play-services".into();
    let both = record(&config);
    assert!(both.contains_key("@exact/sign-in"));
    assert_ne!(standard["@exact/passkeys"], both["@exact/passkeys"]);
}
