//! Literal `Info.plist` keys that an app sets for a native SDK.
use super::*;

const CONSUMABLES: &str = "SKIncludeConsumableInAppPurchaseHistory";

fn keys(host: &str, keys: Value) -> Result<BTreeMap<String, Value>, String> {
    let target = if host == "ios" {
        Target::Ios
    } else {
        Target::Macos
    };
    info_keys(
        &serde_json::json!({"host":{(host):{"infoPlist":keys}}}),
        target,
    )
}

#[test]
fn an_app_sets_the_keys_that_the_build_does_not_write() {
    for host in ["ios", "macos"] {
        let all = serde_json::json!({
            (CONSUMABLES):true, "Sdk~ipad":"a", "Limit":3, "Ratio":0.5,
            "Servers":[{"name":"one","ports":[1, 2]}],
            // No grant writes this text, so apple.permissions has no use for it.
            "NSMotionUsageDescription":"Counts your steps."
        });
        assert_eq!(serde_json::json!(keys(host, all.clone()).unwrap()), all);
        for (value, message) in [
            (serde_json::json!([]), "must be an object"),
            (
                serde_json::json!({"Key":null}),
                "infoPlist.Key: use a string",
            ),
            (
                serde_json::json!({"Key":[{"a":null}]}),
                "infoPlist.Key: use a string",
            ),
            (serde_json::json!({"":true}), "use a string"),
            (serde_json::json!({"Key":"a\u{0}"}), "control characters"),
            (
                serde_json::json!({"Key":{"a\u{FFFF}":1}}),
                "control characters",
            ),
            (
                serde_json::json!({"CFBundleIdentifier":"other"}),
                "Set app.id",
            ),
            (
                serde_json::json!({"CFBundleDisplayName~ipad":"Other"}),
                "Set app.name",
            ),
            (
                serde_json::json!({"CFBundleVersion-iphoneos":"2"}),
                "Set app.buildNumber",
            ),
            (
                serde_json::json!({"NSCameraUsageDescription":"Scan"}),
                "Write the text in apple.permissions.NSCameraUsageDescription",
            ),
            (serde_json::json!({"ExactStartURL":"/"}), "Exact writes it"),
        ] {
            let error = keys(host, value).unwrap_err();
            assert!(error.contains(message), "{host}: {error}");
        }
    }
    let modes = serde_json::json!({"UIBackgroundModes":["fetch"]});
    let error = keys("ios", modes).unwrap_err();
    assert!(error.contains("device.bluetooth-background"), "{error}");
    let always = serde_json::json!({"NSLocationAlwaysAndWhenInUseUsageDescription":"Maps."});
    let error = keys("ios", always).unwrap_err();
    assert!(
        error.contains("Set apple.permissions.NSLocationWhenInUseUsageDescription"),
        "{error}"
    );
    let live = serde_json::json!({"NSSupportsLiveActivities":true});
    let error = keys("ios", live).unwrap_err();
    assert!(error.contains("Grant device.live-activities"), "{error}");
    // The Mac build writes neither.
    let mac = serde_json::json!({
        "LSApplicationCategoryType":"public.app-category.games",
        "NSLocationUsageDescription":"Finds shops near you."
    });
    keys("macos", mac).unwrap();
}

#[test]
fn seeded_an_update_cannot_change_a_literal_key() {
    let app = App::new();
    app.file(
        "modules/scanner/module.contract",
        "module:\n  present start() -> bool\n",
    );
    let release = |keys: Value| {
        let doc =
            serde_json::json!({"packages":["local/scanner"],"host":{"ios":{"infoPlist":keys}}});
        app.file("app.json", &doc.to_string());
        release_for(&app.0, Target::Ios, "shop", &["local/scanner"]).unwrap()
    };
    let without = release(serde_json::json!({}));
    let with = release(serde_json::json!({(CONSUMABLES):true}));
    let off = release(serde_json::json!({(CONSUMABLES):false}));
    assert!(!serde_json::to_string(&without)
        .unwrap()
        .contains("info_keys"));
    with.check(&with).unwrap();
    with.check(&without).unwrap();
    assert!(with
        .delivery_capabilities()
        .is_superset(&without.delivery_capabilities()));
    for shipped in [&without, &off] {
        let error = shipped.check(&with).unwrap_err();
        assert!(
            error.contains(CONSUMABLES) && error.contains("requires a new binary"),
            "{error}"
        );
        assert!(!shipped
            .delivery_capabilities()
            .is_superset(&with.delivery_capabilities()));
    }
}
