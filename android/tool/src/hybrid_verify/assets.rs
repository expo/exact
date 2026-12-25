//! Assets of Android archives in a package. The receipt names each one and its content.

use super::*;

/// Whether the host has a file at this path under `assets/`. A build on macOS takes a name in
/// other letter case for the same file.
pub(crate) fn is_host_asset(entry: &str) -> bool {
    let entry = entry.to_ascii_lowercase();
    let folder = BUNDLED_ASSET_PREFIX.trim_end_matches('/');
    let own = [
        HYBRID_PLAN,
        HYBRID_ADMISSION,
        HYBRID_VECTORS,
        HYBRID_IBC,
        HYBRID_LAUNCH_EXLS,
        HYBRID_FONT_STACKS,
        WORLD_NAME_ASSET,
        ORIGIN_ASSET,
        INVENTORY,
        MODULES,
        KEEP,
        NOTICES,
        delivery::BOOTSTRAP,
        delivery::EMBEDDED,
    ];
    own.iter().any(|name| name.eq_ignore_ascii_case(&entry))
        || entry == folder
        || entry.starts_with(BUNDLED_ASSET_PREFIX)
        || entry.ends_with(".shaders")
        || entry.ends_with(".assets")
}

/// `found` has the SHA-256 of each asset that the host does not have itself.
pub(super) fn check(found: &BTreeMap<&str, String>, receipt: Option<&[u8]>) -> Result<()> {
    let mut selected = native_views::packaged(receipt, true)?;
    for (name, digest) in found {
        reject_if!(selected.remove(*name).as_ref() != Some(digest) =>
            "unexpected hybrid APK entry {name}; it is no asset of a selected Android library. Rebuild the app.");
    }
    if let Some(name) = selected.keys().next() {
        bail!("{name} is missing. Rebuild the app with its Android libraries.");
    }
    Ok(())
}

/// Check the same in the staged directory that a Play build takes.
pub(super) fn check_stage(stage: &Path, receipt: Option<&[u8]>) -> Result<()> {
    let mut files = BTreeMap::new();
    for (name, path) in crate::delivery::files(&stage.join("assets"))? {
        let name = format!("assets/{name}");
        if !is_host_asset(&name) {
            let data = fs::read(path).map_err(|e| format!("Cannot read {name}: {e}"))?;
            files.insert(name, format!("{:x}", Sha256::digest(data)));
        }
    }
    let found = files.iter().map(|(name, digest)| (&**name, digest.clone()));
    check(&found.collect(), receipt)
}

#[cfg(test)]
mod tests;
