use super::*;
use exact_delivery::host::HostSession;
use exact_delivery::{encode_hex, PriorTermination};

const CONFIG: &str = r#"{"domain":"example.app","channel":"stable","origin":"https://example.com","target":"ios-arm64","runtime_abi":1,"plan_format":7,"schema_version":1}"#;
const MANIFEST: &str = r#"{"target":"ios-arm64","runtime_abi":1,"plan_format":7,"grants":[],"linked_capabilities":[],"schema":{"min_read":1,"max_read":1,"writes":1},"assets":{}}"#;
const NOW: u64 = 100 * DAY;

/// The folder that `exact keys` made, and the delivery.json of each root, oldest first.
struct Stream {
    temp: tempfile::TempDir,
    builds: Vec<Vec<u8>>,
}

impl Stream {
    fn new(signed_head: bool) -> Self {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join("config.json"), CONFIG).unwrap();
        let mut stream = Self {
            temp,
            builds: vec![],
        };
        let config = stream.temp.path().join("config.json");
        keys(&stream.dir(), &config, NOW, signed_head).unwrap();
        stream.keep();
        stream
    }

    fn dir(&self) -> PathBuf {
        self.temp.path().join("private")
    }

    fn keep(&mut self) {
        self.builds
            .push(fs::read(self.dir().join("delivery.json")).unwrap());
    }

    fn try_renew(&self, build: usize, change: Change, now: u64) -> Result<Renewal> {
        let given = self.temp.path().join("given.json");
        fs::write(&given, &self.builds[build])?;
        renew(&self.dir(), &given, change, now)
    }

    fn renew(&mut self, change: Change, now: u64) -> Renewal {
        let renewal = self.try_renew(self.builds.len() - 1, change, now).unwrap();
        self.keep();
        renewal
    }

    fn sign(&self, build: usize, seq: u64, now: u64) -> Result<SignedUpdateMetadata> {
        let release = self.dir().join("release");
        let build = &self.builds[build];
        let (bytes, _) = sign_manifest(&release, build, MANIFEST.into(), seq, "r", now)?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    /// A fresh install of the binary that holds this root.
    fn install(&self, build: usize) -> Install {
        let store = tempfile::tempdir().unwrap();
        let host = HostSession::launch_bootstrap_assets_json(
            &self.builds[build],
            store.path().join("store"),
            store.path().to_owned(),
            b"{}",
            PriorTermination::Unknown,
        )
        .unwrap();
        Install {
            host,
            _store: store,
        }
    }

    fn record(&self) -> Vec<String> {
        serde_json::from_slice(&fs::read(self.dir().join(RECORD)).unwrap()).unwrap()
    }

    /// Replaces the record of the signing machine only.
    fn hand_over(&self, roots: &[String]) {
        let path = self.dir().join("release").join(RECORD);
        fs::write(path, serde_json::to_vec(roots).unwrap()).unwrap();
    }
}

struct Install {
    host: HostSession,
    _store: tempfile::TempDir,
}

impl Install {
    fn take(
        &mut self,
        update: &SignedUpdateMetadata,
        now: u64,
    ) -> std::result::Result<u64, String> {
        self.host
            .stage_metadata_json(&serde_json::to_vec(update).unwrap(), now)
            .map(|(id, _)| id.sequence)
            .map_err(|e| e.to_string())
    }
}

fn change(text: &str) -> Change {
    Change {
        signed_head: text.contains("head"),
        root_key: text.contains("root"),
        release_keys: text.contains("release"),
    }
}

fn why<T>(result: Result<T>) -> String {
    match result {
        Ok(_) => panic!("expected a refusal"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn every_installed_root_reaches_the_newest_after_any_change() {
    for changes in [
        ["", "root"],
        ["root", ""],
        ["root release", "root head"],
        ["head", "release"],
        ["release", "root release head"],
    ] {
        let mut stream = Stream::new(false);
        // Each root has run out when the next one is made, and the first key file is kept.
        for (n, text) in changes.iter().enumerate() {
            stream.renew(change(text), NOW + (n as u64 + 1) * 91 * DAY);
        }
        let now = NOW + 183 * DAY;
        let update = stream.sign(0, 1, now).unwrap();
        assert_eq!(update.root_chain, stream.record()[1..]);
        assert_eq!(
            update.timestamp.is_none(),
            changes.concat().contains("head"),
            "{changes:?}"
        );
        let mut first = stream.install(0);
        for build in 0..3 {
            assert_eq!(
                stream.install(build).take(&update, now),
                Ok(1),
                "{changes:?}"
            );
        }
        assert_eq!(first.take(&update, now), Ok(1));
        // The app now holds root 3, and the next release repeats the chain.
        let next = stream.sign(2, 2, now + 60).unwrap();
        assert_eq!(first.take(&next, now + 60), Ok(2));

        let published = [
            serde_json::to_string(&update).unwrap(),
            String::from_utf8(stream.builds.concat()).unwrap(),
            stream.record().concat(),
        ]
        .concat();
        for dir in [stream.dir(), stream.dir().join("release")] {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_some_and(|e| e == "pk8") {
                    // The seed of an Ed25519 PKCS#8 file follows its 16 bytes of header.
                    let bytes = fs::read(&path).unwrap();
                    assert!(!published.contains(&encode_hex(bytes[16..48].try_into().unwrap())));
                }
            }
        }
    }
}

#[test]
fn an_installed_app_refuses_a_broken_chain() {
    let mut stream = Stream::new(true);
    for text in ["root", "", ""] {
        stream.renew(change(text), NOW + 60);
    }
    let now = NOW + 120;
    let good = stream.sign(0, 1, now).unwrap();
    let [two, three, four] = <[String; 3]>::try_from(good.root_chain.clone()).unwrap();
    // Root 2 of another stream with the same name, so the installed root did not sign it.
    let mut other = Stream::new(true);
    other.renew(Change::default(), NOW + 60);
    let forged = other.record().remove(1);
    for (build, chain, reason) in [
        (0, vec![], "InsufficientSignatures"),
        (0, vec![&three, &four], "VersionJump"),
        (0, vec![&two, &four], "VersionJump"),
        (0, vec![&two, &three, &two], "VersionJump"),
        (2, vec![&two], "VersionJump"),
        (0, vec![&forged, &three, &four], "InsufficientSignatures"),
    ] {
        let mut update = good.clone();
        update.root_chain = chain.into_iter().cloned().collect();
        if update.root_chain.is_empty() {
            // Nothing leads to the key that signed this release.
            stream.renew(change("release"), NOW + 60);
            update = stream.sign(0, 2, now).unwrap();
            update.root_chain.clear();
        }
        let refusal = stream.install(build).take(&update, now).unwrap_err();
        assert!(refusal.contains(reason), "{reason}: {refusal}");
    }
    let end = NOW + 60 + MAX_SIGNED_HEAD_AGE;
    assert!(stream
        .install(0)
        .take(&good, end)
        .unwrap_err()
        .contains("RootExpired"));
}

#[test]
fn the_signer_refuses_what_an_installed_app_could_not_follow() {
    let mut stream = Stream::new(true);
    stream.renew(change("root"), NOW + 60);
    stream.renew(change("release"), NOW + 60);
    let record = stream.record();
    let release = stream.dir().join("release");
    let now = NOW + 120;
    let refused = |build: usize, now: u64, reason: &str| {
        let error = why(stream.sign(build, 1, now));
        assert!(error.contains(reason), "{reason}: {error}");
    };
    stream.hand_over(&[record[0].clone(), record[2].clone()]);
    refused(0, now, "root 3 does not follow root 1");
    let mut other = Stream::new(true);
    other.renew(Change::default(), NOW + 60);
    stream.hand_over(&[record[0].clone(), other.record().remove(1)]);
    refused(0, now, "root 2 does not follow root 1");
    stream.hand_over(&record[1..]);
    refused(0, now, "lacks root 1");
    stream.hand_over(&record[..2]);
    refused(2, now, "ends at root 2");
    fs::remove_file(release.join(RECORD)).unwrap();
    refused(2, now, "roots.json is missing");

    stream.hand_over(&record);
    let key = release.join("targets.3.pk8");
    let aside = stream.temp.path().join("aside");
    fs::rename(&key, &aside).unwrap();
    refused(0, now, "lacks a targets key");
    fs::rename(&aside, &key).unwrap();
    refused(0, NOW + 60 + MAX_SIGNED_HEAD_AGE, "Root 3 has run out");
    refused(0, NOW - DAY, "FutureTimestamp");
    // No refusal used the sequence.
    stream.sign(0, 1, now).unwrap();
}

#[test]
fn a_renewal_never_makes_a_second_root_of_one_version() {
    let mut stream = Stream::new(true);
    let (outer, inner) = (
        stream.dir().join(RECORD),
        stream.dir().join("release").join(RECORD),
    );
    let first = fs::read(&outer).unwrap();
    stream.renew(change("root"), NOW + 60);
    let second = fs::read(&outer).unwrap();
    // The app's file can be older than the newest root. The renewal still continues the record.
    assert_eq!(
        stream
            .try_renew(0, Change::default(), NOW + 60)
            .unwrap()
            .version,
        3
    );
    stream.keep();
    let third = fs::read(&outer).unwrap();
    // One lost copy does no harm.
    fs::remove_file(&outer).unwrap();
    assert_eq!(
        stream
            .try_renew(0, Change::default(), NOW + 60)
            .unwrap()
            .version,
        4
    );

    for (record, build, reason) in [
        (Some(&first), 0, "root.2.pk8 exists"),
        (Some(&second), 1, "has root 4"),
        (Some(&second), 2, "lacks root 3"),
        (None, 2, "roots.json is missing"),
        (None, 0, "root.2.pk8 exists"),
    ] {
        for path in [&outer, &inner] {
            match record {
                Some(bytes) => fs::write(path, bytes).unwrap(),
                None if path.exists() => fs::remove_file(path).unwrap(),
                None => {}
            }
        }
        let error = why(stream.try_renew(build, Change::default(), NOW + 60));
        assert!(error.contains(reason), "{reason}: {error}");
    }
    let mut other = Stream::new(true);
    other.renew(Change::default(), NOW + 60);
    fs::write(&outer, &third).unwrap();
    other.hand_over(&other.record());
    fs::copy(other.dir().join(RECORD), &inner).unwrap();
    assert!(why(stream.try_renew(0, Change::default(), NOW)).contains("name different roots"));
    fs::remove_file(&inner).unwrap();
    fs::remove_file(stream.dir().join("delivery.json")).unwrap();
    assert!(why(stream.try_renew(0, Change::default(), NOW - DAY)).contains("clock"));
}

#[test]
fn keys_without_a_record_renew_their_first_root() {
    let mut stream = Stream::new(false);
    fs::remove_file(stream.dir().join(RECORD)).unwrap();
    // The release folder moved to the signing machine.
    fs::rename(
        stream.dir().join("release"),
        stream.temp.path().join("signer"),
    )
    .unwrap();
    let renewal = stream.renew(change("release"), NOW + 60);
    let names = |path: &PathBuf| path.file_name().unwrap().to_str().unwrap().to_owned();
    assert_eq!(
        renewal.release_files.iter().map(names).collect::<Vec<_>>(),
        ["roots.json", "targets.2.pk8", "timestamp.2.pk8"]
    );
    let signer = stream.temp.path().join("signer");
    for file in &renewal.release_files {
        fs::copy(file, signer.join(names(file))).unwrap();
    }
    let build = &stream.builds[0];
    let (bytes, root) = sign_manifest(&signer, build, MANIFEST.into(), 1, "r", NOW + 90).unwrap();
    assert_eq!(root.version, 2);
    let update = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(stream.install(0).take(&update, NOW + 90), Ok(1));
}

#[test]
fn a_release_leads_back_as_many_roots_as_the_host_follows() {
    let mut stream = Stream::new(true);
    let mut oldest = vec![];
    for n in 1..=17 {
        oldest.push(stream.renew(Change::default(), NOW + n).oldest);
    }
    assert_eq!(oldest[14..], [None, None, Some(2)]);
    let now = NOW + 60;
    assert!(why(stream.sign(0, 1, now)).contains("Ship a new binary"));
    let update = stream.sign(1, 1, now).unwrap();
    assert_eq!(update.root_chain.len(), MAX_ROOT_STEPS);
    for build in [1, 2, 17] {
        assert_eq!(stream.install(build).take(&update, now), Ok(1));
    }
}

#[test]
fn a_root_with_less_than_30_days_left_is_named() {
    let stream = Stream::new(true);
    let (_, root) = DeliveryBootstrap::parse_for_launch(&stream.builds[0]).unwrap();
    let at = |left: u64| notice(&root, root.expires_at - left);
    assert_eq!(at(30 * DAY), None);
    for (left, text) in [
        (30 * DAY - 1, "Root 1 runs out in 29 days"),
        (DAY, "in 1 day."),
        (1, "in less than a day"),
        (0, "has run out"),
    ] {
        let notice = at(left).unwrap();
        assert!(
            notice.contains(text) && notice.contains("exact keys renew"),
            "{notice}"
        );
    }
}
