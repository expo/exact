pub use super::valid_name;
use super::*;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Enrollment {
    pub channel: String,
    pub bootstrap: PathBuf,
    pub bootstrap_sha256: String,
    pub recovery: PathBuf,
    pub recovery_sha256: String,
    pub ios_build: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Release {
    commit: String,
    manifests: BTreeMap<String, String>,
}

struct Candidate {
    text: String,
    manifest: BundleManifest,
    src: Directory,
    plan: &'static str,
    files: PlanFiles,
}

pub type PlanFiles = BTreeMap<&'static str, Vec<u8>>;
pub type BindPlan = fn(&'static str, &PlanFiles, &[u8]) -> std::result::Result<PlanFiles, String>;

struct Bound {
    text: String,
    manifest: BundleManifest,
    files: PlanFiles,
}

#[derive(Serialize)]
pub struct Blocked {
    pub domain: String,
    pub route: String,
    pub target: String,
    pub reason: String,
}

pub struct Receipt {
    pub comparison: String,
    pub changed: usize,
    pub blocked: Vec<Blocked>,
    pub ios_checked: bool,
    pub roots: Vec<String>,
}

pub trait ChannelBuild: PlanCheck {
    fn missing_links(&self) -> std::result::Result<bool, String>;
}

pub struct Signing<'a> {
    pub route: &'a str,
    pub bootstrap: &'a [u8],
    pub manifest: String,
    pub commit: &'a str,
    pub now: u64,
    pub before: (u64, &'a str),
}

pub struct Channel<'a> {
    pub name: &'a str,
    pub directory: &'a Path,
    pub apps: &'a BTreeMap<String, Enrollment>,
    pub needs: PlanNeeds,
    pub bind: BindPlan,
    pub check: bool,
    pub expect: Option<&'a str>,
}

impl Candidate {
    fn load(path: &Path, target: &str, pin: &str) -> Result<Self> {
        if !matches!(target, "ios-arm64" | "android-arm64") {
            return Err(invalid(format!("unsupported channel target {target}")));
        }
        let bytes = input(path)?;
        if digest(&bytes) != pin {
            return Err(invalid(format!(
                "{target} manifest differs from the approved digest"
            )));
        }
        let manifest: BundleManifest = serde_json::from_slice(&bytes)?;
        let mut plans = crate::plan_asset_names(&manifest);
        let plan = plans
            .next()
            .ok_or_else(|| invalid(format!("missing plan for {target}")))?;
        if manifest.target != target || plans.next().is_some() {
            return Err(invalid(format!("supply one plan for {target}")));
        }
        drop(plans);
        if target == "android-arm64" {
            let host = &crate::FEATURE_HOSTS[1];
            let caps = &manifest.linked_capabilities;
            let bindings = caps.iter().filter(|name| name.starts_with(host.plan));
            if !caps.contains(host.name) || !bindings.eq(&host.plan_files(&manifest.assets)) {
                return Err(invalid(
                    "use the linked capabilities and assets from one Android build",
                ));
            }
        }
        let src = blobs(path)?;
        content(&src, &manifest, None)?;
        evolution(&src, &manifest)?;
        let mut files = PlanFiles::new();
        for name in [plan, "launch.exls", "app.collection"] {
            if manifest.assets.contains_key(name) {
                files.insert(name, asset(&src, &manifest, name)?);
            }
        }
        let text = String::from_utf8(bytes).map_err(|e| invalid(e.to_string()))?;
        Ok(Self {
            text,
            manifest,
            src,
            plan,
            files,
        })
    }

    fn for_app(
        &self,
        app: &DeliveryBootstrap,
        history: &History<'_>,
        bind: BindPlan,
    ) -> Result<Bound> {
        let mut manifest = self.manifest.clone();
        let adjusted = retain_picture_readers(app, &mut manifest.linked_capabilities);
        let mut files = PlanFiles::new();
        if crate::check_needs(&manifest, &history.envelope).is_ok() {
            let (dir, initial) = &history.embedded;
            let installed = asset(dir, &initial.manifest, self.plan)?;
            files = bind(self.plan, &self.files, &installed).map_err(invalid)?;
            for (&name, bytes) in &files {
                if !self.files.contains_key(name) {
                    return Err(invalid("a channel cannot add an unapproved file"));
                }
                manifest.assets.insert(
                    name.to_owned(),
                    Blob {
                        sha256: sha256_bytes(bytes),
                        bytes: bytes.len() as u64,
                    },
                );
            }
            if !files.is_empty() && app.target == "android-arm64" {
                let host = &crate::FEATURE_HOSTS[1];
                manifest
                    .linked_capabilities
                    .retain(|name| !name.starts_with(host.plan));
                manifest
                    .linked_capabilities
                    .extend(host.plan_files(&manifest.assets));
            }
        }
        let text = if adjusted || !files.is_empty() {
            serde_json::to_string(&manifest)?
        } else {
            self.text.clone()
        };
        Ok(Bound {
            text,
            manifest,
            files,
        })
    }

    fn blocked(
        &self,
        bound: &Bound,
        history: &History<'_>,
        needs: PlanNeeds,
        build: Option<&dyn ChannelBuild>,
        bootstrap: &str,
        route: &str,
    ) -> Result<Option<String>> {
        let manifest = &bound.manifest;
        match crate::check_needs(manifest, &history.envelope) {
            Err(Error::Envelope(reason)) => {
                history.each(|dir, p, _| content(dir, &p.manifest, None).map(|_| ()))?;
                let reason = if manifest.runtime_abi != history.envelope.runtime_abi {
                    format!(
                        "{reason} required, installed ABI {}",
                        history.envelope.runtime_abi
                    )
                } else if manifest.plan_format != history.envelope.plan_format {
                    format!(
                        "{reason} required, installed format {}",
                        history.envelope.plan_format
                    )
                } else {
                    reason
                };
                return Ok(Some(reason));
            }
            other => other?,
        }
        check_envelope(manifest, &history.envelope)?;
        let ios = build.map(|b| (b as &dyn PlanCheck, bootstrap, Some(route)));
        let next = Proposal {
            dir: &self.src,
            manifest,
            bound: Some(bound.files.get(self.plan).unwrap_or(&self.files[self.plan])),
        };
        let comparison = history.compare(next, None, needs, ios);
        let missing = build
            .map(ChannelBuild::missing_links)
            .transpose()
            .map_err(invalid)?;
        match comparison {
            Err(Error::Io(e)) if missing == Some(true) => Ok(Some(e.to_string())),
            Err(e) => Err(e),
            Ok((true, read)) if build.is_none() || read => Ok(None),
            Ok(_) => Err(invalid(
                "cannot compare the plans and saved states of this build",
            )),
        }
    }
}

pub fn check_embedded(
    app: &DeliveryBootstrap,
    bootstrap: &Path,
    path: &Path,
    approved: &str,
) -> Result<()> {
    let mut manifest = Candidate::load(path, &app.target, approved)?.manifest;
    check_envelope(&manifest, &configuration(app).envelope)?;
    if manifest.grants != app.grants
        || manifest.linked_capabilities != app.linked_capabilities
        || manifest.schema.writes != app.schema_version
    {
        return Err(invalid(
            "use the grants, linked capabilities and schema of the archived build",
        ));
    }
    let assets = bootstrap.with_file_name("delivery-assets.json");
    let embedded: BTreeMap<String, Blob> = serde_json::from_slice(&document(&assets)?)?;
    manifest.assets.remove("evolution.json");
    if embedded != manifest.assets {
        return Err(invalid("the recovery must contain exactly the archived delivery-assets.json and evolution.json"));
    }
    for (name, blob) in embedded {
        verify_blob(open_input(&bootstrap.with_file_name(name))?, blob)?;
    }
    Ok(())
}

impl Enrollment {
    fn read(&self, name: &str) -> Result<(Vec<u8>, DeliveryBootstrap, Vec<u8>)> {
        let bootstrap = input(&self.bootstrap)?;
        let recovery = input(&self.recovery)?;
        if self.bootstrap_sha256 != digest(&bootstrap) || self.recovery_sha256 != digest(&recovery)
        {
            return Err(invalid("bootstrap or recovery differs from enrollment"));
        }
        let (app, _) = DeliveryBootstrap::parse_for_launch(&bootstrap)?;
        if self.channel != name || app.channel != name {
            return Err(invalid("signed channel differs from enrollment"));
        }
        Ok((bootstrap, app, recovery))
    }
}

fn check_origin(root: &Path, snapshot: Option<&Path>) -> Result<()> {
    if !root.try_exists()? {
        return Ok(());
    }
    let dir = Directory::open(root)?;
    for name in ["archive", "blobs"] {
        let exists = dir
            .child(name)
            .map_err(|e| invalid(format!("origin/{name}: {e}")))?
            .is_some();
        match (snapshot, exists) {
            (None, true) => {
                return Err(invalid(
                    "missing current pointer; restore the channel history before publishing",
                ))
            }
            (Some(_), false) => return Err(invalid(format!("missing origin/{name}"))),
            _ => {}
        }
    }
    if let Some(link) = snapshot {
        if fs::read_link(root.join(link).join("blobs"))? != Path::new("../../blobs") {
            return Err(invalid(
                "the serving directory does not point to the channel's blobs",
            ));
        }
    }
    Ok(())
}

impl Channel<'_> {
    pub fn release<B: ChannelBuild>(
        &self,
        build: impl Fn(&str, &Enrollment) -> Result<Option<B>>,
        signing_root: impl Fn(&str, &DeliveryBootstrap, &str, u64) -> Result<String>,
        mut sign: impl FnMut(Signing<'_>) -> Result<Vec<u8>>,
    ) -> Result<Receipt> {
        if !valid_name(self.name) || self.apps.is_empty() {
            return Err(invalid("supply a channel with enrolled apps"));
        }
        let root = self.directory.join("origin");
        let (mut index, snapshot) = current(&root)?;
        check_origin(&root, snapshot.as_deref())?;
        if let Some(missing) = index.routes.keys().find(|r| !self.apps.contains_key(*r)) {
            return Err(invalid(format!(
                "restore missing enrollment for route {missing}"
            )));
        }
        let release = input(&self.directory.join("release.json"))?;
        let approved: Release = serde_json::from_slice(&release)?;
        if approved.commit.is_empty()
            || approved.commit.len() > 128
            || !approved
                .commit
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'/' | b':'))
        {
            return Err(invalid("name the approved revision in release.json"));
        }
        let mut candidates = BTreeMap::new();
        for (target, pin) in &approved.manifests {
            let path = self.directory.join(target).join("manifest.json");
            let candidate = Candidate::load(&path, target, pin)
                .map_err(|e| invalid(format!("release.json: {e}")))?;
            candidates.insert(target, candidate);
        }
        let now = clock()?;
        let mut scopes = BTreeSet::new();
        let mut comparisons = Vec::new();
        let mut changes = Vec::new();
        let mut blocked = Vec::new();
        let mut ios_checked = false;
        let mut roots = Vec::new();
        let mut until = u64::MAX;
        for (name, member) in self.apps {
            let mut check = || -> Result<()> {
                if !valid_name(name) {
                    return Err(invalid("invalid enrollment route"));
                }
                let (_, app, initial) = member.read(self.name)?;
                let candidate = candidates.get(&app.target).ok_or_else(|| {
                    invalid(format!("release.json needs a manifest for {}", app.target))
                })?;
                let route = index.bind(
                    name,
                    &app,
                    &member.bootstrap_sha256,
                    &member.recovery_sha256,
                    &mut scopes,
                )?;
                let history = History::open(&root, route, &app, &member.recovery, &initial, now)?;
                if let (Some(link), Some(head)) = (&snapshot, route.heads.last()) {
                    let serving = input(&root.join(link).join(format!("{name}.json")))?;
                    if digest(&serving) != *head {
                        return Err(invalid(
                            "serving head differs from the published predecessor",
                        ));
                    }
                }
                let build = build(name, member)?;
                if (app.target == "ios-arm64") != build.is_some() {
                    return Err(invalid("each iOS app needs its own archived build"));
                }
                let bound = candidate.for_app(&app, &history, self.bind)?;
                let reason = candidate.blocked(
                    &bound,
                    &history,
                    self.needs,
                    build.as_ref().map(|b| b as &dyn ChannelBuild),
                    &route.bootstrap,
                    name,
                )?;
                let signer = if reason.is_none() {
                    ios_checked |= build.is_some();
                    let prior = &history.newest.as_ref().unwrap_or(&history.embedded).1;
                    let newest = signing_root(name, &app, &held_root(&prior.verified)?, now)?;
                    let pin = digest(newest.as_bytes());
                    roots.push(newest);
                    Some(pin)
                } else {
                    None
                };
                let manifest = digest(bound.text.as_bytes());
                let intent = digest(&serde_json::to_vec(&(
                    "exact-channel-v1",
                    self.name,
                    name,
                    &approved.commit,
                    &manifest,
                    &route.bootstrap,
                    &route.recovery,
                    &signer,
                    build.as_ref().map(|b| b.record_sha256()),
                ))?);
                let unchanged = match &history.newest {
                    Some((_, prior)) if route.intent == intent && signer.is_some() => {
                        let expires = expiry(&prior.verified, &prior.metadata)?;
                        if expires > now {
                            until = until.min(expires);
                            true
                        } else {
                            false
                        }
                    }
                    _ => false,
                };
                let retry = unchanged && self.expect == Some(route.approval.as_str());
                let prior = &route.heads[..route.heads.len() - usize::from(retry)];
                comparisons.push((
                    intent.clone(),
                    digest(&serde_json::to_vec(prior)?),
                    unchanged && !retry,
                ));
                if let Some(reason) = reason {
                    blocked.push(Blocked {
                        domain: app.domain,
                        route: name.clone(),
                        target: app.target,
                        reason,
                    });
                } else if let Some(signer) = signer.filter(|_| !unchanged) {
                    changes.push((name, intent, signer, manifest));
                }
                Ok(())
            };
            check().map_err(|e| invalid(format!("route {name}: {e}")))?;
        }
        let comparison = digest(&serde_json::to_vec(&(digest(&release), comparisons))?);
        if self.expect.is_some_and(|e| e != comparison) {
            return Err(Error::CompatibilityReceipt);
        }
        let receipt = Receipt {
            comparison,
            changed: changes.len(),
            blocked,
            ios_checked,
            roots,
        };
        if self.check || changes.is_empty() {
            check_time(now, until, clock()?)?;
            return Ok(receipt);
        }
        fs::create_dir_all(&root)?;
        let _writer = record::transaction(&root)?;
        if current(&root)?.1 != snapshot {
            return Err(Error::CompatibilityReceipt);
        }
        let output = Output::new(&root)?;
        let mut staged = BTreeSet::new();
        for (name, intent, signer, approved_manifest) in changes {
            let publish = || -> Result<()> {
                let member = &self.apps[name];
                let (bootstrap, app, initial) = member.read(self.name)?;
                let candidate = &candidates[&app.target];
                let route = index.routes.get_mut(name).unwrap();
                let history = History::open(&root, route, &app, &member.recovery, &initial, now)?;
                let last = &history.newest.as_ref().unwrap_or(&history.embedded).1;
                let bound = candidate.for_app(&app, &history, self.bind)?;
                let manifest = bound.text;
                if digest(manifest.as_bytes()) != approved_manifest {
                    return Err(Error::CompatibilityReceipt);
                }
                for (name, &blob) in &bound.manifest.assets {
                    if staged.insert((blob.sha256, blob.bytes)) {
                        if let Some(bytes) = bound.files.get(name.as_str()) {
                            output.stage_blob(&root, blob, bytes.as_slice())?;
                        } else {
                            let file = open(&candidate.src, &encode_hex(blob.sha256))?;
                            output.stage_blob(&root, blob, file)?;
                        }
                    }
                }
                let bytes = sign(Signing {
                    route: name,
                    bootstrap: &bootstrap,
                    manifest: manifest.clone(),
                    commit: &approved.commit,
                    now,
                    before: (last.id.sequence, &held_root(&last.verified)?),
                })?;
                let meta: SignedUpdateMetadata = serde_json::from_slice(&bytes)?;
                let verified = admit(&history.state, &meta, now)?;
                if meta.manifest != manifest
                    || verified.targets.commit != approved.commit
                    || digest(&verified.next_state.root_bytes) != signer
                {
                    return Err(Error::CompatibilityReceipt);
                }
                let (id, _) = verify_head(&verified, manifest.as_bytes(), &history.envelope)?;
                history.each(|_, prior, _| prior.advance(id, &meta, now))?;
                until = until.min(expiry(&verified, &meta)?);
                output.stage_head(&bytes)?;
                route.heads.push(digest(&bytes));
                route.intent = intent;
                route.approval = receipt.comparison.clone();
                Ok(())
            };
            publish().map_err(|e| invalid(format!("route {name}: {e}")))?;
        }
        index.routes.retain(|_, route| !route.heads.is_empty());
        output.commit(&root, &index, now, until)?;
        Ok(receipt)
    }
}
