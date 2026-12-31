use super::*;

#[test]
fn ios_against_checks_the_source_with_the_pinned_release_links() {
    let (_, bootstrap) = ios_fixture();
    let source = r#"component App:
  state count = 1
  view:
    column padding-top=24:
      text (count == 1 ? "Today" : "Away")
"#;
    let plan = contract::compile(source).unwrap().encode();
    let record = serde_json::to_vec(&release_record(&plan, &bootstrap, true)).unwrap();
    let pin = encode_hex(blob(&record).sha256);
    let candidate = source.replace("count == 1", "count > 0 && count < 3");
    let check = |value: &str, pin: &str, option: &str, boot: &[u8]| {
        let changed = candidate.replace("padding-top=24", value);
        super::super::run(
            &format!("exact push ios --against {pin}:App.app/App --check {option}"),
            &[
                ("app.contract", changed.as_bytes()),
                ("App.app/App", b"release"),
                ("App.app/delivery.json", boot),
                ("linked-expressions.json", &record),
            ],
        )
        .0
    };
    let inset = r#"padding-top="env(safe-area-inset-top)""#;
    let out = check(inset, &pin, "", &bootstrap);
    assert_eq!(out.verdict, Verdict::Pass, "{:?}", out.findings);
    assert_eq!(out.result["ios_styles"]["status"], "partial");
    assert_eq!(out.result["ios_expressions"]["missing_uses"], 0);
    let out = check(r#"padding-top="calc(33.333% + 8px)""#, &pin, "", &bootstrap);
    assert_eq!(out.result["ios_styles"]["status"], "refused", "{out:?}");
    let why = &out.findings[0].message;
    assert!(
        why.contains("element") && why.contains("padding-top at offset"),
        "{why}"
    );
    let out = check(r#"margin-top="-21474836.48%""#, &pin, "", &bootstrap);
    assert_eq!(out.result["ios_admission"]["status"], "refused", "{out:?}");
    assert!(out.findings[0].message.contains("margin-top"));
    let out = check(inset, "wrong", "", &bootstrap);
    assert_eq!(out.result["ios_styles"]["status"], "not checked");
    assert!(out.findings[0].message.contains("digest mismatch"));
    let out = check(inset, &pin, "", b"changed");
    assert_eq!(out.result["ios_styles"]["status"], "not checked");
    assert!(out.findings[0]
        .message
        .contains("Bootstrap digest mismatch"));
    assert_ne!(
        check(inset, &pin, "--publish", &bootstrap).verdict,
        Verdict::Pass
    );
}

#[test]
fn ios_against_names_each_unlinked_element() {
    let (_, bootstrap) = ios_fixture();
    let source =
        "component App:\n  view:\n    column padding-top=24:\n      text \"Hi\" padding-top=24\n";
    let changed = source.replace("padding-top=24", r#"padding-top="calc(33.333% + 8px)""#);
    let out = source_check(source, &changed, &bootstrap);
    let why = &out.findings[0].message;
    assert!(
        why.contains("element 0, padding-top") && why.contains("element 1, padding-top"),
        "{why}"
    );
    assert_eq!(why.matches("padding-top at offset").count(), 2, "{why}");
    assert_eq!(out.result["ios_styles"]["missing_bindings"], 2);
}

fn source_check(source: &str, changed: &str, bootstrap: &[u8]) -> exact_op::Envelope {
    let plan = contract::compile(source).unwrap().encode();
    let record = serde_json::to_vec(&release_record(&plan, bootstrap, true)).unwrap();
    let pin = encode_hex(blob(&record).sha256);
    super::super::run(
        &format!("exact push ios --against {pin}:App.app/App --check"),
        &[
            ("app.contract", changed.as_bytes()),
            ("App.app/App", b"release"),
            ("App.app/delivery.json", bootstrap),
            ("linked-expressions.json", &record),
        ],
    )
    .0
}

#[test]
fn ios_against_checks_the_installed_capabilities() {
    let (_, bootstrap) = ios_fixture();
    let mut boot: serde_json::Value = serde_json::from_slice(&bootstrap).unwrap();
    let source = r#"type Counts = { late: number }
component App:
  resource frames = exactFrames() as shape Counts
  view:
    text `${frames.late}`
"#;
    let mut check = |names| {
        boot["linked_capabilities"] = names;
        source_check(source, source, &serde_json::to_vec(&boot).unwrap())
    };
    let out = check(serde_json::json!(["host.ios.v1.frame_counts"]));
    assert_eq!(out.verdict, Verdict::Pass, "{out:?}");
    let out = check(serde_json::json!(["host.ios.v1.screen_turn"]));
    assert_ne!(out.verdict, Verdict::Pass, "{out:?}");
    assert!(out.findings[0].message.contains("host.ios.v1.frame_counts"));
}
