//! The Mac build supplies the exact plan, drawings and optional bytecode it would install.
use super::*;
use crate::{check_head, FEATURE_HOSTS, MAC_HOST, VECTORS};
use exact_trust::TargetsMetadata;

pub const MAC_TARGET: &str = "macos-arm64";

pub fn mac_build(path: &Path) -> Result<DeliveryBootstrap> {
    // The root of a shipped build can have run out. A later root still leads on from it.
    let (app, _) = DeliveryBootstrap::parse_for_launch(&input(path)?)?;
    if app.target != MAC_TARGET || !app.linked_capabilities.contains(MAC_HOST) {
        return Err(invalid("use a built macos-arm64 delivery.json with linked_capabilities from Contents/Resources"));
    }
    Ok(app)
}

pub(super) fn check_files(app: &DeliveryBootstrap, manifest: &BundleManifest) -> Result<()> {
    let [host, _] = &FEATURE_HOSTS;
    let assets = &manifest.assets;
    let files = manifest
        .linked_capabilities
        .iter()
        .filter(|name| name.starts_with(host.plan));
    if !app.linked_capabilities.contains(MAC_HOST)
        || !manifest.linked_capabilities.contains(MAC_HOST)
        || !assets.contains_key(host.asset)
        || !assets.contains_key(VECTORS)
        || !files.eq(&host.plan_files(assets))
    {
        return Err(invalid(
            "use linked_capabilities, plan.bin and vectors.bin from the same Mac build",
        ));
    }
    if app
        .linked_capabilities
        .contains("host.macos.v1.core.ibex_carrier")
        && !assets.contains_key("app.ibc")
    {
        return Err(invalid("the installed Mac app requires app.ibc"));
    }
    Ok(())
}

pub fn mac_manifest(installed: &DeliveryBootstrap, resources: &Path) -> Result<BundleManifest> {
    // Only grants and linked features can differ. The envelope checks both as subsets.
    let mut build = mac_build(&resources.join("delivery.json"))?;
    let v = build.schema_version;
    let manifest = BundleManifest {
        target: build.target.clone(),
        runtime_abi: build.runtime_abi,
        plan_format: build.plan_format,
        grants: std::mem::replace(&mut build.grants, installed.grants.clone()),
        linked_capabilities: std::mem::replace(
            &mut build.linked_capabilities,
            installed.linked_capabilities.clone(),
        ),
        schema: Schema {
            min_read: v,
            max_read: v,
            writes: v,
        },
        assets: serde_json::from_slice(&input(&resources.join("delivery-assets.json"))?)?,
        plan_requirements: None,
    };
    if let Err(error) = check_envelope(&manifest, &configuration(installed).envelope) {
        if !matches!(&error, Error::Envelope(reason) if reason.starts_with("capability ")) {
            return Err(error);
        }
        // One change can require several features, such as native hints and tooltips.
        let missing = manifest
            .linked_capabilities
            .difference(&installed.linked_capabilities)
            .filter(|name| !name.starts_with(crate::MAC_PLAN))
            .map(|name| {
                let Some(feature) = name.strip_prefix(MAC_HOST) else {
                    return name.as_str();
                };
                if feature.starts_with(".expression#") || feature.starts_with(".expressions#") {
                    "the expression code required by this update"
                } else {
                    feature.strip_prefix(".kind.").unwrap_or(name)
                }
            })
            .collect::<std::collections::BTreeSet<_>>();
        if !missing.is_empty() {
            return Err(invalid(format!(
                "the installed Mac app lacks {}",
                missing.into_iter().collect::<Vec<_>>().join(", ")
            )));
        }
        return Err(error);
    }
    // A renewal gives the app's source a later root than the shipped build has.
    if build.root_version > installed.root_version {
        build.root_version = installed.root_version;
        build.root_text.clone_from(&installed.root_text);
    }
    if &build != installed {
        return Err(invalid(
            "use the same delivery.json as the shipped Mac build",
        ));
    }
    check_files(installed, &manifest)?;
    for (name, blob) in &manifest.assets {
        if !matches!(name.as_str(), "plan.bin" | VECTORS | "app.ibc") {
            return Err(invalid(format!("unexpected Mac update asset {name}")));
        }
        verify_blob(open_input(&resources.join(name))?, *blob)?;
    }
    Ok(manifest)
}

/// Read the shipped plan only when its bootstrap binds these bytes.
pub fn mac_embedded_plan(bootstrap: &Path, installed: &DeliveryBootstrap) -> Result<Vec<u8>> {
    let host = FEATURE_HOSTS
        .iter()
        .find(|h| h.target == MAC_TARGET)
        .unwrap();
    let bytes = fs::read(bootstrap.with_file_name(host.asset))?;
    let binding = format!("{}{}", host.plan, encode_hex(sha256_bytes(&bytes)));
    if !installed.linked_capabilities.contains(&binding) {
        return Err(invalid(
            "Use plan.bin and delivery.json from the same shipped Mac build.",
        ));
    }
    Ok(bytes)
}

/// The targets of the release in the origin. A build can hold a later root than the release was
/// signed under, and then has no way to verify it. The operator's own folder is then read as it
/// is, for its sequence and for the files to compare. The digests still bind those files.
fn published(state: &TrustState, prior: &SignedUpdateMetadata) -> Result<TargetsMetadata> {
    let error = match historical(state, prior, clock()?) {
        Ok(verified) => return Ok(verified.targets),
        Err(error @ Error::Trust(_)) => error,
        Err(error) => return Err(error),
    };
    let newest = prior.root_chain.last().map_or(Ok(1), |root| {
        exact_trust::parse_root(root.as_bytes()).map(|(_, root)| root.version)
    });
    let newest = newest.map_err(Error::Trust)?;
    let (_, targets) =
        exact_trust::parse_targets(prior.targets.as_bytes()).map_err(Error::Trust)?;
    if newest >= state.root_version
        || (&targets.domain, &targets.channel) != (&state.domain, &state.channel)
    {
        return Err(error);
    }
    Ok(targets)
}

/// Compare the shipped build and the newest runnable release before publishing.
pub fn mac_saved_states(
    origin: &Path,
    installed: &DeliveryBootstrap,
    shipped: &[u8],
    candidate: (&BundleManifest, &[u8]),
    needs: PlanNeeds,
) -> Result<(String, Option<u64>)> {
    (needs.installed)(candidate.0, shipped, candidate.1, None, None).map_err(invalid)?;
    let mut newest = None;
    let mut sequence = None;
    let mut status = None;
    if let Some(head) = record::open(&origin.join("update.json"))? {
        let prior: SignedUpdateMetadata =
            serde_json::from_slice(&bounded(head, METADATA_JSON_LIMIT)?)?;
        let config = configuration(installed);
        let targets = published(&config.bootstrap.into_trust_state(), &prior)?;
        sequence = Some(targets.sequence);
        match check_head(&targets, prior.manifest.as_bytes(), &config.envelope) {
            Ok((_, manifest)) => {
                if check_files(installed, &manifest).is_err() {
                    status = Some("; newest release not compared (installed binary cannot run it)");
                } else {
                    let blobs = Directory::open(&origin.join("blobs"))?;
                    let plan = asset(&blobs, &manifest, FEATURE_HOSTS[0].asset)?;
                    if (needs.persisted)(&plan, candidate.1, None).map_err(invalid)? {
                        newest = Some(plan);
                        status = Some(" and newest release");
                    } else {
                        status = Some("; newest release not compared (plan cannot be read)");
                    }
                }
            }
            Err(Error::Envelope(_)) => {
                status = Some("; newest release not compared (installed binary cannot run it)");
            }
            Err(error) => return Err(error),
        }
    }
    let checked = (needs.persisted)(shipped, candidate.1, newest.as_deref()).map_err(invalid)?;
    let mut compared = if checked {
        "shipped build"
    } else {
        "shipped build not compared (plan cannot be read)"
    }
    .to_owned();
    compared.push_str(status.unwrap_or(""));
    Ok((compared, sequence))
}

/// Serialize writers across sequence reservation and replacement of the head. `root_chain` is
/// the one that `sign` publishes.
pub fn publish_mac(
    origin: &Path,
    resources: &Path,
    installed: &DeliveryBootstrap,
    shipped: &[u8],
    sequence: u64,
    manifest: &BundleManifest,
    needs: PlanNeeds,
    root_chain: &[String],
    sign: impl FnOnce() -> Result<Vec<u8>>,
) -> Result<String> {
    let _lock = record::transaction(origin)?;
    let candidate = fs::read(resources.join(FEATURE_HOSTS[0].asset))?;
    let (compared, current) =
        mac_saved_states(origin, installed, shipped, (manifest, &candidate), needs)?;
    if current.is_some_and(|seq| seq >= sequence) {
        return Err(invalid("choose a sequence above the published Mac release"));
    }
    if let Some(head) = record::open(&origin.join("update.json"))? {
        let prior: SignedUpdateMetadata =
            serde_json::from_slice(&bounded(head, METADATA_JSON_LIMIT)?)?;
        check_history(&prior.root_chain, root_chain)?;
    }
    let signed = sign()?;
    let blobs = Directory::open(origin)?.ensure("blobs")?;
    for (name, blob) in &manifest.assets {
        let hash = encode_hex(blob.sha256);
        if let Some(existing) = blobs.open_file(&hash, false)? {
            verify_blob(existing, *blob)?;
        } else {
            let mut file = tempfile::NamedTempFile::new_in(origin.join("blobs"))?;
            transfer_blob(open_input(&resources.join(name))?, *blob, &mut file)?;
            file.as_file().sync_all()?;
            file.persist_noclobber(origin.join("blobs").join(hash))
                .map_err(|e| e.error)?;
        }
    }
    blobs.sync()?;
    record::write_bytes(&origin.join("update.json"), &signed)?;
    Ok(compared)
}
