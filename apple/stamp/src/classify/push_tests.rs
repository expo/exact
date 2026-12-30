use super::*;

#[test]
fn remote_notification_links_the_app_with_or_without_a_swift_provider() {
    let dir = tempfile::tempdir().unwrap();
    let app_dir = dir.path();
    let sdk = SdkTarget::Simulator;
    let pack = HostPackManifest::default_for(sdk);
    let req = ClassifyRequest {
        app_dir,
        sdk,
        overrides: Default::default(),
        host_target: Target::MacArm64,
        host_env: HostEnvironment {
            has_xcode: true,
            ..Default::default()
        },
        development_host: Some(DevelopmentHost {
            manifest: &pack,
            part_pin: None,
        }),
        keeps_secrets: false,
    };
    let mut doc = serde_json::json!({"app":{"id":"org.example.sync","name":"Sync"},"grants":["notifications.push"]});
    let source = app_dir.join("app.contract");
    fs::write(&source, "component App:\n  view:\n    text \"Sync\"\n").unwrap();
    let write =
        |doc: &serde_json::Value| fs::write(app_dir.join("app.json"), doc.to_string()).unwrap();
    write(&doc);
    let plain = classify_and_compile(&req).unwrap();
    assert!(plain.plist.background_modes.is_empty());
    let mut builder = exact_plan::builder::PlanBuilder::from_plan(plain.plan);
    let body = builder.code(exact_plan::asm::Asm::new());
    let action = builder.action("receive", &[], &[], body);
    builder.module_event(
        ("", local::NOTIFICATIONS),
        "pushmessage",
        action,
        "wake",
        1,
        25000,
    );
    doc["host"]["ios"]["backgroundModes"] = serde_json::json!(["remote-notification"]);
    write(&doc);
    let event = classify_compiled(
        &req,
        contract::Manifest::read(app_dir).unwrap(),
        PortCompiled::Ordinary(builder.plan().clone(), plain.map),
        vec![],
    )
    .unwrap();
    assert_eq!(event.plist.background_modes, ["remote-notification"]);
    assert!(event
        .classification
        .entitlements
        .contains("aps-environment"));
    assert!(event
        .classification
        .native_reasons
        .iter()
        .any(|r| r.kind == "push_unsupported"));
    assert!(!event.classification.module_link && !event.classification.stampable);

    doc["host"]["ios"]["backgroundModes"] =
        serde_json::json!(["remote-notification", "remote-notification"]);
    write(&doc);
    let manifest = contract::Manifest::read(app_dir).unwrap();
    let generic = PlistOptions::minimal("org.example.sync", "Sync")
        .with_manifest(&manifest)
        .unwrap();
    assert!(generic.background_modes.is_empty());
    let own = classify_and_compile(&req).unwrap();
    assert_eq!(own.plist.background_modes, ["remote-notification"]);
    assert!(own.classification.entitlements.contains("aps-environment"));
    let module = app_dir.join("modules/meter");
    fs::create_dir_all(module.join("apple")).unwrap();
    fs::write(
        module.join("module.contract"),
        "module:\n  async read() -> string\n",
    )
    .unwrap();
    fs::write(module.join("apple/Meter.swift"), "").unwrap();
    fs::write(
        &source,
        r#"use read from "local/meter"
component App:
  mutation answer as shape string
  action start:
    send answer = read()
  view:
    button "Read" press=start
"#,
    )
    .unwrap();
    doc["packages"] = serde_json::json!(["local/meter"]);
    write(&doc);
    let linked = classify(&req).unwrap();
    assert!(linked.entitlements.contains("aps-environment"));
    for plan in [linked, own.classification] {
        assert!(
            !plan.stampable && plan.module_link,
            "{:?}",
            plan.native_reasons
        );
    }
    doc["host"]["ios"]["backgroundModes"] = serde_json::json!(["remote-notification", "fetch"]);
    write(&doc);
    assert!(!classify(&req).unwrap().module_link);
    doc["host"]["ios"]["backgroundModes"] = serde_json::json!(["remote-notification"]);
    doc["grants"] = serde_json::json!([]);
    write(&doc);
    let denied = classify_and_compile(&req).unwrap();
    assert!(!denied.classification.module_link);
    assert!(denied.plist.background_modes.is_empty());
}
