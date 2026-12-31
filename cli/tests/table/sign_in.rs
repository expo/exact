//! Which hosts admit Sign in with Google.
use super::*;

const MANIFEST: &str = include_str!("../../../modules/packages/sign-in/tests/google/app.json");

fn app(manifest: &str) -> [(&'static str, &[u8]); 3] {
    [
        ("app.json", manifest.as_bytes()),
        (
            "app.contract",
            include_bytes!("../../../modules/packages/sign-in/tests/google/app.contract"),
        ),
        (
            "app.test.contract",
            include_bytes!("../../../modules/packages/sign-in/tests/google/app.test.contract"),
        ),
    ]
}

#[test]
fn google_sign_in_checks_the_native_client_only_on_apple_hosts() {
    for op in ["exact check android", "exact check web", "exact test"] {
        let (out, _) = run(op, &app(MANIFEST));
        assert_eq!(out.exit_code, 0, "{op}: {:?}", out.findings);
    }
    for host in ["ios", "macos"] {
        let op = format!("exact check {host} --strict");
        for client in [
            "1234-ios.apps.googleusercontent.com",
            "",
            "bad/id.apps.googleusercontent.com",
            "1234-server.apps.googleusercontent.com",
        ] {
            let manifest = MANIFEST.replace(
                r#""google.serverClientId""#,
                &format!(r#""google.iosClientId": "{client}", "google.serverClientId""#),
            );
            let (out, _) = run(&op, &app(&manifest));
            if client.starts_with("1234-ios") {
                assert_eq!(out.exit_code, 0, "{op}: {:?}", out.findings);
            } else {
                assert_ne!(out.exit_code, 0);
                assert!(
                    out.findings
                        .iter()
                        .any(|f| f.message.contains("google.iosClientId")),
                    "{:?}",
                    out.findings
                );
            }
        }
    }
    for host in ["linux", "windows"] {
        let (out, _) = run(&format!("exact check {host}"), &app(MANIFEST));
        assert_ne!(out.exit_code, 0, "{host} admits a call without a provider");
    }
}

#[test]
fn google_sign_in_needs_the_client_id_of_the_server() {
    let id = "1234-server.apps.googleusercontent.com";
    let empty = MANIFEST.replace(id, "");
    assert_ne!(empty, MANIFEST);
    let (out, _) = run("exact check android", &app(&empty));
    let missing = finding(&out, "[manifest-config-missing]").expect("the check passed");
    assert!(missing.message.contains("google.serverClientId"));
}

#[test]
fn google_legacy_android_is_an_optional_build_setting() {
    for value in ["play-services", "unknown"] {
        let manifest = MANIFEST.replace(
            r#""google.serverClientId""#,
            &format!(r#""google.androidLegacy": "{value}", "google.serverClientId""#),
        );
        let (out, _) = run("exact check android", &app(&manifest));
        if value == "unknown" {
            assert_ne!(out.exit_code, 0);
            assert!(out
                .findings
                .iter()
                .any(|f| f.message.contains("google.androidLegacy")));
        } else {
            assert_eq!(out.exit_code, 0, "{:?}", out.findings);
            // The computer that runs this test may lack Gradle, which the app needs.
            let others = |f: &&exact_diag::Diagnostic| f.actual.as_deref() != Some("gradle");
            assert_eq!(out.findings.iter().find(others), None);
        }
    }
}
