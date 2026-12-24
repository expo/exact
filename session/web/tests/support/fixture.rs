use std::path::{Path, PathBuf};

pub(super) const HELPER: &str = include_str!("../../helper.mjs");

// Give the test its own writable helper with the same imports as an installed copy.
pub(super) fn kit(dir: &Path, checkout: &Path) -> PathBuf {
    let helpers = dir.join("session/web");
    std::fs::create_dir_all(&helpers).unwrap();
    for name in ["tools", "web"] {
        std::os::unix::fs::symlink(checkout.join(name).canonicalize().unwrap(), dir.join(name))
            .unwrap();
    }
    helpers
}
