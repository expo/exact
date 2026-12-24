use crate::delivery::{inputs, stage_delivery, JAVA};
use crate::delivery_fixture::{app_with, key, now, signed_root, DAY};
use crate::Product;

#[test]
fn apps_without_delivery_json_keep_their_inputs() {
    let workspace = crate::workspace().unwrap();
    let app = tempfile::tempdir().unwrap();
    assert_eq!(
        inputs(&workspace, Product::Hello, app.path()).unwrap(),
        None
    );
    assert_eq!(
        inputs(&workspace, Product::Hello, &workspace.join("apps/hello")).unwrap(),
        None,
        "Hello carries no delivery.json, so its APK inputs are unchanged"
    );
}

#[test]
fn delivery_json_selects_the_java_source_and_the_asset() {
    let workspace = crate::workspace().unwrap();
    let app = app_with(&signed_root(&key(), now() - DAY));
    let opted = inputs(&workspace, Product::Hello, app.path())
        .unwrap()
        .unwrap();
    assert_eq!(opted.java, workspace.join(JAVA));
    assert!(opted.java.is_file());
    let stored: exact_delivery::DeliveryBootstrap =
        serde_json::from_slice(&opted.bootstrap).unwrap();
    assert_eq!(stored.origin, "https://updates.example/app");
    assert_eq!(
        inputs(&workspace, Product::Reference, app.path()).unwrap(),
        None
    );
}

#[test]
fn opted_in_hello_is_measured_against_its_own_row() {
    let ledger = crate::ledger::Ledger::read(include_str!("../../ledger.toml")).unwrap();
    let hello = ledger.row(Product::Hello);
    let plain = hello.ceiling;
    let opted = ledger.hello_delivery.ceiling;
    assert_eq!(plain.plan, 4096, "plain Hello keeps its plan ceiling");
    // A bootstrap of a few KiB fits beside the plan, and the verifier and its entries fit
    // beside the library.
    assert!(opted.plan >= plain.plan + 8192, "{opted:?}");
    assert!(opted.library > plain.library && opted.dex > plain.dex && opted.apk > plain.apk);
    let bootstrap = vec![b' '; 5 * 1024];
    let measured = crate::Sizes {
        plan: hello.measured.plan + bootstrap.len() as u64,
        ..hello.measured
    };
    assert!(
        measured.check(plain).is_err(),
        "plain row refuses a 5 KiB bootstrap"
    );
    measured.check(opted).unwrap();
    assert!(ledger.hello_delivery.measured.check(plain).is_err());
}

#[test]
fn seeded_forged_or_expired_delivery_json_is_refused() {
    let workspace = crate::workspace().unwrap();
    let root = signed_root(&key(), now() - DAY);
    let signature = root.trim_end().rfind(' ').unwrap() + 1;
    let flipped = if &root[signature..=signature] == "0" {
        "1"
    } else {
        "0"
    };
    let forged = format!("{}{flipped}{}", &root[..signature], &root[signature + 1..]);
    let expired = signed_root(&key(), now() - 200 * DAY);
    for (root, reason) in [(forged, "InsufficientSignatures"), (expired, "RootExpired")] {
        let app = app_with(&root);
        let error = inputs(&workspace, Product::Hello, app.path()).unwrap_err();
        assert!(
            error.contains("invalid") && error.contains(reason),
            "expected {reason}, got {error}"
        );
        println!("seed refused: {error}");
    }
}

const PLAIN: [&str; 4] = ["cleartext=0", "open-url=0", "world=", "launch-requests="];

#[test]
fn a_hybrid_apk_gets_the_bootstrap_and_the_digests_of_its_plan_files() {
    let app = app_with(&signed_root(&key(), now() - DAY));
    let assets = tempfile::tempdir().unwrap();
    std::fs::write(assets.path().join("app.plan"), b"plan").unwrap();
    std::fs::write(assets.path().join("app.ibc"), b"code").unwrap();
    std::fs::write(assets.path().join("other.bin"), b"other").unwrap();
    stage_delivery(app.path(), assets.path(), &PLAIN).unwrap();
    let read = |name: &str| std::fs::read(assets.path().join(name)).unwrap();
    exact_delivery::DeliveryBootstrap::parse_for_launch(&read("delivery.json")).unwrap();
    let embedded: std::collections::BTreeMap<String, exact_delivery::Blob> =
        serde_json::from_slice(&read("delivery-assets.json")).unwrap();
    assert_eq!(
        embedded.keys().collect::<Vec<_>>(),
        ["app.ibc", "app.plan"]
    );
    let digest = ring::digest::digest(&ring::digest::SHA256, b"plan");
    assert_eq!(embedded["app.plan"].sha256, digest.as_ref());
    assert_eq!(embedded["app.plan"].bytes, 4);
}

#[test]
fn a_hybrid_build_refuses_by_name_what_an_update_cannot_serve() {
    let app = app_with(&signed_root(&key(), now() - DAY));
    let assets = tempfile::tempdir().unwrap();
    for (index, fact, reason) in [
        (1, "open-url=1", "openURL"),
        (2, "world=orbit", "a world"),
        (3, "launch-requests=launch.exls", "requests that start at launch"),
    ] {
        let mut facts = PLAIN;
        facts[index] = fact;
        let error = stage_delivery(app.path(), assets.path(), &facts).unwrap_err();
        assert!(error.contains(reason), "{error}");
        assert_eq!(std::fs::read_dir(assets.path()).unwrap().count(), 0);
    }
    let error = stage_delivery(app.path(), assets.path(), &PLAIN[..2]).unwrap_err();
    assert!(error.contains("world="), "{error}");
}

#[test]
fn a_local_origin_needs_a_build_that_allows_cleartext() {
    let app = app_with(&signed_root(&key(), now() - DAY));
    let path = app.path().join("delivery.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let local = text.replace("https://updates.example", "http://127.0.0.1:8787");
    std::fs::write(&path, local).unwrap();
    let assets = tempfile::tempdir().unwrap();
    let error = stage_delivery(app.path(), assets.path(), &PLAIN).unwrap_err();
    assert!(error.contains("--allow-cleartext"), "{error}");
    let mut facts = PLAIN;
    facts[0] = "cleartext=1";
    stage_delivery(app.path(), assets.path(), &facts).unwrap();
}
