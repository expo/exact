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
