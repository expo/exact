use crate::{sources::name_error, CompileError};
use contract_syntax::Span;
use std::path::{Path, PathBuf};

/// The folder that holds the TypeScript tools.
fn directory() -> PathBuf {
    std::env::var_os("EXACT_TS_TOOLS_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            let cache = std::env::var_os("XDG_CACHE_HOME")
                .filter(|dir| !dir.is_empty())
                .map(PathBuf::from)
                .or_else(|| {
                    std::env::var_os("HOME")
                        .or_else(|| std::env::var_os("USERPROFILE"))
                        .map(|home| PathBuf::from(home).join(".cache"))
                })?;
            Some(cache.join("exact/ts-tools"))
        })
        .unwrap_or_else(|| "<directory>".into())
}

/// The command that installs the program in `directory`.
fn install(directory: &Path) -> String {
    format!(
        "cargo install --locked --path js/ts-build --root \"{}\"",
        directory.display()
    )
}

/// The message for an installed program that is older than this one.
pub(crate) fn outdated() -> String {
    format!(
        "The installed exact-ts-build is older than this build of Exact and cannot compile this app.ts. Run this from the clone: {} --force",
        install(&directory())
    )
}

/// The program that compiles an app's `app.ts` to bytecode, or the command that installs it.
pub fn ts_driver() -> Result<PathBuf, CompileError> {
    let directory = directory();
    directory
        .join("bin/exact-ts-build")
        .with_extension(std::env::consts::EXE_EXTENSION)
        .canonicalize()
        .ok()
        .filter(|path| path.is_file())
        .ok_or_else(|| {
            name_error(
                "contract-ts-tools-missing",
                format!(
                    "This build compiles app.ts with exact-ts-build, which is not installed. Run this from the clone: {}",
                    install(&directory)
                ),
                Span::default(),
            )
        })
}
