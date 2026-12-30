//! Resources for the staged executable (LLP 1271.001 D2).
use exact_linux_api::Raster;
use std::path::Path;

pub(super) fn icon(root: &Path, manifest: &contract::Manifest) -> Result<Option<Raster>, String> {
    let Some(bytes) = manifest.png_icon(root, "any")? else {
        return Ok(None);
    };
    let image = exact_linux_api::png(&bytes)
        .map_err(|e| format!("app.json: use a static PNG in icons for Windows: {e}"))?;
    if image.width != image.height {
        return Err("app.json: use a square PNG in icons for Windows".into());
    }
    Ok(Some(image))
}

pub(super) fn numbers(version: &str) -> Result<[u32; 2], String> {
    // Both strings must fit in one resource with a 16-bit byte length.
    if version.len() > 16_000 {
        return Err("Shorten app.version to fit the Windows version resource".into());
    }
    let mut parts = [0u16; 3];
    for (slot, part) in parts.iter_mut().zip(version.split('.')) {
        *slot = part
            .parse()
            .map_err(|_| "Windows needs each part of app.version to be between 0 and 65535")?;
    }
    let [major, minor, patch] = parts.map(u32::from);
    Ok([major << 16 | minor, patch << 16])
}

#[cfg(windows)]
mod pe;
#[cfg(windows)]
pub(super) use pe::write;
