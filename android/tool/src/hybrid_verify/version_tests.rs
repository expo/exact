use super::*;

#[test]
fn play_keeps_the_application_id_and_label_without_selecting_an_apk_version() {
    let app = tempfile::tempdir().unwrap();
    std::fs::write(
        app.path().join("app.json"),
        r#"{"app":{"id":"org.exact.probe","name":"Probe: A & B","version":"2","buildNumber":"2.3"},
            "host":{"android":{"applicationId":"org.exact.play"}}}"#,
    )
    .unwrap();
    assert_eq!(
        hybrid_settings(app.path(), true).unwrap(),
        "org.exact.play:::Probe: A & B"
    );
}

#[test]
fn seeded_direct_apk_versions_follow_manifest_and_ci_precedence() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    let mut config = serde_json::json!({"app":{"id":"org.exact.probe","name":"Probe"}});
    let read = |value: &serde_json::Value, version: Option<&str>, build: Option<&str>| {
        std::fs::write(app.join("app.json"), value.to_string()).unwrap();
        HybridVerifyOptions {
            version_override: version.map(str::to_owned),
            build_number_override: build.map(str::to_owned),
            ..Default::default()
        }
        .apk_version(&Manifest::read(app)?)
        .map(|selected| selected.map(|v| (v.code, v.name)))
    };
    assert_eq!(read(&config, None, None).unwrap(), None);
    config["app"]["buildNumber"] = "5".into();
    assert_eq!(read(&config, None, None).unwrap(), Some((5, String::new())));
    config["app"]["version"] = "1.2".into();
    config["host"]["android"]["buildNumber"] = "23".into();
    assert_eq!(
        read(&config, Some("2"), None).unwrap(),
        Some((23, "2".into()))
    );
    assert_eq!(
        read(&config, None, Some("2100000000")).unwrap(),
        Some((2_100_000_000, "1.2".into()))
    );
    for bad in ["", "1a", "1..2", "1.2.3.4"] {
        assert!(read(&config, Some(bad), None).is_err());
    }
    for bad in ["", "0", "-3", "+1", "07", "1.2", "2100000001", "4294967297"] {
        assert!(read(&config, None, Some(bad)).is_err());
    }
    config["host"]["android"]["buildNumber"] = 12.into();
    assert!(read(&config, None, None).is_err());
    config.as_object_mut().unwrap().remove("host");
    config["app"].as_object_mut().unwrap().remove("buildNumber");
    assert_eq!(read(&config, None, None).unwrap(), Some((1, "1.2".into())));
}
