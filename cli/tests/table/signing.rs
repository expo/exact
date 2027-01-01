use super::*;
use sha2::{Digest, Sha256};

pub fn offline_signing() -> [String; 3] {
    let config = br#"{"domain":"example.app","channel":"stable","origin":"https://example.org","target":"ios-arm64","runtime_abi":1,"plan_format":7,"schema_version":1}"#;
    let manifest = br#"{"target":"ios-arm64","runtime_abi":1,"plan_format":7,"grants":[],"linked_capabilities":[],"schema":{"min_read":1,"max_read":1,"writes":1},"assets":{}}"#;
    let dir = Scratch::new(&[("config.json", config), ("next/manifest.json", manifest)]);
    let invoke = |line: &str| {
        let args = line
            .split_whitespace()
            .map(String::from)
            .collect::<Vec<_>>();
        let out = exact_cli::run(&args, &dir.0);
        assert_eq!(out.verdict, Verdict::Pass, "{:?}", out.findings);
        let verb = out.verb.clone().unwrap();
        let op = exact_cli::operation(&verb).unwrap();
        for (schema, value) in [
            (exact_cli::schema::input(op), out.receipt.input.clone()),
            (
                exact_cli::schema::output(op),
                serde_json::to_value(&out).unwrap(),
            ),
        ] {
            let errors = validate(&schema, &value);
            assert!(errors.is_empty(), "{errors:?}");
        }
        verb
    };
    let keys = invoke("keys config.json --out private");
    let root = dir.0.join("private/root.pk8");
    std::fs::remove_file(root).unwrap();
    let digest = format!("{:x}", Sha256::digest(manifest));
    let command = format!("sign next/manifest.json --keys private/release --bootstrap private/delivery.json --sha256 {digest} --sequence 1 --commit release-1");
    let sign = invoke(&command);
    let update = dir.0.join("next/update.json");
    let bytes = std::fs::read(&update).unwrap();
    let signed: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(signed["manifest"], std::str::from_utf8(manifest).unwrap());
    std::fs::remove_file(update).unwrap();
    let replay = exact_cli::run(
        &command
            .split_whitespace()
            .map(String::from)
            .collect::<Vec<_>>(),
        &dir.0,
    );
    assert_eq!(replay.findings[0].id, "sign.refused");
    assert!(!dir.0.join("next/update.json").exists());
    invoke("keys config.json --out static --signed-head");
    assert!(!dir.0.join("static/release/timestamp.pk8").exists());
    invoke(&command.replace("private/", "static/"));
    let bytes = std::fs::read(dir.0.join("next/update.json")).unwrap();
    let update: exact_delivery::host::SignedUpdateMetadata =
        serde_json::from_slice(&bytes).unwrap();
    assert!(update.timestamp.is_none());
    let (_, head) = exact_trust::parse_targets(update.targets.as_bytes()).unwrap();
    assert_eq!(
        head.expires_at - head.issued_at,
        exact_trust::DEFAULT_SIGNED_HEAD_MAX_AGE
    );
    let mut host = exact_delivery::host::HostSession::launch_bootstrap_assets_json(
        &std::fs::read(dir.0.join("static/delivery.json")).unwrap(),
        dir.0.join("store"),
        dir.0.clone(),
        b"{}",
        exact_delivery::PriorTermination::Unknown,
    )
    .unwrap();
    assert_eq!(
        host.stage_metadata_json(&bytes, head.issued_at + 2 * 86_400)
            .unwrap()
            .0
            .sequence,
        1
    );
    assert!(host.stage_metadata_json(&bytes, head.expires_at).is_err());
    let renew = invoke("keys renew static/delivery.json --keys static --new-root-key");
    [keys, renew, sign]
}

#[test]
fn a_release_after_two_renewals_passes_push_and_reaches_the_first_install() {
    use exact_delivery::encode_hex;
    let config = br#"{"domain":"example.app","channel":"stable","origin":"http://127.0.0.1:8123/update.json","target":"android-arm64","runtime_abi":1,"plan_format":7,"schema_version":1}"#;
    let state = br#"{"collections":{},"byte_store":{"min_reader_version":1,"written_version":1},"game_save":null}"#;
    let blob = mobile::common::blob(state);
    let manifest = serde_json::json!({
        "target": "android-arm64", "runtime_abi": 1, "plan_format": 7, "grants": [],
        "linked_capabilities": [], "schema": {"min_read": 1, "max_read": 1, "writes": 1},
        "assets": {"evolution.json": blob}
    })
    .to_string();
    let hash = encode_hex(blob.sha256);
    let (prior, next) = (format!("prior/blobs/{hash}"), format!("next/blobs/{hash}"));
    let dir = Scratch::new(&[
        ("config.json", config),
        ("prior/manifest.json", manifest.as_bytes()),
        ("next/manifest.json", manifest.as_bytes()),
        (&prior, state),
        (&next, state),
    ]);
    let run = |line: &str| {
        let args: Vec<_> = line.split_whitespace().map(String::from).collect();
        exact_cli::run(&args, &dir.0)
    };
    let pass = |line: &str| {
        let out = run(line);
        assert_eq!(out.verdict, Verdict::Pass, "{line}: {:?}", out.findings);
        assert!(out.findings.is_empty(), "{line}: {:?}", out.findings);
        out
    };
    let digest = format!("{:x}", Sha256::digest(&manifest));
    let sign = |folder: &str, seq: u32| {
        format!("sign {folder}/manifest.json --keys private/release --bootstrap shipped.json --sha256 {digest} --sequence {seq} --commit r{seq}")
    };
    pass("keys config.json --out private");
    std::fs::copy(
        dir.0.join("private/delivery.json"),
        dir.0.join("shipped.json"),
    )
    .unwrap();
    pass(&sign("prior", 1));
    pass("keys renew shipped.json --keys private --new-root-key");
    let renewed =
        pass("keys renew private/delivery.json --keys private --new-release-keys --signed-head");
    assert_eq!(renewed.result["root_version"], 3);
    assert_eq!(
        renewed.result["release_files"],
        serde_json::json!([
            "private/release/roots.json",
            "private/release/targets.3.pk8"
        ])
    );
    pass(&sign("next", 2));
    let pair = "--bootstrap shipped.json --recovery prior/update.json --candidate next";
    let check = pass(&format!("push --check {pair}/manifest.json"));
    let expect = check.result["comparison"].as_str().unwrap();
    pass(&format!(
        "push --stage {pair}/update.json --expect {expect} --out stage"
    ));

    let update = std::fs::read(dir.0.join("stage/candidate.json")).unwrap();
    let signed: exact_delivery::host::SignedUpdateMetadata =
        serde_json::from_slice(&update).unwrap();
    assert_eq!(signed.root_chain.len(), 2);
    let (_, head) = exact_trust::parse_targets(signed.targets.as_bytes()).unwrap();
    let mut host = exact_delivery::host::HostSession::launch_bootstrap_assets_json(
        &std::fs::read(dir.0.join("shipped.json")).unwrap(),
        dir.0.join("store"),
        dir.0.clone(),
        b"{}",
        exact_delivery::PriorTermination::Unknown,
    )
    .unwrap();
    let day = head.issued_at + 2 * 86_400;
    assert_eq!(
        host.stage_metadata_json(&update, day).unwrap().0.sequence,
        2
    );

    // Without the renewal's record the release would strand this install.
    std::fs::remove_file(dir.0.join("next/update.json")).unwrap();
    let mut roots: Vec<String> =
        serde_json::from_slice(&std::fs::read(dir.0.join("private/roots.json")).unwrap()).unwrap();
    roots.remove(1);
    let record = dir.0.join("private/release/roots.json");
    std::fs::write(record, serde_json::to_vec(&roots).unwrap()).unwrap();
    let refused = run(&sign("next", 3));
    assert_eq!(refused.findings[0].id, "sign.refused");
    assert!(refused.findings[0]
        .message
        .contains("root 3 does not follow root 1"));
}

#[test]
fn a_check_names_a_root_with_less_than_30_days_left() {
    let pair = mobile::Pair::valid();
    let (out, _) = run(mobile::CHECK, &pair.inputs());
    assert_eq!(out.verdict, Verdict::Pass, "{:?}", out.findings);
    let [warning] = &out.findings[..] else {
        panic!("{:?}", out.findings)
    };
    assert_eq!(warning.severity, exact_diag::Severity::Warning);
    assert!(
        warning
            .message
            .contains("Root 1 runs out in less than a day")
            && warning.message.contains("exact keys renew"),
        "{}",
        warning.message
    );
}

#[test]
fn a_release_signed_before_a_renewal_still_warns() {
    let pair = mobile::Pair::valid();
    let mut files = pair.inputs();
    let shipped = files[0].1;
    assert_eq!(files[0].0, "delivery.json");
    let mut source: serde_json::Value = serde_json::from_slice(shipped).unwrap();
    let text = source["root_text"].as_str().unwrap();
    let (_, mut root) = exact_trust::parse_root(text.as_bytes()).unwrap();
    root.version = 2;
    root.expires_at = root.issued_at + 80 * 86_400;
    let renewed = mobile::common::Fixture::new().sign(&exact_trust::serialize_root(&root));
    source["root_version"] = 2.into();
    source["root_text"] = String::from_utf8(renewed).unwrap().into();
    let source = source.to_string();
    files[0].1 = source.as_bytes();
    files.push(("shipped.json", shipped));
    let against = |line: &str| line.replace("delivery.json", "shipped.json");

    // The release is not signed yet, and will be under root 2.
    let (check, _) = run(&against(mobile::CHECK), &files);
    assert_eq!(check.verdict, Verdict::Pass, "{:?}", check.findings);
    assert!(check.findings.is_empty(), "{:?}", check.findings);

    let expect = check.result["comparison"].as_str().unwrap();
    let stage = format!("{} --expect {expect}", against(mobile::STAGE));
    let (stage, _) = run(&stage, &files);
    assert_eq!(stage.verdict, Verdict::Pass, "{:?}", stage.findings);
    let [warning] = &stage.findings[..] else {
        panic!("{:?}", stage.findings)
    };
    assert!(
        warning.message.contains("signed under root 1")
            && warning.message.contains("delivery.json has root 2"),
        "{}",
        warning.message
    );
}

#[test]
fn a_refused_renewal_names_a_help_command_that_runs_as_typed() {
    let (refused, _) = run("exact keys renew delivery.json --keys private", &[]);
    let help = "exact keys renew --help";
    let fix = serde_json::to_string(&refused.findings[0]).unwrap();
    assert!(
        fix.contains(r#"["exact","keys","renew","--help"]"#),
        "{fix}"
    );
    assert_eq!(run(help, &[]).0.verdict, Verdict::Pass);
}
