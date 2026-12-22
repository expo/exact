//! The exact3 checkout whose files the compiler reads while it runs: the
//! standard modules under `packages/`, the bake's TypeScript analysis, the
//! semantics (LLP 1174 D1).
//!
//! @ref LLP 1174 D1 (the executables find exact3's files at run time)
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static BUILT_IN: OnceLock<&Path> = OnceLock::new();

/// The checkout this process reads exact3's files from: the one an
/// executable found as it started ([`find_for_executable`]), else an
/// installed core, else the one it was built in ([`checkout`]).
pub fn sdk_root() -> &'static Path {
    ROOT.get_or_init(|| {
        // The bootstrap supplies the installed core. A directly invoked
        // bin/exact reads the same declarations next to its binary.
        std::env::var_os("EXACT_TOOLCHAIN_ROOT")
            .map(PathBuf::from)
            .or_else(|| {
                let exe = std::env::current_exe().ok()?;
                let bin = exe.parent()?;
                let core = bin.parent()?;
                (bin.ends_with("bin") && core.join("modules/registry/declarations").is_dir())
                    .then(|| core.to_path_buf())
            })
            .unwrap_or_else(checkout)
    })
}

/// Names the checkout a program is built in. Call it first in `main` with the
/// program's `CARGO_MANIFEST_DIR`, which is `depth` directories below that
/// checkout. A library holding this path could not be shared between checkouts.
pub fn built_in(package: &'static str, depth: usize) {
    if let Some(checkout) = Path::new(package).ancestors().nth(depth) {
        let _ = BUILT_IN.set(checkout);
    }
}

/// The checkout this code was built in. A program names it with [`built_in`], so
/// this still returns its path once it is gone. Other code gets the checkout
/// holding this source file.
/// Cargo compiles this file by its absolute path when it is outside the
/// workspace being built, as for most apps' build scripts. Inside, as for a test
/// here, it uses the path from the workspace's root, which is above the package
/// Cargo runs, or above a program run directly from `target/`.
///
/// Flags that rewrite source paths can hide the checkout. This then returns the
/// rewritten path, which usually has no checkout at it. If a flag removes the
/// checkout's path entirely, the rest looks like a path from the workspace's
/// root, and an app inside another checkout gets that other checkout.
pub fn checkout() -> PathBuf {
    if let Some(named) = BUILT_IN.get() {
        return named.to_path_buf();
    }
    let source = Path::new(file!());
    let found = match source.components().next() {
        Some(Component::Normal(_)) => std::env::var_os("CARGO_MANIFEST_DIR")
            .map(PathBuf::from)
            .or_else(|| std::env::current_exe().ok())
            .and_then(|from| {
                let mut sources = from.ancestors().map(|dir| dir.join(source));
                sources.find(|source| source.is_file())
            }),
        // Cargo writes no `.` or `..` here; a flag does.
        _ => source.is_absolute().then(|| source.into()),
    };
    // The checkout is four levels above `contract/cli/src/root.rs`.
    let root = found
        .as_deref()
        .and_then(|source| source.ancestors().nth(4));
    root.unwrap_or(source).to_path_buf()
}

/// An installed executable uses the core chosen by the bootstrap.
/// For a source build the checkout is `EXACT_ROOT`
/// when it is set; else the nearest ancestor holding `contract/cli` of
/// `CARGO_MANIFEST_DIR` (which `cargo run` and `cargo test` set), then of the
/// executable's own directory (a `target/<profile>/` binary run directly).
/// A binary kept for the machine, or copied from another one, so never reads
/// the checkout that compiled it. Errs when none is found.
pub fn find_for_executable() -> Result<(), String> {
    if let Some(installed) = std::env::var_os("EXACT_TOOLCHAIN_ROOT") {
        let root = PathBuf::from(installed);
        if !root.join("modules/registry/declarations").is_dir() {
            return Err("installed toolchain is missing modules/registry/declarations".into());
        }
        let _ = ROOT.set(root);
        return Ok(());
    }
    let found = match std::env::var_os("EXACT_ROOT") {
        Some(named) => {
            let named = std::path::absolute(&named).unwrap_or_else(|_| named.into());
            if !is_checkout(&named) {
                return Err(format!(
                    "EXACT_ROOT is {}, which is no exact3 checkout (it has no contract/cli/Cargo.toml)",
                    named.display()
                ));
            }
            named
        }
        None => {
            let manifest = std::env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from);
            let exe = std::env::current_exe()
                .and_then(std::fs::canonicalize)
                .ok()
                .and_then(|exe| exe.parent().map(Path::to_path_buf));
            let checkout = [manifest, exe].into_iter().flatten().find_map(|from| {
                from.ancestors()
                    .find(|dir| is_checkout(dir))
                    .map(Path::to_path_buf)
            });
            checkout.ok_or(
                "this binary is outside an exact3 checkout: set EXACT_ROOT to the checkout whose files it reads (exact3's scripts set it)",
            )?
        }
    };
    let _ = ROOT.set(found);
    Ok(())
}

pub(crate) fn is_checkout(dir: &Path) -> bool {
    dir.join("contract/cli/Cargo.toml").is_file()
}
