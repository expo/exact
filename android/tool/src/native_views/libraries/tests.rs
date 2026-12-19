use super::{Libraries, Pin};
use crate::native_views::{
    sdk_tests::{aar, resource_app},
    stage_android_native_views,
};
use std::fs;

#[test]
fn seeded_shared_maven_pins_name_both_import_chains_on_conflict() {
    let mut graph = Libraries::default();
    let pin = |version: &str, digest: &str| Pin {
        module: "example:Leaf".into(),
        version: version.into(),
        digest: digest.into(),
        via: format!("example:Scan:1 -> example:Leaf:{version}"),
    };
    graph.merge("local/one", pin("1", "a")).unwrap();
    graph.merge("local/two", pin("1", "a")).unwrap();
    assert_eq!(graph.pins.len(), 1);
    for conflicting in [pin("2", "a"), pin("1", "b")] {
        let err = graph.merge("local/two", conflicting).unwrap_err();
        assert!(
            err.contains("local/one -> example:Scan:1 -> example:Leaf:1")
                && err.contains("local/two -> example:Scan:1 -> example:Leaf:"),
            "{err}"
        );
    }
}

fn refusal(prepare: impl FnOnce(&std::path::Path)) -> String {
    let (tmp, plan) = resource_app();
    let root = tmp.path().join("app");
    let out = tmp.path().join("stage");
    prepare(&root);
    let report = stage_android_native_views(&plan, &root, &out).unwrap_err();
    assert!(!out.exists());
    report
}

fn expect_issue(report: &str, path: &str, problem: &str, remedy: &str) {
    assert!(
        report
            .lines()
            .any(|line| line.contains(path) && line.contains(problem) && line.contains(remedy)),
        "{path} lacks {problem} or {remedy} in {report}"
    );
}

#[test]
fn seeded_aar_bad_jar_and_manifest_do_not_hide_other_entries() {
    let report = refusal(|root| {
        let dir = root.join("modules/one/android");
        fs::write(dir.join("empty.jar"), b"invalid").unwrap();
        fs::write(dir.join("broken.aar"), b"invalid").unwrap();
        aar(root, "one", "example.one", "libs/empty.jar", "invalid", "<");
    });
    for path in [
        "broken.aar",
        "empty.jar",
        "widgets.aar!/libs/empty.jar",
        "widgets.aar!/AndroidManifest.xml",
    ] {
        let issue = format!("local/one -> {path}:");
        assert!(
            report
                .lines()
                .any(|line| line.starts_with(&issue) && line.contains("Supply a valid")),
            "{report}"
        );
    }
    assert!(!report.contains("Traceback"), "{report}");
}

const MANIFEST: &str = "local/one -> widgets.aar!/AndroidManifest.xml";

#[test]
fn seeded_aar_feature_after_an_unsupported_component() {
    let xml = r#"<application><provider/></application>
        <uses-feature xmlns:android="http://schemas.android.com/apk/res/android" android:name="android.hardware.wifi"/>"#;
    let report = refusal(|root| aar(root, "one", "example.one", "R.txt", "ids", xml));
    expect_issue(&report, MANIFEST, "application", "Use a library");
    expect_issue(
        &report,
        MANIFEST,
        "uses-feature android.hardware.wifi",
        "Use a library",
    );
}

fn unsupported_entry(file: &str, remedy: &str) {
    let report = refusal(|root| aar(root, "one", "example.one", file, "data", "<uses-feature/>"));
    expect_issue(&report, MANIFEST, "uses-feature", "Use a library");
    expect_issue(&report, "local/one -> widgets.aar!/", file, remedy);
}

#[test]
fn seeded_aar_consumer_rules() {
    unsupported_entry("proguard.txt", "without consumer shrinker rules");
}

#[test]
fn seeded_aar_native_code() {
    unsupported_entry(
        "jni/arm64-v8a/librender.so",
        "without native shared objects",
    );
}

#[test]
fn seeded_aar_prefab() {
    unsupported_entry(
        "prefab/modules/render/include/map.hpp",
        "without Prefab files",
    );
}

#[test]
fn seeded_aar_resource_path() {
    unsupported_entry("res/../escape.xml", "supported resource paths");
}

#[test]
fn seeded_aar_assets() {
    unsupported_entry("assets/map.json", "without embedded assets");
}

#[test]
fn seeded_aar_permissions_keep_their_sources_across_archives_and_packages() {
    let report = refusal(|root| {
        let requests = r#"<uses-permission android:name="android.permission.INTERNET"/>
            <uses-permission android:name="android.permission.ACCESS_FINE_LOCATION"/>
            <uses-permission android:name="android.permission.ACCESS_COARSE_LOCATION"/>"#;
        aar(
            root,
            "one",
            "example.one",
            "proguard.txt",
            "rules",
            requests,
        );
        let first = root.join("modules/one/android");
        fs::rename(first.join("widgets.aar"), first.join("location.aar")).unwrap();
        for owner in ["one", "two"] {
            aar(root, owner, "example.map", "R.txt", "ids", requests);
        }
        let app = root.join("app.json");
        let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&app).unwrap()).unwrap();
        json["android"] = serde_json::json!({"permissions":["android.permission.INTERNET"]});
        fs::write(app, json.to_string()).unwrap();
    });
    assert_eq!(report.lines().count(), 7, "{report}");
    assert!(!report.contains("INTERNET"), "{report}");
    expect_issue(
        &report,
        "local/one -> location.aar!/proguard.txt",
        "unsupported",
        "Use a library",
    );
    for archive in ["one -> location", "one -> widgets", "two -> widgets"] {
        let path = format!("local/{archive}.aar!/AndroidManifest.xml");
        for name in ["ACCESS_FINE_LOCATION", "ACCESS_COARSE_LOCATION"] {
            expect_issue(&report, &path, name, "app.json android.permissions");
        }
    }
}
