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

/// The compilers and SDK record that identify an Xcode for Mac builds. Command
/// Line Tools has another layout, so none of these files exist there.
pub fn mac_tools(dir: PathBuf) -> [PathBuf; 4] {
    let developer = contents(dir);
    [
        "Toolchains/XcodeDefault.xctoolchain/usr/bin/swiftc",
        "Toolchains/XcodeDefault.xctoolchain/usr/bin/swift-frontend",
        "Toolchains/XcodeDefault.xctoolchain/usr/bin/clang",
        "Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk/SDKSettings.json",
    ]
    .map(|name| developer.join(name))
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
