//! The Apple developer directory that `xcrun` selects, found without starting a developer tool.
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub const XCODE: &str = "/Applications/Xcode.app";

/// What chose the developer directory. A non-empty `DEVELOPER_DIR` overrides
/// the `xcode-select` choice, as it does for `xcrun`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Environment,
    XcodeSelect,
    Default,
}

pub fn selected() -> (PathBuf, Source) {
    select(
        std::env::var_os("DEVELOPER_DIR"),
        Path::new("/var/db/xcode_select_link"),
    )
}

fn select(variable: Option<OsString>, link: &Path) -> (PathBuf, Source) {
    match variable.filter(|dir| !dir.is_empty()) {
        Some(dir) => (dir.into(), Source::Environment),
        None if link.is_symlink() => (link.into(), Source::XcodeSelect),
        None => (XCODE.into(), Source::Default),
    }
}

/// Names the xcode-select link by its target, as `xcode-select -p` does.
pub fn shown(dir: PathBuf, source: Source) -> PathBuf {
    match source {
        Source::XcodeSelect => std::fs::read_link(&dir).unwrap_or(dir),
        _ => dir,
    }
}

/// The directory that holds `Platforms` and `Toolchains`. A selection can also
/// name the Xcode bundle around it (xcode-select(1), ENVIRONMENT).
fn contents(dir: PathBuf) -> PathBuf {
    let inner = dir.join("Contents/Developer");
    if inner.is_dir() {
        inner
    } else {
        dir
    }
}

/// The compilers and SDK records that identify the selected tools for Mac
/// builds, or none when the SDKs cannot be listed. Command Line Tools holds
/// several SDKs, and `xcrun` chooses one by the versions in their records, not
/// by the `MacOSX.sdk` link. List every record, so that a new or changed SDK
/// changes the list or a file in it.
pub fn mac_tools(dir: PathBuf) -> Option<Vec<PathBuf>> {
    let developer = contents(dir);
    let (tools, sdks) = if developer.join("SDKs").is_dir() {
        ("usr/bin", "SDKs")
    } else {
        (
            "Toolchains/XcodeDefault.xctoolchain/usr/bin",
            "Platforms/MacOSX.platform/Developer/SDKs",
        )
    };
    let mut files = Vec::new();
    for sdk in developer.join(sdks).read_dir().ok()? {
        let record = sdk.ok()?.path().join("SDKSettings.plist");
        if record.is_file() {
            files.push(record);
        }
    }
    files.sort();
    let tools = developer.join(tools);
    files.extend(["swiftc", "swift-frontend", "clang"].map(|name| tools.join(name)));
    Some(files)
}

/// Whether the selected Xcode has the SDK of `platform`, such as `MacOSX`.
/// Command Line Tools keeps its macOS SDK elsewhere and has no other.
pub fn has_sdk(dir: &Path, platform: &str) -> bool {
    contents(dir.into())
        .join(format!(
            "Platforms/{platform}.platform/Developer/SDKs/{platform}.sdk"
        ))
        .is_dir()
}

#[cfg(test)]
#[path = "developer_dir_tests.rs"]
mod tests;
