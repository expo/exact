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
fn google_sign_in_answers_on_android_and_the_web() {
    for op in ["exact check android", "exact check web", "exact test"] {
        let (out, _) = run(op, &app(MANIFEST));
        assert_eq!(out.exit_code, 0, "{op}: {:?}", out.findings);
    }
    for host in ["ios", "macos", "linux", "windows"] {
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
