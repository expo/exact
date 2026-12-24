//! What the Android host relies on in [`Updates`] (LLP 1030.006): the release a launch runs,
//! the files it reads, and when a release is dropped.

#[allow(dead_code)]
#[path = "../../../delivery/tests/common/mod.rs"]
mod common;

use common::{blob, Fixture, Signed};
use exact_android_delivery::Updates;
use exact_delivery::{encode_hex, Error, PriorTermination};
use std::time::{SystemTime, UNIX_EPOCH};

const EMBEDDED_CODE: &[u8] = b"embedded bytecode";

struct App {
    fixture: Fixture,
    now: u64,
}

type Files<'a> = &'a [(&'a str, &'a [u8])];

impl App {
    fn new() -> Self {
        let mut fixture = Fixture::new();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let now = now.as_secs();
        fixture.root.issued_at = now - 10;
        fixture.root.expires_at = now + 3600;
        Self { fixture, now }
    }

    fn launch(&self) -> Updates {
        let trust = self.fixture.bootstrap();
        let envelope = &self.fixture.envelope;
        let bootstrap = serde_json::json!({
            "domain": trust.domain,
            "channel": trust.channel,
            "origin": "https://updates.example/app/update.json",
            "root_version": trust.root_version,
            "root_text": String::from_utf8(trust.root_bytes).unwrap(),
            "target": envelope.target,
            "runtime_abi": envelope.runtime_abi,
            "plan_format": envelope.plan_format,
            "schema_version": common::SCHEMA,
            "grants": envelope.grants,
            "linked_capabilities": envelope.linked_capabilities,
        });
        let embedded = serde_json::json!({ "app.ibc": blob(EMBEDDED_CODE) });
        Updates::open(
            bootstrap.to_string().as_bytes(),
            embedded.to_string().as_bytes(),
            &self.fixture.dir.path().join("updates"),
            PriorTermination::Unknown,
        )
        .unwrap()
    }

    fn signed(&self, sequence: u64, files: Files) -> Signed {
        let now = self.now;
        self.fixture.signed_with(
            sequence,
            &self.fixture.manifest(files),
            |targets| {
                targets.issued_at = now - 2;
                targets.expires_at = now + 600;
            },
            |timestamp| {
                timestamp.issued_at = now - 1;
                timestamp.expires_at = now + 600;
            },
        )
    }

    /// Writes `bytes` where the host leaves a download and hands them over as `wanted`.
    fn hand_over(
        &self,
        updates: &Updates,
        wanted: &[u8],
        bytes: &[u8],
    ) -> exact_delivery::Result<()> {
        let file = self.fixture.dir.path().join("download");
        std::fs::write(&file, bytes).unwrap();
        updates.blob(&encode_hex(blob(wanted).sha256), &file)
    }

    fn update(&self, updates: &Updates, sequence: u64, files: Files) {
        updates
            .stage(&metadata(&self.signed(sequence, files)))
            .unwrap();
        for (_, bytes) in files {
            self.hand_over(updates, bytes, bytes).unwrap();
        }
        updates.activate().unwrap();
    }
}

fn metadata(signed: &Signed) -> Vec<u8> {
    let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).unwrap();
    serde_json::json!({
        "timestamp": text(&signed.timestamp),
        "targets": text(&signed.targets),
        "manifest": text(&signed.manifest),
    })
    .to_string()
    .into_bytes()
}

/// What the host opens for a launch, or `None` when it reads the APK.
fn running(updates: &Updates) -> Option<Vec<Option<Vec<u8>>>> {
    let names = ["app.plan", "app.ibc"].map(str::to_owned);
    updates.files(&names).unwrap()
}

fn pair(plan: &[u8], code: &[u8]) -> Option<Vec<Option<Vec<u8>>>> {
    Some(vec![Some(plan.to_vec()), Some(code.to_vec())])
}

const ONE: Files = &[("app.plan", b"plan one"), ("app.ibc", b"code one")];
const TWO: Files = &[("app.plan", b"plan two"), ("app.ibc", b"code two")];

#[test]
fn an_update_runs_from_the_next_launch_with_both_its_files() {
    let app = App::new();
    let updates = app.launch();
    assert_eq!(running(&updates), None);
    app.update(&updates, 1, ONE);
    assert_eq!(running(&updates), None, "an update never enters a launch");
    drop(updates);

    let updates = app.launch();
    assert_eq!(running(&updates), pair(b"plan one", b"code one"));
    app.update(&updates, 2, TWO);
    assert_eq!(
        running(&updates),
        pair(b"plan one", b"code one"),
        "both files stay those of the release that launched"
    );
}

#[test]
fn a_file_the_update_leaves_out_is_not_taken_from_the_apk() {
    let app = App::new();
    let updates = app.launch();
    app.update(&updates, 1, &[("app.plan", b"plan alone")]);
    drop(updates);
    assert_eq!(
        running(&app.launch()),
        Some(vec![Some(b"plan alone".to_vec()), None])
    );
}

#[test]
fn a_file_already_in_the_apk_is_named_and_not_downloaded() {
    let app = App::new();
    let updates = app.launch();
    let files: Files = &[("app.plan", b"plan one"), ("app.ibc", EMBEDDED_CODE)];
    let missing = updates.stage(&metadata(&app.signed(1, files))).unwrap();
    let line = |bytes: &[u8]| format!("{} {}", encode_hex(blob(bytes).sha256), bytes.len());
    let mut lines: Vec<_> = missing.lines().map(str::to_owned).collect();
    let mut expected = vec![
        line(b"plan one"),
        format!("{} app.ibc", line(EMBEDDED_CODE)),
    ];
    lines.sort();
    expected.sort();
    assert_eq!(lines, expected);
}

#[test]
fn a_changed_signature_a_changed_file_and_a_missing_file_select_nothing() {
    let app = App::new();
    let updates = app.launch();
    let mut forged = app.signed(1, ONE);
    let last = forged.targets.len() - 2;
    forged.targets[last] ^= 1;
    let refusal = updates.stage(&metadata(&forged)).unwrap_err();
    assert!(matches!(refusal, Error::Trust(_)), "{refusal}");
    assert!(updates.activate().is_err(), "nothing was staged");

    updates.stage(&metadata(&app.signed(1, ONE))).unwrap();
    let refusal = app.hand_over(&updates, b"plan one", b"plan 0ne");
    assert!(matches!(refusal, Err(Error::BlobDigest)), "{refusal:?}");
    let refusal = app.hand_over(&updates, b"plan one", b"plan one and more");
    assert!(matches!(refusal, Err(Error::BlobLength)), "{refusal:?}");
    app.hand_over(&updates, b"plan one", b"plan one").unwrap();
    let refusal = updates.activate();
    assert!(matches!(refusal, Err(Error::MissingBlobs)), "{refusal:?}");
    drop(updates);
    assert_eq!(running(&app.launch()), None);
}

#[test]
fn a_refused_release_is_dropped_in_the_same_launch_and_not_selected_again() {
    let app = App::new();
    app.update(&app.launch(), 1, ONE);
    let updates = app.launch();
    updates.refuse().unwrap();
    assert_eq!(running(&updates), None);
    let refusal = updates.stage(&metadata(&app.signed(1, ONE))).unwrap_err();
    assert!(matches!(refusal, Error::Quarantined), "{refusal:?}");
    drop(updates);
    assert_eq!(running(&app.launch()), None);
}

#[test]
fn two_early_crashes_in_a_row_drop_an_update_and_one_does_not() {
    for shown in [false, true] {
        let app = App::new();
        app.update(&app.launch(), 1, ONE);
        for _ in 0..2 {
            let updates = app.launch();
            assert_eq!(running(&updates), pair(b"plan one", b"code one"));
            if shown {
                updates.shown().unwrap();
                assert!(updates.crashed());
            }
        }
        assert_eq!(running(&app.launch()), None, "shown: {shown}");
    }
}

#[test]
fn an_exit_after_the_first_frame_without_a_crash_keeps_the_update() {
    let app = App::new();
    app.update(&app.launch(), 1, ONE);
    for _ in 0..4 {
        let updates = app.launch();
        assert_eq!(running(&updates), pair(b"plan one", b"code one"));
        updates.shown().unwrap();
    }
}
