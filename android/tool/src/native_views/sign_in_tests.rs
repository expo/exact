//! Sign in with Google through Android's Credential Manager.

use super::{android_plan, run_with_doubles, stage_package};
use crate::native_views::stage_android_native_views;

#[test]
fn google_sign_in_links_no_library_and_names_the_server_client() {
    let app = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../modules/packages/sign-in/tests/google");
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("google");
    stage_package(&app, &out);
    assert!(out.join("GoogleSignIn.kt").is_file());
    let client = std::fs::read_to_string(out.join("GoogleClient.kt")).unwrap();
    assert!(
        client.contains(r#"SERVER_CLIENT_ID = "1234-server.apps.googleusercontent.com""#),
        "{client}"
    );
    // The release record exists only for an app that links a library or declares a component.
    assert!(!out.join("ExactModules.json").exists());

    let settings = std::fs::read_to_string(app.join("app.json")).unwrap();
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
        std::fs::write(copy.path().join("app.json"), changed).unwrap();
        let staged = dir.path().join("refused");
        let error = stage_android_native_views(&plan, copy.path(), &staged).unwrap_err();
        assert!(error.contains(message), "{error}");
    }
}

#[test]
#[ignore = "requires the Android SDK, Kotlin and Java 17 or newer"]
fn google_through_generated_calls() {
    // The doubles of Credential Manager that the passkey calls use.
    let passkeys = "../../passkeys/tests/android";
    let framework = ["Android", "Context", "Credentials", "Json", "Os", "Signal"];
    let framework = framework.map(|name| format!("{passkeys}/{name}.kt"));
    let mut doubles = vec!["android"];
    doubles.extend(framework.iter().map(String::as_str));
    run_with_doubles(
        "sign-in",
        "google",
        "exact.android.GoogleSignInTestKt",
        &doubles,
    );
}
