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
        STREAMS_ASSET,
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
        || entry.starts_with(widgets::PLANS)
        || entry.ends_with(".shaders")
        || entry.ends_with(".assets")
}

/// Refuse the videos in the app's folder that no APK can hold, before a build packages them.
pub fn check_videos(app: &Path, plan: &exact_plan::Plan) -> Result<()> {
    if !exact_core_link::plan_uses_video(plan) {
        return Ok(());
    }
    let manifest = contract::Manifest::read(app)?;
    // An APK can hold a listed file of any size.
    let listed = &manifest.assets(app, "android")? | &manifest.omitted_assets(app, "android")?;
    let size = |bytes: u64| (bytes * 10).div_ceil(MIB) as f64 / 10.0;
    let ([clip, clips], mut total) = (VIDEO_MIB, 0);
    let repair = "Use smaller files, or play a video from a web address.";
    for (name, path) in crate::delivery::files(&app.join("assets"))? {
        let name = format!("assets/{name}");
        let packaged = is_bundled_asset(&format!("assets/app_{name}"), &BUNDLED_VIDEO_EXTS);
        if packaged && !listed.contains(&name) {
            // A build packages no link.
            let len = path.symlink_metadata().map_or(0, |file| file.len());
            reject_if!(len > clip * MIB =>
                "{name} takes {} MiB, and an APK holds videos of up to {clip} MiB each. {repair}", size(len));
            total += len;
            reject_if!(total > clips * MIB =>
                "The videos up to {name} take {} MiB, and an APK holds up to {clips} MiB of videos. {repair}", size(total));
        }
    }
    Ok(())
}

/// `found` has each asset that the host does not have itself. Only an asset with a name in the
/// receipt is read.
pub(super) fn check<T>(
    found: BTreeMap<&str, T>,
    receipt: Option<&[u8]>,
    read: impl Fn(T, &mut Sha256) -> Result<()>,
) -> Result<()> {
    let mut selected = native_views::packaged(receipt, true)?;
    for (name, asset) in found {
        let mut hash = Sha256::new();
        let digest = selected.remove(name);
        if digest.is_some() {
            read(asset, &mut hash)?;
        }
        reject_if!(digest != Some(format!("{:x}", hash.finalize())) =>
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
            files.insert(name, path);
        }
    }
    let found = files.iter().map(|(name, path)| (&**name, path)).collect();
    check(found, receipt, |path, hash| {
        hash.update(fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?);
        Ok(())
    })
}

#[cfg(test)]
mod tests;
