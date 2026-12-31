use super::mobile::{common::Fixture, Pair};
use exact_op::Verdict;
const STATE: &[u8] = br#"{"collections":{},"byte_store":{"min_reader_version":1,"written_version":1},"game_save":null}"#;

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

#[allow(dead_code)]
#[path = "../../../plan/observe/tests/support/cases.rs"]
mod persisted;

fn signed_pair(target: &str, asset: &str, old: &[u8], new: &[u8]) -> Vec<(String, Vec<u8>)> {
    signed_plans(target, &[(asset, old)], &[(asset, new)])
}

fn signed_plans(
    target: &str,
    old: &[(&str, &[u8])],
    new: &[(&str, &[u8])],
) -> Vec<(String, Vec<u8>)> {
    let mut f = Fixture::new();
    f.envelope.target = target.into();
    f.envelope.runtime_abi = 1;
    f.envelope.plan_format = exact_plan::FORMAT_VERSION;
    f.envelope.grants.clear();
    f.envelope.linked_capabilities.clear();
    if let Some(host) = exact_delivery::FEATURE_HOSTS
        .iter()
        .find(|h| h.target == target)
    {
        f.envelope.linked_capabilities.insert(host.name.into());
    }
    let mut boot = super::mobile::linux_bootstrap(&mut f);
    boot["target"] = target.into();
    boot["linked_capabilities"] = serde_json::json!(f.envelope.linked_capabilities);
    let mut files = vec![("delivery.json".into(), boot.to_string().into_bytes())];
    let at = now();
    for (dir, seq, plan) in [("prior", 1, old), ("next", 2, new)] {
        let mut assets = vec![("evolution.json", STATE)];
        assets.extend_from_slice(plan);
        if target == "macos-arm64" {
            assets.push(("vectors.bin", b""));
        }
        let mut manifest = f.manifest(&assets);
        if let Some(host) = exact_delivery::FEATURE_HOSTS
            .iter()
            .find(|h| h.target == target)
        {
            manifest
                .linked_capabilities
                .extend(host.plan_files(&manifest.assets));
        }
        let signed = f.signed_with(
            seq,
            &manifest,
            |t| {
                t.issued_at = at - 2;
                t.expires_at = at + 600;
            },
            |t| {
                t.issued_at = at - 1;
                t.expires_at = at + 600;
            },
        );
        files.push((format!("{dir}/manifest.json"), signed.manifest.clone()));
        let head = exact_delivery::host::SignedUpdateMetadata {
            root_chain: vec![],
            timestamp: Some(String::from_utf8(signed.timestamp).unwrap()),
            targets: String::from_utf8(signed.targets).unwrap(),
            manifest: String::from_utf8(signed.manifest).unwrap(),
        };
        files.push((
            format!("{dir}/update.json"),
            serde_json::to_vec(&head).unwrap(),
        ));
        for (_, bytes) in assets {
            files.push((
                format!("{dir}/blobs/{}", exact_trust::sha256_hex(bytes)),
                bytes.to_vec(),
            ));
        }
    }
    files
}

#[test]
fn persisted_records_are_checked_before_publication_in_both_directions() {
    for (target, asset) in [
        ("android-arm64", "app.plan"),
        ("ios-arm64", "hello.plan"),
        ("macos-arm64", "plan.bin"),
    ] {
        for (name, old, new, allowed) in persisted::publications() {
            let (old, _) = persisted::plan(&old);
            let (new, _) = persisted::plan(&new);
            let first_default = matches!(target, "ios-arm64" | "macos-arm64")
                && old.declared_defaults().is_empty()
                && !new.declared_defaults().is_empty();
            let allowed = allowed && !first_default;
            let variants = vec![(old.encode(), new.encode())];
            #[cfg(target_os = "macos")]
            let variants = if target == "macos-arm64" {
                [
                    variants,
                    vec![(mac_frame(&old.encode()), mac_frame(&new.encode()))],
                ]
                .concat()
            } else {
                variants
            };
            for (old, new) in variants {
                let files = signed_pair(target, asset, &old, &new);
                let inputs = files
                    .iter()
                    .map(|(p, b)| (p.as_str(), b.as_slice()))
                    .collect::<Vec<_>>();
                let (result, _) = super::run(super::mobile::CHECK, &inputs);
                assert_eq!(
                    result.verdict == Verdict::Pass,
                    allowed,
                    "{target} {asset} {name}: {:?}",
                    result.findings
                );
                if allowed {
                    assert_eq!(result.result["saved_states"], "checked", "{result:?}");
                } else {
                    let text = result
                        .findings
                        .iter()
                        .map(|f| f.message.as_str())
                        .collect::<String>();
                    if first_default {
                        assert!(
                            text.contains("first field default") && text.contains("build"),
                            "{text}"
                        );
                        continue;
                    }
                    assert!(
                        text.contains("cart")
                            && text.contains("default")
                            && text.contains("keep the old field")
                            && text.contains("new state name"),
                        "{target} {name}: {text}"
                    );
                }
            }
        }
    }
}

fn collection(fields: &str) -> Vec<u8> {
    collection_settings(fields, " persist")
}

fn collection_settings(fields: &str, persist: &str) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("app.json"),
        r#"{"app":{"id":"dev.example.shop","name":"Shop"}}"#,
    )
    .unwrap();
    let source = format!("type Item = {{ id: number{fields} }}\ntype Note = {{ id: string }}\ncollection notes: Note key id origin:\n  order (id)\ncomponent App:\n  state cart: Item[5] = []{persist}\n  view:\n    column:\n      text cart.length.toString()\n      list virtualized=true height=384 estimated-item-height=48:\n        for n in notes:\n          row height=48:\n            text n.id\n");
    let entry = dir.path().join("app.contract");
    std::fs::write(&entry, source).unwrap();
    contract::compile_path_collection_mapped(&entry)
        .unwrap()
        .envelope
}

#[test]
fn every_shared_plan_asset_is_compared_by_name() {
    let (plain, _) = persisted::plan(&serde_json::json!({"record":[["id","n"]]}));
    let plain = plain.encode();
    let old = collection("");
    let new = collection(", rating: number");
    for (a, b, allowed) in [(&old, &old, true), (&old, &new, false), (&new, &old, false)] {
        let files = signed_plans(
            "ios-arm64",
            &[("hello.plan", &plain), ("origin.plan", a)],
            &[("hello.plan", &plain), ("origin.plan", b)],
        );
        let inputs = files
            .iter()
            .map(|(p, b)| (p.as_str(), b.as_slice()))
            .collect::<Vec<_>>();
        let (result, _) = super::run(super::mobile::CHECK, &inputs);
        assert_eq!(result.verdict == Verdict::Pass, allowed, "{result:?}");
        if !allowed {
            assert!(
                result
                    .findings
                    .iter()
                    .any(|f| f.message.contains("cart.rating")),
                "{result:?}"
            );
        }
    }
}

#[test]
fn an_origin_update_needs_the_installed_settings_store() {
    let old = collection_settings("", "");
    let new = collection("");
    let files = signed_pair("ios-arm64", "origin.plan", &old, &new);
    let inputs = files
        .iter()
        .map(|(p, b)| (p.as_str(), b.as_slice()))
        .collect::<Vec<_>>();
    let (result, _) = super::run(super::mobile::CHECK, &inputs);
    assert_ne!(result.verdict, Verdict::Pass, "{result:?}");
    assert!(
        result
            .findings
            .iter()
            .any(|f| f.message.contains("ship a new build")),
        "{result:?}"
    );
}

#[test]
fn an_unknown_plan_reports_that_saved_states_were_not_checked() {
    let (valid, _) = persisted::plan(&serde_json::json!({"record":[["id","n"]]}));
    for (old, new) in [
        (b"".as_slice(), valid.encode()),
        (b"older plan".as_slice(), b"newer plan".to_vec()),
    ] {
        let files = signed_pair("android-arm64", "app.plan", old, &new);
        let inputs = files
            .iter()
            .map(|(p, b)| (p.as_str(), b.as_slice()))
            .collect::<Vec<_>>();
        let (result, _) = super::run(super::mobile::CHECK, &inputs);
        assert_eq!(result.verdict, Verdict::Pass, "{result:?}");
        assert_eq!(result.result["saved_states"], "not checked");
        assert!(
            result.text.contains("Saved states not checked"),
            "{result:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn release_set_checks_saved_records_against_published_rollback_candidates() {
    check_set(false);
}

#[cfg(unix)]
#[test]
fn an_unchanged_published_state_does_not_block_an_unrelated_fix() {
    check_set(true);
}

#[cfg(unix)]
fn check_set(existing_conflict: bool) {
    use std::fs;
    let (empty, _) = persisted::plan(&serde_json::json!({"record":[["id","n"]],"persist":false}));
    let (full, _) = persisted::plan(&serde_json::json!({"record":[["id","n"],["rating","n"]]}));
    let (short, _) = persisted::plan(&serde_json::json!({"record":[["id","n"]]}));
    let (empty, full, short) = (empty.encode(), full.encode(), short.encode());
    let mut fixture = Fixture::new();
    fixture.envelope.target = "android-arm64".into();
    fixture.envelope.runtime_abi = 1;
    fixture.envelope.plan_format = exact_plan::FORMAT_VERSION;
    fixture.envelope.grants.clear();
    fixture.envelope.linked_capabilities.clear();
    let mut bootstrap = super::mobile::linux_bootstrap(&mut fixture);
    bootstrap["target"] = "android-arm64".into();
    bootstrap["origin"] = "https://updates.example/live/shop.json".into();
    let bootstrap = serde_json::to_vec(&bootstrap).unwrap();
    let at = now();
    let pair = |seq, plan: &[u8]| {
        Pair::signed(
            &fixture,
            at,
            bootstrap.clone(),
            [
                (1, &[("evolution.json", STATE), ("app.plan", &empty)]),
                (seq, &[("evolution.json", STATE), ("app.plan", plan)]),
            ],
        )
    };
    let first = pair(2, &full);
    let dir = crate::support::Scratch::new(&first.inputs());
    let digest = |name| exact_trust::sha256_hex(&fs::read(dir.0.join(name)).unwrap());
    let fleet = serde_json::json!([{"route":"shop","bootstrap":"delivery.json","recovery":"prior/update.json",
        "bootstrap_sha256":digest("delivery.json"),"recovery_sha256":digest("prior/update.json")}]);
    fs::write(dir.0.join("fleet.json"), fleet.to_string()).unwrap();
    fs::write(dir.0.join("set.json"), r#"{"fleet":"fleet.json","changes":[{"route":"shop","candidate":"next/update.json"}],"exclude":[]}"#).unwrap();
    let run = |extra: &[&str]| {
        let args = [
            vec!["push", "--set", "set.json", "--out", "origin"],
            extra.to_vec(),
        ]
        .concat();
        exact_cli::run(
            &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            &dir.0,
        )
    };
    let checked = run(&["--check"]);
    assert_eq!(checked.verdict, Verdict::Pass, "{checked:?}");
    let receipt = checked.result["comparison"].as_str().unwrap();
    let published = run(&["--publish", "--expect", receipt]);
    assert_eq!(published.verdict, Verdict::Pass, "{published:?}");
    if existing_conflict {
        let past = pair(3, &short);
        let bytes = past
            .inputs()
            .into_iter()
            .find(|(p, _)| *p == "next/update.json")
            .unwrap()
            .1
            .to_vec();
        let head = exact_trust::sha256_hex(&bytes);
        fs::write(dir.0.join("origin/archive").join(&head), &bytes).unwrap();
        for (name, bytes) in past
            .inputs()
            .into_iter()
            .filter(|(p, _)| p.starts_with("next/blobs/"))
        {
            fs::write(
                dir.0
                    .join("origin/blobs")
                    .join(std::path::Path::new(name).file_name().unwrap()),
                bytes,
            )
            .unwrap();
        }
        let current = fs::read_link(dir.0.join("origin/current")).unwrap();
        let generation = current.parent().unwrap();
        let index_path = dir.0.join("origin").join(generation).join("index.json");
        let mut index: serde_json::Value =
            serde_json::from_slice(&fs::read(&index_path).unwrap()).unwrap();
        index["routes"]["shop"]["heads"]
            .as_array_mut()
            .unwrap()
            .push(head.into());
        let bytes = serde_json::to_vec(&index).unwrap();
        fs::write(index_path, &bytes).unwrap();
        let hash = exact_trust::sha256_hex(&bytes);
        fs::create_dir(dir.0.join("origin").join(generation).join(&hash)).unwrap();
        let link = dir.0.join("origin/current");
        fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink(generation.join(hash), link).unwrap();
    }
    let next = pair(if existing_conflict { 4 } else { 3 }, &short);
    for (name, bytes) in next.inputs() {
        let path = dir.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    let refused = run(&["--check"]);
    if existing_conflict {
        assert_eq!(refused.verdict, Verdict::Pass, "{refused:?}");
        return;
    }
    assert_ne!(refused.verdict, Verdict::Pass, "{refused:?}");
    assert!(
        refused
            .findings
            .iter()
            .any(|f| f.message.contains("cart.rating")),
        "{refused:?}"
    );
}

#[cfg(target_os = "macos")]
fn mac_frame(bytes: &[u8]) -> Vec<u8> {
    #[link(name = "compression")]
    unsafe extern "C" {
        fn compression_encode_buffer(
            dst: *mut u8,
            cap: usize,
            src: *const u8,
            len: usize,
            scratch: *mut std::ffi::c_void,
            alg: u32,
        ) -> usize;
    }
    let mut frame = vec![0; bytes.len() + 1024];
    frame[..8].copy_from_slice(b"EXACTZ1\0");
    frame[8..16].copy_from_slice(&(bytes.len() as u64).to_le_bytes());
    // SAFETY: Source and destination are disjoint buffers valid for their stated lengths.
    let count = unsafe {
        compression_encode_buffer(
            frame[16..].as_mut_ptr(),
            frame.len() - 16,
            bytes.as_ptr(),
            bytes.len(),
            std::ptr::null_mut(),
            0x801,
        )
    };
    assert!(count > 0);
    frame.truncate(16 + count);
    frame
}
