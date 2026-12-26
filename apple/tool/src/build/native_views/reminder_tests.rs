//! Local reminders and push registration, together and apart.
use super::*;

#[test]
fn standalone_reminders_link_only_the_local_notification_slice() {
    check_reminder_providers(|_, _| {});
}

fn check_reminder_providers(check: impl Fn(&str, &Packages)) {
    use exact_pkg_notifications::PACKAGE_ID;
    let app = tempfile::tempdir().unwrap();
    let entry = app.path().join("app.contract");
    fs::write(
        &entry,
        format!(
            r#"use scheduleLocal from "{PACKAGE_ID}"
component App:
  action remind:
    scheduleLocal(id="review", title="Read", body="Chapter 3", requestPermission=true)
  view:
    button "Notify" press=remind
"#
        ),
    )
    .unwrap();
    let manifest = app.path().join("app.json");
    let granted = serde_json::json!({
        "app":{"name":"Read","id":"dev.exact.read"},
        "packages":[PACKAGE_ID],
        "grants":["notifications.deliver"]
    })
    .to_string();
    for host in ["ios", "macos"] {
        fs::write(&manifest, &granted).unwrap();
        let contract::PortCompiled::Ordinary(plan, _) =
            contract::compile_path_ported_for_target(&entry, host).unwrap()
        else {
            panic!("expected an ordinary app")
        };
        let load = || {
            if host == "ios" {
                ios(&plan, app.path())
            } else {
                macos(&plan, app.path())
            }
        };
        let pkg = load().unwrap();
        assert!(pkg.calls && !pkg.temporary_files);
        assert_eq!(pkg.operations.len(), 1);
        assert_eq!(pkg.operations[0].name, "scheduleLocal");
        assert!(!pkg.push_notifications());
        check(host, &pkg);
        fs::write(&manifest, granted.replace("\"notifications.deliver\"", "")).unwrap();
        assert!(load().err().unwrap().contains("notifications.deliver"));
    }
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "hourly: compiles both Swift providers with Xcode"]
fn standalone_reminders_compile_for_both_apple_hosts() {
    check_reminder_providers(|host, pkg| {
        let (sdk_name, triple) = if host == "ios" {
            ("iphonesimulator", "arm64-apple-ios17.0-simulator")
        } else {
            ("macosx", "arm64-apple-macos14.0")
        };
        let sdk = std::process::Command::new("xcrun")
            .args(["--sdk", sdk_name, "--show-sdk-path"])
            .output()
            .unwrap();
        let sdk = String::from_utf8(sdk.stdout).unwrap();
        let out = tempfile::tempdir().unwrap();
        let ctx = Build {
            out: out.path(),
            cache: out.path(),
            resources: out.path(),
            sdk: sdk.trim(),
            sdk_name,
            triple,
            has_exact_modules: false,
        };
        pkg.attach(&ctx, &mut Vec::new()).unwrap();
    });
}

#[test]
fn apns_registration_needs_its_own_grant_and_can_share_local_reminders() {
    use exact_pkg_notifications::PACKAGE_ID;
    let app = tempfile::tempdir().unwrap();
    let entry = app.path().join("app.contract");
    let manifest = app.path().join("app.json");
    for local in [false, true] {
        let (additional, schedule) = if local {
            (
                ", scheduleLocal",
                "    scheduleLocal(id=\"test\", title=\"Ready\")\n",
            )
        } else {
            ("", "")
        };
        let source = format!(
            r#"use PushSubscription, subscribePush, unsubscribePush{additional} from "{PACKAGE_ID}"
component App:
  mutation registered as shape PushSubscription
  action enable:
{schedule}    send registered = subscribePush()
  action disable:
    unsubscribePush()
  view:
    column:
      button "Enable" press=enable
      button "Disable" press=disable
"#
        );
        fs::write(&entry, source).unwrap();
        let mut grants = vec!["notifications.push"];
        if local {
            grants.push("notifications.deliver");
        }
        let mut json = serde_json::json!({
            "app":{"name":"Reader","id":"dev.exact.reader"},
            "packages":[PACKAGE_ID], "grants":grants
        });
        fs::write(&manifest, json.to_string()).unwrap();
        let contract::PortCompiled::Ordinary(plan, _) =
            contract::compile_path_ported_for_target(&entry, "ios").unwrap()
        else {
            panic!()
        };
        let package = ios(&plan, app.path()).unwrap();
        assert!(package.push_notifications());
        assert_eq!(package.operations.len(), if local { 3 } else { 2 });
        assert!(package
            .operations
            .iter()
            .any(|op| op.name == "subscribePush"));
        json["grants"] = serde_json::json!(["notifications.deliver"]);
        fs::write(&manifest, json.to_string()).unwrap();
        assert!(ios(&plan, app.path())
            .err()
            .unwrap()
            .contains("notifications.push"));
    }
}
