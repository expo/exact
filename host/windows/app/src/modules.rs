//! What the program of an app with native modules links (LLP 1271.008).
use crate::{App, Plan, Standard};
#[cfg(feature = "login-item")]
pub use exact_windows::launched_at_login;
pub use exact_windows::modules::{Context, Fields, Json, Package, Sender, Service};
use exact_windows::modules::{Services, SessionGrants, Target};
/// The app's own window, and the shape that its page keeps.
#[cfg(windows)]
pub use exact_windows::{app_window, copy_screenshot, hold_shape, shaped};
pub use exact_windows_api::Runner;
use std::path::PathBuf;
/// The app's own window or null, for a provider in a library of its own.
#[cfg(windows)]
pub extern "C" fn window() -> *mut std::ffi::c_void {
    app_window().unwrap_or(std::ptr::null_mut())
}
/// The Win32 calls that a provider can make.
#[cfg(windows)]
pub use windows_sys;

/// Add `packages` to the page that this program was built for. Each package keeps
/// its files in a folder of its own under `folder`.
pub fn link(
    identity: &'static str,
    packages: fn() -> Result<Vec<Package>, String>,
    folder: impl FnOnce(&App) -> Option<PathBuf>,
) -> impl FnOnce(&App, &Plan, &mut Standard) -> Result<(), String> {
    link_page(identity, move |_| packages(), folder)
}

fn link_page(
    identity: &'static str,
    packages: impl FnOnce(&Standard) -> Result<Vec<Package>, String>,
    folder: impl FnOnce(&App) -> Option<PathBuf>,
) -> impl FnOnce(&App, &Plan, &mut Standard) -> Result<(), String> {
    move |app, plan, page| {
        if app.providers.as_deref() != Some(identity) {
            return Err(
                "app.exact was built with other native modules. Build the app again.".into(),
            );
        }
        let mut grants = SessionGrants::default();
        for grant in &app.grants {
            grants.allow_capability(grant);
        }
        let folder = folder(app);
        if let Some(artwork) = &mut page.artwork {
            std::sync::Arc::make_mut(artwork).folder = folder.clone();
        }
        let services = Services::start(
            plan,
            packages(page)?,
            grants,
            folder.as_deref(),
            Target::Windows,
        )?;
        page.modules = Some(services);
        Ok(())
    }
}

/// Whether the person works in a window of `process`.
#[cfg(windows)]
pub fn foreground(process: u32) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };
    let mut owner = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut owner) };
    owner == process
}

/// There is no window here.
#[cfg(not(windows))]
pub fn foreground(_: u32) -> bool {
    false
}

/// Check the library without loading it or running any of the app's code.
fn verify_library(file: &std::path::Path, digest: [u8; 32]) -> Result<std::fs::File, String> {
    use sha2::{Digest, Sha256};
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let mut options = std::fs::File::options();
    options.read(true);
    // Keep the verified file open without sharing writes or deletion until the last worker exits.
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1);
    }
    let mut library = options.open(file).map_err(|e| format!("{name}: {e}"))?;
    let mut hash = Sha256::new();
    std::io::copy(&mut library, &mut hash).map_err(|e| e.to_string())?;
    if hash.finalize()[..] != digest {
        return Err(format!(
            "{name} belongs to another build. Build the app again."
        ));
    }
    Ok(library)
}

fn verify_libraries(
    program: &std::path::Path,
    libraries: &[(&str, [u8; 32])],
) -> Result<(), String> {
    for (name, digest) in libraries {
        verify_library(&program.with_file_name(name), *digest)?;
    }
    Ok(())
}

#[cfg(any(test, feature = "portable"))]
fn unpack(
    cache: &std::path::Path,
    name: &str,
    digest: [u8; 32],
    bytes: &[u8],
) -> Result<(PathBuf, std::fs::File), String> {
    use sha2::{Digest, Sha256};
    use std::io::Write;
    if Sha256::digest(bytes)[..] != digest {
        return Err(format!("{name} is damaged. Replace the executable."));
    }
    let key: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    let dir = cache.join(key);
    let path = dir.join(name);
    if !path.exists() {
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(&dir)?;
            let mut file = tempfile::NamedTempFile::new_in(&dir)?;
            file.write_all(bytes)?;
            match file.persist_noclobber(&path) {
                Ok(_) => Ok(()),
                Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
                Err(e) => Err(e.error),
            }
        };
        write().map_err(|e| format!("Cannot cache {}: {e}", path.display()))?;
    }
    let held = verify_library(&path, digest)
        .map_err(|e| format!("{e} Remove {} and try again.", path.display()))?;
    Ok((path, held))
}

#[cfg(feature = "portable")]
fn embedded_library(
    name: &str,
    digest: [u8; 32],
    bytes: &[u8],
) -> Result<(PathBuf, std::fs::File), String> {
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or("LOCALAPPDATA must be an absolute path")?;
    unpack(&local.join("Exact/libraries"), name, digest, bytes)
}

/// Resolve a Rust provider before linking its schema. Workers may live until process exit.
#[cfg(feature = "portable")]
pub fn library(name: &str, digest: [u8; 32], bytes: &[u8]) -> Result<String, String> {
    let (path, held) = embedded_library(name, digest, bytes)?;
    let path = path
        .into_os_string()
        .into_string()
        .map_err(|_| "The library path needs UTF-8")?;
    std::mem::forget(held);
    Ok(path)
}

/// The entry of the program that the build generates.
pub fn main(
    runner: Runner,
    identity: &'static str,
    packages: fn() -> Result<Vec<Package>, String>,
    libraries: &[(&str, [u8; 32])],
    #[cfg(feature = "portable")] embedded: &[u8],
    #[cfg(feature = "surfaces")] digest: [u8; 32],
    #[cfg(all(feature = "portable", feature = "surfaces"))] surface: &[u8],
    #[cfg(feature = "clipboard-image")] clipboard: &'static [u8],
) {
    #[cfg(windows)]
    let folder = |app: &App| crate::folder(app).ok();
    #[cfg(not(windows))]
    let folder = |_: &App| None;
    #[cfg(all(feature = "clipboard-image", windows))]
    let load = link_page(
        identity,
        move |page| {
            let mut linked = packages()?;
            let art = page.artwork.clone().ok_or("missing clipboard pictures")?;
            linked.push(Package::linked(clipboard, move || {
                Box::new(exact_windows::clipboard::Pictures(art))
            })?);
            Ok(linked)
        },
        folder,
    );
    #[cfg(not(all(feature = "clipboard-image", windows)))]
    let load = link(identity, packages, folder);
    #[cfg(feature = "portable")]
    let embedded = Some(embedded);
    #[cfg(not(feature = "portable"))]
    let embedded = None;
    crate::start(runner, embedded, move |request, app, plan, page| {
        if embedded.is_none() && request == crate::Request::Verify && !libraries.is_empty() {
            let program = std::env::current_exe().map_err(|e| e.to_string())?;
            verify_libraries(&program, libraries)?;
        }
        #[cfg(feature = "surfaces")]
        {
            #[cfg(feature = "portable")]
            let library = embedded_library("surface.dll", digest, surface)?;
            #[cfg(not(feature = "portable"))]
            let library = {
                let file = std::env::current_exe()
                    .map_err(|e| e.to_string())?
                    .with_file_name("surface.dll");
                let held = verify_library(&file, digest)?;
                (file, held)
            };
            page.surface = Some(library.into());
        }
        load(app, plan, page)
    });
}

#[cfg(feature = "surfaces")]
#[test]
fn verify_surface_requires_the_library_of_this_build() {
    use sha2::{Digest, Sha256};
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("surface.dll");
    let digest = Sha256::digest(b"this build").into();
    assert!(verify_library(&file, digest)
        .unwrap_err()
        .contains("surface.dll"));
    std::fs::write(&file, b"this build").unwrap();
    drop(verify_library(&file, digest).unwrap());
    std::fs::write(&file, b"that build").unwrap();
    assert!(verify_library(&file, digest)
        .unwrap_err()
        .contains("another build"));
}

#[test]
fn seeded_verification_requires_every_rust_library_from_this_build() {
    use sha2::{Digest, Sha256};
    let folder = tempfile::tempdir().unwrap();
    let program = folder.path().join("Meter.exe");
    let files = [
        ("exact_module_first.dll", Sha256::digest(b"first").into()),
        ("exact_module_meter.dll", Sha256::digest(b"meter").into()),
    ];
    std::fs::write(folder.path().join(files[0].0), b"first").unwrap();
    let meter = folder.path().join(files[1].0);
    let failure = || verify_libraries(&program, &files).unwrap_err();
    assert!(failure().contains("exact_module_meter.dll"));
    std::fs::write(&meter, b"other").unwrap();
    assert!(failure().contains("another build"));
    std::fs::write(&meter, b"meter").unwrap();
    verify_libraries(&program, &files).unwrap();
}

#[test]
fn seeded_portable_libraries_ignore_neighbors_and_refuse_substitutions() {
    use sha2::{Digest, Sha256};
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("surface.dll");
    let digest = Sha256::digest(b"meter").into();
    std::fs::write(&file, b"unrelated").unwrap();
    let cache = root.path().join("cache");
    let open = || unpack(&cache, "surface.dll", digest, b"meter");
    let (path, _) = open().unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"unrelated");
    assert_eq!(std::fs::read(&path).unwrap(), b"meter");
    drop(open().unwrap());
    std::fs::write(&path, b"other").unwrap();
    assert!(open().unwrap_err().contains("another build"));
    assert!(unpack(&cache, "provider.dll", digest, b"damaged").is_err());
}
