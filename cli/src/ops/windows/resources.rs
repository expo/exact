//! Resources for the staged executable (LLP 1271.001 D2).
use exact_linux_api::Raster;
use std::path::Path;

/// The version and the picture that `app.json` declares.
pub(super) type Resources = (Option<String>, Option<Raster>);

/// Refuse every value that Windows cannot show.
pub(super) fn read(root: &Path, manifest: &contract::Manifest) -> Result<Resources, Vec<String>> {
    let version = manifest.version();
    let version = version.map(|v| numbers(v).map(|_| v.to_owned()));
    match (version.transpose(), icon(root, manifest)) {
        (Ok(version), Ok(icon)) => Ok((version, icon)),
        (version, icon) => Err(version.err().into_iter().chain(icon.err()).collect()),
    }
}

fn icon(root: &Path, manifest: &contract::Manifest) -> Result<Option<Raster>, String> {
    let Some((src, bytes)) = manifest.square_png_icon(root)? else {
        return Ok(None);
    };
    exact_linux_api::png(&bytes)
        .map(Some)
        .map_err(|e| format!("app.json: Windows cannot use the icon {src:?}: {e}"))
}

fn numbers(version: &str) -> Result<[u32; 2], String> {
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

/// Refuse a signed program, whose signature a new resource would break.
#[cfg(any(windows, test))]
fn unsigned(program: &Path) -> Result<(), String> {
    let file = std::fs::read(program).map_err(|e| format!("{}: {e}", program.display()))?;
    match signed(&file) {
        Some(false) => Ok(()),
        Some(true) => Err("Use an unsigned Windows runner. Sign the app after building it with its icon and version.".into()),
        None => Err(format!("{} is not a Windows program", program.display())),
    }
}

/// Whether the certificate table of a PE file has a size. `None` if this is no PE file.
/// https://learn.microsoft.com/en-us/windows/win32/debug/pe-format#optional-header-data-directories-image-only
#[cfg(any(windows, test))]
fn signed(file: &[u8]) -> Option<bool> {
    let word = |at: usize| {
        let bytes = file.get(at..)?.get(..4)?;
        Some(u32::from_le_bytes(bytes.try_into().unwrap()))
    };
    let header = word(0x3c)? as usize;
    if !file.get(header..)?.starts_with(b"PE\0\0") {
        return None;
    }
    let optional = header + 24;
    // The directories follow their count, and each has an address and a size.
    let count = match file.get(optional..)?.get(..2)? {
        [0x0b, 1] => optional + 92,
        [0x0b, 2] => optional + 108,
        _ => return None,
    };
    Some(word(count)? > 4 && word(count + 4 + 4 * 8 + 4)? != 0)
}

#[cfg(windows)]
mod pe;
#[cfg(windows)]
pub(super) use pe::write;

/// A 64-bit PE header whose certificate table has `size` bytes.
#[cfg(test)]
fn header(size: u32) -> Vec<u8> {
    let mut file = vec![0; 0x200];
    file[0x3c] = 0x80;
    file[0x80..0x84].copy_from_slice(b"PE\0\0");
    file[0x98..0x9a].copy_from_slice(&[0x0b, 2]);
    file[0x104] = 16;
    file[0x12c..0x130].copy_from_slice(&size.to_le_bytes());
    file
}

#[test]
fn a_signed_program_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("Meter.exe");
    let check = |bytes: &[u8]| {
        std::fs::write(&program, bytes).unwrap();
        unsigned(&program)
    };
    assert_eq!(check(&header(0)), Ok(()));
    assert!(check(&header(8)).unwrap_err().contains("unsigned"));
    let error = check(b"MZ").unwrap_err();
    assert!(error.contains("not a Windows program"), "{error}");
}
