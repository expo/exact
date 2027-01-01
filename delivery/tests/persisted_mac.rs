#[allow(dead_code)]
mod common;
use common::*;
use exact_delivery::{prepare::*, *};
use std::fs;

fn setup() -> (Fixture, DeliveryBootstrap) {
    let mut f = Fixture::new();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    f.root.issued_at = now - 60;
    f.root.expires_at = now + 3600;
    f.envelope.target = MAC_TARGET.into();
    f.envelope.linked_capabilities.clear();
    f.envelope.linked_capabilities.insert(MAC_HOST.into());
    let boot=serde_json::from_value(serde_json::json!({
        "domain":f.root.domain,"channel":f.root.channel,"origin":"https://updates.example/app",
        "root_version":1,"root_text":String::from_utf8(f.bootstrap().root_bytes).unwrap(),
        "target":MAC_TARGET,"runtime_abi":f.envelope.runtime_abi,"plan_format":f.envelope.plan_format,"schema_version":1,
        "grants":f.envelope.grants,"linked_capabilities":f.envelope.linked_capabilities
    })).unwrap();
    (f, boot)
}

#[test]
fn a_shipped_mac_plan_must_match_its_bootstrap() {
    let (f, mut boot) = setup();
    let path = f.dir.path().join("delivery.json");
    fs::write(path.with_file_name("plan.bin"), b"shipped").unwrap();
    boot.linked_capabilities
        .insert(format!("{MAC_PLAN}{}", exact_trust::sha256_hex(b"shipped")));
    assert_eq!(mac_embedded_plan(&path, &boot).unwrap(), b"shipped");
    fs::write(path.with_file_name("plan.bin"), b"another build").unwrap();
    assert!(mac_embedded_plan(&path, &boot)
        .unwrap_err()
        .to_string()
        .contains("same shipped Mac build"));
}

fn reads(old: &[u8], new: &[u8], newest: Option<&[u8]>) -> std::result::Result<bool, String> {
    if old == b"required" && new == b"short" && newest != Some(new) {
        return Err("cart.rating cannot be read".into());
    }
    Ok(old != b"unknown")
}

const NEEDS: PlanNeeds = PlanNeeds {
    installed: |_, _, _, _, _| Ok(()),
    persisted: reads,
};

fn signed(f: &Fixture, sequence: u64, manifest: &BundleManifest) -> Vec<u8> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let signed = f.signed_with(
        sequence,
        manifest,
        |t| {
            t.issued_at = now - 2;
            t.expires_at = now + 600;
        },
        |t| {
            t.issued_at = now - 1;
            t.expires_at = now + 600;
        },
    );
    serde_json::to_vec(&host::SignedUpdateMetadata {
        root_chain: vec![],
        timestamp: Some(String::from_utf8(signed.timestamp).unwrap()),
        targets: String::from_utf8(signed.targets).unwrap(),
        manifest: String::from_utf8(signed.manifest).unwrap(),
    })
    .unwrap()
}

#[test]
fn a_mac_publish_compares_only_the_shipped_build_and_newest_release() {
    let (f, boot) = setup();
    let resources = f.dir.path().join("resources");
    let origin = f.dir.path().join("origin");
    fs::create_dir(&resources).unwrap();
    fs::create_dir(&origin).unwrap();
    // Unfinished and unrelated files do not describe a published release.
    fs::create_dir(origin.join("archive")).unwrap();
    fs::write(origin.join("archive/stray"), b"unfinished").unwrap();
    for (seq, plan) in [
        (1, b"required".as_slice()),
        (2, b"bridge".as_slice()),
        (3, b"short".as_slice()),
        (4, b"required".as_slice()),
    ] {
        let assets = [("plan.bin", plan), (VECTORS, b"".as_slice())];
        let mut manifest = f.manifest(&assets);
        manifest
            .linked_capabilities
            .extend(FEATURE_HOSTS[0].plan_files(&manifest.assets));
        for (name, bytes) in assets {
            fs::write(resources.join(name), bytes).unwrap();
        }
        let result = publish_mac(
            &origin,
            &resources,
            &boot,
            b"shipped",
            seq,
            &manifest,
            NEEDS,
            &[],
            || Ok(signed(&f, seq, &manifest)),
        )
        .unwrap();
        assert_eq!(
            result,
            if seq == 1 {
                "shipped build"
            } else {
                "shipped build and newest release"
            }
        );
    }
    assert_eq!(fs::read_dir(origin.join("archive")).unwrap().count(), 1);
    let head = fs::read(origin.join("update.json")).unwrap();
    let manifest = f.manifest(&[("plan.bin", b"short"), (VECTORS, b"")]);
    fs::write(resources.join("plan.bin"), b"short").unwrap();
    let error = publish_mac(
        &origin,
        &resources,
        &boot,
        b"shipped",
        5,
        &manifest,
        NEEDS,
        &[],
        || panic!("must compare before signing"),
    )
    .unwrap_err();
    assert!(error.to_string().contains("cart.rating"));
    assert_eq!(fs::read(origin.join("update.json")).unwrap(), head);
}

#[test]
fn a_mac_receipt_names_the_releases_it_compares() {
    let (f, boot) = setup();
    let origin = f.dir.path().join("origin");
    fs::create_dir_all(origin.join("blobs")).unwrap();
    let candidate = f.manifest(&[("plan.bin", b"short"), (VECTORS, b"")]);
    let head = |bytes: &[u8], runnable: bool| {
        let mut manifest = f.manifest(&[("plan.bin", bytes), (VECTORS, b"")]);
        manifest
            .linked_capabilities
            .extend(FEATURE_HOSTS[0].plan_files(&manifest.assets));
        if !runnable {
            manifest
                .linked_capabilities
                .insert("host.macos.v1.kind.absent".into());
        }
        fs::write(
            origin.join("blobs").join(exact_trust::sha256_hex(bytes)),
            bytes,
        )
        .unwrap();
        fs::write(origin.join("update.json"), signed(&f, 7, &manifest)).unwrap();
    };
    head(b"unknown", true);
    let check = || mac_saved_states(&origin, &boot, b"required", (&candidate, b"short"), NEEDS);
    assert!(check().unwrap_err().to_string().contains("cart.rating"));
    let check = || mac_saved_states(&origin, &boot, b"shipped", (&candidate, b"short"), NEEDS);
    assert_eq!(
        check().unwrap().0,
        "shipped build; newest release not compared (plan cannot be read)"
    );
    head(b"required", false);
    assert_eq!(
        check().unwrap().0,
        "shipped build; newest release not compared (installed binary cannot run it)"
    );
    head(b"short", true);
    assert_eq!(
        mac_saved_states(&origin, &boot, b"required", (&candidate, b"short"), NEEDS)
            .unwrap()
            .0,
        "shipped build and newest release"
    );
}

#[test]
fn a_mac_build_whose_root_ran_out_takes_releases_under_a_renewed_root() {
    let (mut f, _) = setup();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    f.root.issued_at = now - 200;
    f.root.expires_at = now - 100;
    let root = |f: &Fixture| String::from_utf8(f.bootstrap().root_bytes).unwrap();
    let shipped = root(&f);
    f.root.version = 2;
    f.root.issued_at = now - 50;
    f.root.expires_at = now + 3600;
    let renewed = root(&f);

    let resources = f.dir.path().join("resources");
    let origin = f.dir.path().join("origin");
    fs::create_dir(&resources).unwrap();
    fs::create_dir(&origin).unwrap();
    let assets = [("plan.bin", b"short".as_slice()), (VECTORS, b"".as_slice())];
    let mut manifest = f.manifest(&assets);
    let plan = FEATURE_HOSTS[0].plan_files(&manifest.assets);
    manifest.linked_capabilities.extend(plan);
    for (name, bytes) in assets {
        fs::write(resources.join(name), bytes).unwrap();
    }
    let boot = |version: u64, root: &str| {
        serde_json::to_vec(&serde_json::json!({
            "domain":f.root.domain,"channel":f.root.channel,"origin":"https://updates.example/app",
            "root_version":version,"root_text":root,"target":MAC_TARGET,
            "runtime_abi":f.envelope.runtime_abi,"plan_format":f.envelope.plan_format,
            "schema_version":1,"grants":f.envelope.grants,
            "linked_capabilities":manifest.linked_capabilities
        }))
        .unwrap()
    };
    let path = f.dir.path().join("delivery.json");
    fs::write(&path, boot(1, &shipped)).unwrap();
    let installed = mac_build(&path).unwrap();
    // The source of the app has the renewed root.
    fs::write(resources.join("delivery.json"), boot(2, &renewed)).unwrap();
    let listed = serde_json::to_vec(&manifest.assets).unwrap();
    fs::write(resources.join("delivery-assets.json"), listed).unwrap();
    let built = mac_manifest(&installed, &resources).unwrap();
    assert_eq!(built.assets, manifest.assets);
    // Another root 1 is not a renewal.
    let mut other = Fixture::new();
    other.root.issued_at += 1;
    fs::write(resources.join("delivery.json"), boot(1, &root(&other))).unwrap();
    let error = mac_manifest(&installed, &resources).unwrap_err();
    assert!(error.to_string().contains("same delivery.json"), "{error}");

    // A source with an earlier root than the shipped build is not a renewal either.
    fs::write(&path, boot(2, &renewed)).unwrap();
    fs::write(resources.join("delivery.json"), boot(1, &shipped)).unwrap();
    let error = mac_manifest(&mac_build(&path).unwrap(), &resources).unwrap_err();
    assert!(error.to_string().contains("same delivery.json"), "{error}");

    let signatures = std::cell::Cell::new(0);
    let publish = |sequence: u64, chain: &[&String]| {
        let bytes = signed(&f, sequence, &manifest);
        let mut update: host::SignedUpdateMetadata = serde_json::from_slice(&bytes).unwrap();
        update.root_chain = chain.iter().map(|root| (*root).clone()).collect();
        publish_mac(
            &origin,
            &resources,
            &installed,
            b"shipped",
            sequence,
            &manifest,
            NEEDS,
            &update.root_chain,
            || {
                signatures.set(signatures.get() + 1);
                Ok(serde_json::to_vec(&update).unwrap())
            },
        )
    };
    publish(1, &[&renewed]).unwrap();
    assert_eq!(
        publish(2, &[&renewed]).unwrap(),
        "shipped build and newest release"
    );
    let error = publish(3, &[]).unwrap_err();
    assert!(error.to_string().contains("newest roots.json"), "{error}");
    assert_eq!(signatures.get(), 2, "a refusal must not use up a sequence");
}

#[test]
fn a_new_mac_build_follows_a_release_under_an_earlier_root() {
    let (f, shipped) = setup();
    let origin = f.dir.path().join("origin");
    fs::create_dir_all(origin.join("blobs")).unwrap();
    fs::write(
        origin
            .join("blobs")
            .join(exact_trust::sha256_hex(b"required")),
        b"required",
    )
    .unwrap();
    let mut prior = f.manifest(&[("plan.bin", b"required"), (VECTORS, b"")]);
    prior
        .linked_capabilities
        .extend(FEATURE_HOSTS[0].plan_files(&prior.assets));
    let candidate = f.manifest(&[("plan.bin", b"short"), (VECTORS, b"")]);

    let renewed = |version: u64, new_targets: bool| {
        let mut root = f.root.clone();
        root.version = version;
        if new_targets {
            let public_key = [9; 32];
            root.targets.keys = vec![exact_trust::PublicKeyEntry {
                key_id: exact_trust::key_id(&public_key),
                public_key,
            }];
        }
        String::from_utf8(f.sign(&exact_trust::serialize_root(&root))).unwrap()
    };
    for (chain, version, new_targets) in [
        (vec![], 2, true),
        (vec![renewed(2, false)], 3, false),
        (vec![renewed(2, false)], 3, true),
    ] {
        let mut update: host::SignedUpdateMetadata =
            serde_json::from_slice(&signed(&f, 7, &prior)).unwrap();
        update.root_chain = chain;
        let head = origin.join("update.json");
        fs::write(&head, serde_json::to_vec(&update).unwrap()).unwrap();
        let mut boot = shipped.clone();
        boot.root_version = version;
        boot.root_text = renewed(version, new_targets);
        let check = |candidate: (&BundleManifest, &[u8])| {
            mac_saved_states(&origin, &boot, b"shipped", candidate, NEEDS)
        };
        let (compared, sequence) = check((&prior, b"required")).unwrap();
        assert_eq!(compared, "shipped build and newest release");
        assert_eq!(sequence, Some(7));

        // The files of that release still have to be the ones it names.
        let text = update.manifest.replace("\"schema\"", " \"schema\"");
        assert_ne!(text, update.manifest);
        update.manifest = text;
        fs::write(&head, serde_json::to_vec(&update).unwrap()).unwrap();
        assert!(check((&candidate, b"short")).is_err());
    }
}
