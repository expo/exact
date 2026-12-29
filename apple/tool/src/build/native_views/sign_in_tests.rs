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

/// Builds the sign-in module with a stand-in web session and `fault` in its provider.
fn google_probe(
    host: &str,
    fault: Option<(&str, &str)>,
) -> (tempfile::TempDir, std::process::Command) {
    let (dir, google) = google_app();
    let app = dir.path();
    fs::write(app.join("app.contract"), both_providers(&google)).unwrap();
    let mut pkg = packages_for(app, host);
    let sources = &mut pkg.providers[0].sources;
    let mut change = |file: &str, changes: &[(&str, &str)]| {
        let path = sources.iter_mut().find(|p| p.ends_with(file)).unwrap();
        let mut source = fs::read_to_string(&path).unwrap();
        for (from, to) in changes {
            assert_eq!(source.matches(from).count(), 1, "{from}");
            source = source.replace(from, to);
        }
        *path = app.join(file);
        fs::write(path, source).unwrap();
    };
    change(
        "ExactSignInGoogle.swift",
        &[(
            "let webSession = ASWebAuthenticationSession(",
            "let webSession = WebSheet(",
        )],
    );
    let mut changes = Vec::from_iter(fault);
    changes.push((".seconds(3)", "dismissalLimit"));
    change("GoogleProvider.swift", &changes);
    sources.push(root().join("modules/packages/sign-in/tests/GoogleSignIn.swift"));
    let simulator = (host == "ios").then_some("arm64-apple-ios17.0-simulator");
    let probe = build_view_for(app, &pkg, None, simulator);
    (dir, probe)
}

const UNBOUNDED: (&str, &str) = (", .now < limit", "");

#[test]
#[ignore = "runs the Swift provider in an AppKit window"]
fn google_sign_in_holds_the_window_until_dismissal() {
    let (_dir, mut probe) = google_probe("macos", None);
    assert!(probe.status().unwrap().success());
}

#[test]
#[ignore = "runs the Swift provider in an AppKit window"]
fn seeded_faults_of_the_google_dismissal_are_noticed() {
    let sheet = "presenter.attachedSheet != nil";
    let faults = [
        ((sheet, "false"), "Precondition failed"),
        ((sheet, "true"), "still pending, sheetGone"),
        (
            ("presenter.isVisible && ", ""),
            "still pending, windowClosed",
        ),
        (UNBOUNDED, "still pending, sheetStays"),
    ];
    std::thread::scope(|scope| {
        for (fault, notice) in faults {
            scope.spawn(move || {
                let (_dir, mut probe) = google_probe("macos", Some(fault));
                let result = probe.output().unwrap();
                let output = [result.stdout, result.stderr].concat();
                let output = String::from_utf8_lossy(&output);
                assert!(
                    !result.status.success() && output.contains(notice),
                    "{fault:?}: {output}"
                );
            });
        }
    });
}

#[test]
#[ignore = "runs the Swift provider on a simulator"]
fn google_sign_in_holds_the_ios_window_until_dismissal() -> crate::Result<()> {
    let sheet = "presenter.presentedViewController != nil";
    let runs = [
        (None, "passed"),
        (Some((sheet, "false")), "Precondition failed"),
        (Some((sheet, "true")), "still pending, sheetGone"),
        (Some(UNBOUNDED), "still pending, sheetStays"),
    ];
    let mut device = crate::simulator::Simulator::named("google-sign-in")?;
    for (fault, notice) in runs {
        let (_dir, probe) = google_probe("ios", fault);
        let result = device.run_probe(Path::new(probe.get_program()))?;
        let output = [result.stdout, result.stderr].concat();
        let output = String::from_utf8_lossy(&output);
        assert!(
            result.status.success() == fault.is_none() && output.contains(notice),
            "{fault:?}: {output}"
        );
    }
    device.delete()
}
