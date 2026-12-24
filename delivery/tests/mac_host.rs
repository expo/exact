//! A Mac or Android build lists the host features it linked, and an update must carry a list
//! within the installed one (LLP 1172.014 E2). The signer also checks the plan the list names.

#[allow(dead_code)]
mod common;

use common::*;
use exact_delivery::*;

const PLAN: &[u8] = b"candidate plan";

fn linked<'a>(host: &'a FeatureHost, names: &'a [&str]) -> impl Iterator<Item = String> + 'a {
    let name = host.name;
    std::iter::once(name.to_owned()).chain(names.iter().map(move |n| format!("{name}.{n}")))
}

/// The fixture's manifest less the installed build's host list.
fn plain(fixture: &Fixture) -> BundleManifest {
    let mut manifest = fixture.manifest(&[("plan.bin", PLAN)]);
    let caps = &mut manifest.linked_capabilities;
    caps.retain(|cap| !cap.starts_with("host."));
    manifest
}

fn candidate(fixture: &Fixture, host: &FeatureHost, names: &[&str], plan: &[u8]) -> BundleManifest {
    let mut manifest = plain(fixture);
    manifest.linked_capabilities.extend(linked(host, names));
    let digest = encode_hex(blob(plan).sha256);
    manifest
        .linked_capabilities
        .insert(format!("{}{digest}", host.plan));
    manifest
}

#[test]
fn an_update_needing_an_unlinked_host_feature_is_refused_before_staging() {
    for host in &FEATURE_HOSTS {
        refuses_unlinked_features(host);
    }
}

fn refuses_unlinked_features(host: &FeatureHost) {
    let mut fixture = Fixture::new();
    let installed = fixture.envelope.linked_capabilities.iter().cloned();
    let installed: Vec<_> = installed.chain(linked(host, &["field"])).collect();
    fixture.envelope.linked_capabilities.extend(installed);
    // The installed build's own plan binding never matches a candidate.
    let own = encode_hex(blob(b"installed plan").sha256);
    let caps = &mut fixture.envelope.linked_capabilities;
    caps.insert(format!("{}{own}", host.plan));
    let mut store = fixture.open();

    let mut sequence = 1;
    let mut refuse = |manifest: &BundleManifest, reason: &str| {
        sequence += 1;
        let signed = fixture.signed(sequence, manifest);
        let error = store
            .stage_update(signed.input(), SCHEMA)
            .expect_err(reason);
        assert!(error.to_string().contains(reason), "{reason}: {error}");
        assert_eq!(store.select_launch().unwrap(), ActiveRelease::Embedded);
    };
    refuse(
        &candidate(&fixture, host, &["field", "tooltips"], PLAN),
        &format!("capability {}.tooltips", host.name),
    );

    refuse(&plain(&fixture), &format!("capability {} ", host.name));

    for names in [&["field"][..], &[]] {
        sequence += 1;
        let manifest = candidate(&fixture, host, names, PLAN);
        let signed = fixture.signed(sequence, &manifest);
        store.stage_update(signed.input(), SCHEMA).unwrap();
    }
}

#[test]
fn a_binary_without_host_requirements_keeps_its_rules() {
    for host in &FEATURE_HOSTS {
        let fixture = Fixture::new();
        let mut store = fixture.open();
        let mut refuse = |sequence, manifest: &BundleManifest, reason: String| {
            let signed = fixture.signed(sequence, manifest);
            let error = store.stage_update(signed.input(), SCHEMA).unwrap_err();
            assert!(error.to_string().contains(&reason), "{reason}: {error}");
        };
        let listed = candidate(&fixture, host, &[], PLAN);
        refuse(2, &listed, format!("capability {} ", host.name));
        // Only a host with a list exempts the entry that names a plan.
        let mut named = fixture.manifest(&[("plan.bin", PLAN)]);
        let digest = encode_hex(blob(PLAN).sha256);
        let caps = &mut named.linked_capabilities;
        caps.insert(format!("{}{digest}", host.plan));
        refuse(3, &named, format!("capability {}", host.plan));

        let plain = fixture.manifest(&[("plan.bin", PLAN)]);
        let signed = fixture.signed(4, &plain);
        store.stage_update(signed.input(), SCHEMA).unwrap();
    }
}
