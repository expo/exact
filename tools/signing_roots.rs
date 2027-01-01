//! The public roots of one update stream, and their renewal (LLP 1193 D1).
//!
//! An installed app follows a new root only from the root it holds, so a second root with the
//! same version would shut it out for good. The record therefore only grows, and a renewal
//! refuses whenever a later root may exist that the record lacks.
use super::*;
use exact_delivery::host::METADATA_JSON_LIMIT;
use std::collections::BTreeMap;
use std::path::PathBuf;

const RECORD: &str = "roots.json";
const DAY: u64 = 86_400;
const WARN_SECS: u64 = 30 * DAY;

/// Consecutive roots, each signed by the keys of the one before it.
pub(crate) struct Roots(Vec<(String, RootMetadata)>);

impl Roots {
    pub(crate) fn first(root: String) -> Result<Self> {
        let meta = verify_embedded_root(root.as_bytes(), &RingEd25519Verifier, Default::default())?;
        Ok(Self(vec![(root, meta)]))
    }

    fn push(&mut self, root: String) -> Result<()> {
        let (held, last) = self.0.last().unwrap();
        let (_, next) = parse_root(root.as_bytes())?;
        let state = TrustState {
            domain: last.domain.clone(),
            channel: last.channel.clone(),
            root_version: last.version,
            root_bytes: held.clone().into_bytes(),
            timestamp_seq_floor: 0,
            timestamp_sha256: None,
            timestamp_floor_keys: None,
            targets_seq_floor: 0,
            targets_sha256: [0; 32],
            time_floor: 0,
        };
        // A root in the middle of the record can have run out. Only the newest must be valid now.
        let step = verify_root_chain(
            &state,
            Some(next.issued_at),
            &[root.as_bytes()],
            &RingEd25519Verifier,
            Default::default(),
        );
        step.map_err(|e| {
            format!(
                "root {} does not follow root {}: {e}",
                next.version, last.version
            )
        })?;
        self.0.push((root, next));
        Ok(())
    }

    fn read(dir: &Path) -> Result<Option<Self>> {
        let path = dir.join(RECORD);
        let file = match fs::File::open(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            file => file.map_err(|e| format!("{}: {e}", path.display()))?,
        };
        let parse = || -> Result<Self> {
            let mut bytes = Vec::new();
            file.take(METADATA_JSON_LIMIT as u64 + 1)
                .read_to_end(&mut bytes)?;
            if bytes.len() > METADATA_JSON_LIMIT {
                return Err("the file is too large".into());
            }
            let mut texts = serde_json::from_slice::<Vec<String>>(&bytes)?.into_iter();
            let mut roots = Self::first(texts.next().ok_or("the list is empty")?)?;
            texts.try_for_each(|root| roots.push(root))?;
            Ok(roots)
        };
        parse()
            .map(Some)
            .map_err(|e| format!("{}: {e}", path.display()).into())
    }

    pub(crate) fn write(&self, dir: &Path) -> Result<()> {
        let texts: Vec<_> = self.0.iter().map(|(text, _)| text).collect();
        replace(&dir.join(RECORD), &serde_json::to_vec_pretty(&texts)?)
    }

    pub(crate) fn newest(&self) -> &RootMetadata {
        &self.0.last().unwrap().1
    }

    /// The record in `dir`, which must hold the root of `app`. Keys made before the record
    /// existed have none, and then only a first root can be known to be the newest.
    pub(crate) fn of(dir: &Path, app: &DeliveryBootstrap) -> Result<Self> {
        let version = app.root_version;
        let path = dir.join(RECORD);
        match Self::read(dir)? {
            None if version == 1 => Self::first(app.root_text.clone()),
            None => Err(format!("{} is missing, and delivery.json has root {version}. Copy the file from the folder where the root was renewed", path.display()).into()),
            Some(roots) if roots.position(app).is_some() => Ok(roots),
            Some(roots) => Err(format!("{} lacks root {version} of this delivery.json. It ends at root {}. Use the keys of this app and the newest {RECORD}", path.display(), roots.newest().version).into()),
        }
    }

    fn position(&self, app: &DeliveryBootstrap) -> Option<usize> {
        self.0.iter().position(|(text, _)| *text == app.root_text)
    }

    /// Where a published chain starts. It serves each app that holds one of its roots or the
    /// root before its first, so it names as many as the host accepts (LLP 1172.014 E3).
    fn start(&self) -> usize {
        self.0.len().saturating_sub(MAX_ROOT_STEPS).max(1)
    }

    /// The published chain, and the part of it that an app with the root of `app` still needs.
    pub(super) fn chain(&self, app: &DeliveryBootstrap) -> Result<(Vec<String>, Vec<&[u8]>)> {
        let (start, held) = (self.start(), self.position(app).ok_or("unknown root")?);
        if held + 1 < start {
            return Err(format!("root {} is more than {MAX_ROOT_STEPS} renewals behind root {}, and an installed app follows no more. Ship a new binary with the newest delivery.json", app.root_version, self.newest().version).into());
        }
        let texts = |from: usize| self.0[from..].iter().map(|(text, _)| text);
        Ok((
            texts(start).cloned().collect(),
            texts(held + 1).map(|text| text.as_bytes()).collect(),
        ))
    }
}

/// What to do about a root that has run out or has less than 30 days left.
pub(crate) fn notice(root: &RootMetadata, now: u64) -> Option<String> {
    let left = root.expires_at.saturating_sub(now);
    let when = match left / DAY {
        _ if left >= WARN_SECS => return None,
        _ if left == 0 => "has run out. Installed apps take no update until it is renewed".into(),
        0 => "runs out in less than a day".into(),
        1 => "runs out in 1 day".into(),
        days => format!("runs out in {days} days"),
    };
    Some(format!("Root {} {when}. Renew it with `exact keys renew delivery.json --keys <folder with the root key>`, then copy the new delivery.json into the app and publish a release.", root.version))
}

/// Refuses a root that an installed app would refuse now.
pub(super) fn check_current(roots: &Roots, now: u64) -> Result<()> {
    let (text, root) = roots.0.last().unwrap();
    if now >= root.expires_at {
        return Err(notice(root, now).unwrap().into());
    }
    verify_root_self_signature(
        text.as_bytes(),
        (now > 0).then_some(now),
        &RingEd25519Verifier,
        Default::default(),
    )?;
    Ok(())
}

/// The keys of a role among `<stem>.pk8` and `<stem>.<root version>.pk8` in `dir`. The root
/// names them, so a folder can hold the keys before and after a change.
pub(super) fn role_keys(dir: &Path, stem: &str, role: &RoleKeys) -> Result<Vec<Ed25519KeyPair>> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry?.path();
        let name = path.file_name().and_then(|name| name.to_str());
        let rest = name.and_then(|n| n.strip_prefix(stem)?.strip_suffix(".pk8"));
        if !rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.')) {
            continue;
        }
        let key = fs::read(&path)
            .map_err(Into::into)
            .and_then(|bytes| decode_key(&bytes))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let id = public(&key).key_id;
        if role.keys.iter().any(|k| k.key_id == id) {
            found.insert(id, key);
        }
    }
    if found.len() < usize::from(role.threshold) {
        return Err(format!("{} lacks a {stem} key that the newest root names. Copy the {stem} key file made with that root there", dir.display()).into());
    }
    Ok(found.into_values().collect())
}

#[derive(Default)]
pub(crate) struct Change {
    pub signed_head: bool,
    pub root_key: bool,
    pub release_keys: bool,
}

pub(crate) struct Renewal {
    pub version: u64,
    /// What the signing machine needs, without its sequence file.
    pub release_files: Vec<PathBuf>,
    /// The oldest root that a release can still lead to the newest one, when that is not the first.
    pub oldest: Option<u64>,
}

/// Writes the next root of the stream that `bootstrap` belongs to. It needs files alone, so it
/// runs on the machine that keeps the root key.
pub(crate) fn renew(dir: &Path, bootstrap: &Path, change: Change, now: u64) -> Result<Renewal> {
    let (mut app, _) = DeliveryBootstrap::parse_for_launch(&fs::read(bootstrap)?)?;
    let release = dir.join("release");
    if !dir.is_dir() {
        return Err(format!(
            "{} is not a folder. Name the one that holds the root key",
            dir.display()
        )
        .into());
    }
    let _lock = lock(dir)?;
    let mut roots = match (Roots::read(dir)?, Roots::read(&release)?) {
        (Some(a), Some(b)) => {
            let (long, short) = if a.0.len() < b.0.len() {
                (b, a)
            } else {
                (a, b)
            };
            if !long.0.starts_with(&short.0) {
                return Err(format!("the two {RECORD} files under {} name different roots. Restore the one that was published", dir.display()).into());
            }
            long
        }
        (Some(roots), None) | (None, Some(roots)) => roots,
        (None, None) => Roots::of(dir, &app)?,
    };
    if roots.position(&app).is_none() {
        return Err(format!("{} lacks root {} of this delivery.json. Use the keys of this app and the newest {RECORD}", dir.join(RECORD).display(), app.root_version).into());
    }
    let prior = roots.newest().clone();
    let version = prior.version + 1;
    let file = |stem: &str| format!("{stem}.{version}.pk8");
    let root_file = dir.join(file("root"));
    let targets_file = release.join(file("targets"));
    let timestamp_file = release.join(file("timestamp"));
    for path in [&root_file, &targets_file, &timestamp_file] {
        if path.try_exists()? {
            return Err(format!("{} exists, but {RECORD} ends at root {}. Restore the newest {RECORD}. If that renewal never finished, move the key file away and try again", path.display(), prior.version).into());
        }
    }
    let output = dir.join("delivery.json");
    if output.try_exists()? {
        let (last, _) = DeliveryBootstrap::parse_for_launch(&fs::read(&output)?)?;
        if last.root_version > prior.version {
            return Err(format!(
                "{} has root {}, but {RECORD} ends at root {}. Restore the newest {RECORD}",
                output.display(),
                last.root_version,
                prior.version
            )
            .into());
        }
    }
    if now.saturating_add(CLOCK_SKEW_SECS) < prior.issued_at {
        return Err(
            "the clock is behind the date of the present root. Set it and try again".into(),
        );
    }

    let mut signers = role_keys(dir, "root", &prior.root)?;
    let mut next = RootMetadata {
        version,
        issued_at: now,
        expires_at: now + MAX_SIGNED_HEAD_AGE,
        ..prior.clone()
    };
    let mut made = Vec::new();
    let mut new_key = |role: &mut RoleKeys, path: &Path| -> Result<Ed25519KeyPair> {
        // One new key must not stand in for several that were required together.
        if role.threshold > 1 {
            return Err("the present root requires several keys for this role".into());
        }
        let (bytes, key) = generate()?;
        *role = single(&key);
        made.push((path.to_owned(), bytes));
        Ok(key)
    };
    if change.root_key {
        signers.push(new_key(&mut next.root, &root_file)?);
    }
    if change.signed_head {
        set_signed_head(&mut next);
    }
    if change.release_keys {
        new_key(&mut next.targets, &targets_file)?;
        if matches!(next.freshness, FreshnessPolicy::Automated { .. }) {
            new_key(&mut next.timestamp, &timestamp_file)?;
        }
    }
    let text = envelope(&signers, &serialize_root(&next));
    roots.push(text.clone())?;
    check_current(&roots, now)?;
    app.root_text = text;
    app.root_version = version;
    let bytes = serde_json::to_vec_pretty(&app)?;
    DeliveryBootstrap::parse_for_launch(&bytes)?;

    if !release.is_dir() {
        private_dir(&release)?;
    }
    let mut release_files = vec![release.join(RECORD)];
    for (path, key) in &made {
        save(path, key.as_ref())?;
        release_files.extend(path.starts_with(&release).then(|| path.clone()));
    }
    // This write decides the renewal. The two after it are copies that the next one repeats.
    roots.write(dir)?;
    roots.write(&release)?;
    replace(&output, &bytes)?;
    let first = roots.start() - 1;
    Ok(Renewal {
        version,
        release_files,
        oldest: (first > 0).then(|| roots.0[first].1.version),
    })
}

#[cfg(test)]
#[path = "signing_roots_tests.rs"]
mod tests;
