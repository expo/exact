use super::*;

#[test]
fn apple_sign_in_links_only_apple_when_called() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    let entry = app.join("app.contract");
    let example = root().join("modules/packages/sign-in/tests/apple");
    fs::copy(example.join("app.contract"), &entry).unwrap();
    let unused = contract::compile("component App:\n  view:\n    text \"Hello\"\n").unwrap();
    for host in ["ios", "macos"] {
        fs::copy(example.join("app.json"), app.join("app.json")).unwrap();
        let select = if host == "ios" { ios } else { macos };
        let plain = select(&unused, app).unwrap();
        assert!(!plain.apple_sign_in && !plain.has_module("ExactSignIn"));
        let pkg = packages_for(app, host);
        assert!(pkg.apple_sign_in);
        let provider = &pkg.providers[0];
        assert_eq!(provider.module, "ExactSignIn");
        assert!(provider
            .sources
            .iter()
            .any(|s| s.ends_with("ExactSignIn.swift")));
        assert!(!provider.bindings.contains("signInWithGoogle"));
    }
}

#[test]
#[ignore = "compiles the Swift sign-in provider"]
fn builds_sign_in_with_either_provider_or_both_on_apple_hosts() {
    compile_example("sign-in/tests/apple");
    let (dir, google) = google_app();
    let app = dir.path();
    for host in ["ios", "macos"] {
        let pkg = packages_for(app, host);
        assert!(!pkg.apple_sign_in);
        let provider = &pkg.providers[0];
        assert!(provider
            .bindings
            .contains("123-ios.apps.googleusercontent.com"));
        assert!(!provider
            .sources
            .iter()
            .any(|p| p.ends_with("AppleProvider.swift")));
        compile(host, &pkg);
    }
    fs::write(app.join("app.contract"), both_providers(&google)).unwrap();
    for host in ["ios", "macos"] {
        let pkg = packages_for(app, host);
        assert!(pkg.apple_sign_in);
        assert!(pkg.providers[0].bindings.contains("signInWithGoogle"));
        compile(host, &pkg);
    }
}

fn both_providers(google: &str) -> String {
    google.replace("use { ", "use { signInWithApple, ").replace(
        "  view:\n    button",
        r#"  action apple:
    send cred = signInWithApple(nonce="0123456789abcdef")
  view:
    column:
      button("Apple", press=apple)
      button"#,
    )
}

fn google_app() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    let example = root().join("modules/packages/sign-in/tests/apple");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(example.join("app.json")).unwrap()).unwrap();
    manifest["grants"] = serde_json::json!(["signin.apple", "signin.google"]);
    let config = &mut manifest["config"][exact_pkg_sign_in::PACKAGE_ID];
    config[exact_pkg_sign_in::GOOGLE_IOS_CLIENT_ID_KEY] =
        "123-ios.apps.googleusercontent.com".into();
    config[exact_pkg_sign_in::GOOGLE_SERVER_CLIENT_ID_KEY] =
        "123-web.apps.googleusercontent.com".into();
    fs::write(app.join("app.json"), manifest.to_string()).unwrap();
    let apple = fs::read_to_string(example.join("app.contract")).unwrap();
    let google = apple.replace("signInWithApple", "signInWithGoogle");
    fs::write(app.join("app.contract"), &google).unwrap();
    (dir, google)
}

#[test]
fn sign_in_updates_must_keep_both_compiled_google_clients() {
    use exact_pkg_sign_in::{GOOGLE_IOS_CLIENT_ID_KEY, GOOGLE_SERVER_CLIENT_ID_KEY, PACKAGE_ID};
    let (dir, google) = google_app();
    let app = dir.path();
    let path = app.join("app.json");
    let original: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for host in ["ios", "macos"] {
        let record = |manifest: &serde_json::Value| -> local::Release {
            fs::write(&path, manifest.to_string()).unwrap();
            let pkg = packages_for(app, host);
            serde_json::from_slice(pkg.receipt.as_ref().unwrap()).unwrap()
        };
        fs::write(app.join("app.contract"), both_providers(&google)).unwrap();
        let linked = record(&original);
        let unchanged = record(&original);
        linked.check(&unchanged).unwrap();
        assert_eq!(
            linked.delivery_capabilities(),
            unchanged.delivery_capabilities()
        );
        for key in [GOOGLE_IOS_CLIENT_ID_KEY, GOOGLE_SERVER_CLIENT_ID_KEY] {
            let mut changed = original.clone();
            changed["config"][PACKAGE_ID][key] = "456-new.apps.googleusercontent.com".into();
            let update = record(&changed);
            assert!(
                linked.check(&update).unwrap_err().contains(PACKAGE_ID),
                "{host} {key}"
            );
            assert!(!update
                .delivery_capabilities()
                .is_subset(&linked.delivery_capabilities()));
        }
        let apple = google.replace("signInWithGoogle", "signInWithApple");
        fs::write(app.join("app.contract"), apple).unwrap();
        let apple_only = record(&original);
        linked.check(&apple_only).unwrap();
        assert!(apple_only
            .delivery_capabilities()
            .is_subset(&linked.delivery_capabilities()));
    }
}

#[test]
#[ignore = "runs the Swift provider in an AppKit window"]
fn google_sign_in_holds_the_window_until_dismissal() {
    let (dir, google) = google_app();
    let app = dir.path();
    fs::write(app.join("app.contract"), both_providers(&google)).unwrap();
    let mut pkg = packages_for(app, "macos");
    let sources = &mut pkg.providers[0].sources;
    let bridge = sources
        .iter_mut()
        .find(|p| p.ends_with("ExactSignInGoogle.swift"))
        .unwrap();
    let source = fs::read_to_string(&bridge).unwrap();
    let mock = source.replace(
        "let webSession = ASWebAuthenticationSession(",
        "let webSession = WebSheet(",
    );
    assert_ne!(source, mock);
    *bridge = app.join("ExactSignInGoogle.swift");
    fs::write(bridge, mock).unwrap();
    sources.push(root().join("modules/packages/sign-in/tests/GoogleSignIn.swift"));
    assert!(build_view(app, &pkg, None).status().unwrap().success());
}
