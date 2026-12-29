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
    let both = google.replace("use { ", "use { signInWithApple, ").replace(
        "  view:\n    button",
        r#"  action apple:
    send cred = signInWithApple(nonce="0123456789abcdef")
  view:
    column:
      button("Apple", press=apple)
      button"#,
    );
    fs::write(app.join("app.contract"), both).unwrap();
    for host in ["ios", "macos"] {
        let pkg = packages_for(app, host);
        assert!(pkg.apple_sign_in);
        assert!(pkg.providers[0].bindings.contains("signInWithGoogle"));
        compile(host, &pkg);
    }
}
