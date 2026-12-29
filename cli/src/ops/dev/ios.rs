//! Build simulator bundles for apps with linked Swift providers.
use super::{dev_cache, stamped_bundle_id};
use crate::ops::release;
use exact_apple_stamp::{
    host_manifest::{HostPackManifest, HostPartPin, HOST_MANIFEST_REL_PATH},
    plist::declared_bundle_id,
    stamp::{assemble, StampRequest, StampedProduct, Tools},
    SdkTarget,
};
use exact_apple_tool::{
    build::{actor, app_code, dev_host, module_pack, resident::InteractiveHost},
    sign, Result,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The roster and the simulator archive both build the app's drawing crate.
pub(super) fn drawing_inputs(app: &Path) -> std::result::Result<BTreeSet<PathBuf>, String> {
    use exact_engine_carrier::{drawing_module, query_inputs, Supply};
    let (data, package, _) = drawing_module(app)?;
    query_inputs(
        &data,
        &package,
        &contract::root::checkout(),
        Supply::Checkout,
    )
}

/// The identifier under which this host installs the app. An app linked whole keeps its own.
pub(super) fn bundle_id(app: &Path, host: &InteractiveHost) -> Option<String> {
    if !matches!(host, InteractiveHost::Standalone(_)) {
        return stamped_bundle_id(app);
    }
    let manifest = contract::Manifest::read(app).ok()?;
    declared_bundle_id(&manifest).map(str::to_owned)
}

type InstalledPack = (PathBuf, Option<String>, Option<HostPartPin>);

#[derive(Default)]
pub(super) struct Modules {
    pub(super) installed: Option<InstalledPack>,
    checkout_pack: Option<PathBuf>,
    executable: module_pack::SimulatorLink,
}

impl Modules {
    fn installed_pack(&mut self, app: &Path) -> Result<InstalledPack> {
        if let Some(pack) = &self.installed {
            return Ok(pack.clone());
        }
        let pack = release::installed_host_pack(app, SdkTarget::Simulator, |_| {})?;
        self.installed = Some(pack.clone());
        Ok(pack)
    }

    pub(super) fn split_presenter(&mut self, app: &Path) -> Result<bool> {
        let (pack, _, _) = self.installed_pack(app)?;
        let manifest = HostPackManifest::load_metadata_only(&pack.join(HOST_MANIFEST_REL_PATH))
            .map_err(|e| e.to_string())?;
        Ok(manifest
            .select_template(SdkTarget::Simulator)
            .map_err(|e| e.to_string())?
            .split_presenter)
    }

    /// The bundle for a host that is made for the app, and its identifier.
    pub fn build(
        &mut self,
        host: &InteractiveHost,
        app: &Path,
        out: &Path,
    ) -> Result<(PathBuf, String)> {
        let id = bundle_id(app, host).ok_or("Set app.id in app.json for the simulator build.")?;
        if matches!(host, InteractiveHost::Standalone(_)) {
            // Unlike `out`, this folder stays. The next build reads its last link there.
            let kept = dev_cache(app, "dev-ios").join("standalone");
            let product = actor::link_interactive(app, &kept)?;
            return Ok((product.bundle, product.identifier));
        }
        let product = self.stamp(app, &id, out)?;
        Ok((product.bundle, product.identifier))
    }

    fn stamp(&mut self, app: &Path, id: &str, out: &Path) -> Result<StampedProduct> {
        let sdk = SdkTarget::Simulator;
        let (pack, commit, pin) = if std::env::var_os("EXACT_TOOLCHAIN_ROOT").is_some() {
            self.installed_pack(app)?
        } else {
            // One run keeps its pack. Another run may take it away after an edit of the checkout.
            let kept = self.checkout_pack.take().filter(|pack| pack.is_dir());
            let pack = kept.map_or_else(
                || {
                    dev_host::checkout_pack(app, || {
                        module_pack::check_sources(app)?;
                        eprintln!(
                            "exact dev (iOS): preparing the simulator module SDK from source..."
                        );
                        Ok(())
                    })
                },
                Ok,
            )?;
            self.checkout_pack = Some(pack.clone());
            (pack, None, None)
        };
        let result = assemble(
            &StampRequest {
                app_dir: app,
                host_pack_dir: &pack,
                out_dir: out,
                sdk,
                host_target: release::current_target(),
                host_env: exact_apple_tool::build::resident::simulator_environment(),
                expected_commit: commit.as_deref(),
                allow_unpinned_host_pack: false,
                bundle_id_override: Some(id),
                version_override: None,
                build_number_override: None,
                part_pin: pin.as_ref(),
            },
            |_| {},
            Tools {
                link: Some(&|input| self.executable.link(input)),
                icons: Some(module_pack::stamp_icons),
                prepare_signer: Some(&|_| sign::simulator(true)),
                archive: false,
            },
        )
        .map_err(|e| e.to_string())?;
        Ok(result.product)
    }
}

/// The executable is signed again for every plan. Compare the host build key
/// and every resource outside the publication and its signature.
fn resources(bundle: &Path) -> std::io::Result<Vec<(PathBuf, String)>> {
    let mut files = Vec::new();
    for path in exact_engine_carrier::contents(bundle) {
        let name = path.strip_prefix(bundle).unwrap();
        if path.is_file()
            && !matches!(
                name.to_str(),
                Some(
                    "Hello"
                        | "hello.plan"
                        | "hello.sites"
                        | "hello.selections"
                        | "_CodeSignature/CodeResources"
                )
            )
        {
            files.push((
                name.to_owned(),
                exact_toolchain::digest(&std::fs::read(path)?),
            ));
        }
    }
    Ok(files)
}

#[derive(Clone, Copy)]
pub(super) struct Bundle<'a> {
    path: &'a Path,
    key: &'a str,
}

pub(super) fn bundle(p: &super::Publication) -> Option<Bundle<'_>> {
    Some(Bundle {
        path: &p.bundle,
        key: &p.build().publication.as_ref()?.cache_key,
    })
}

/// Whether `app.rs` or `app.ts` changed between two generations of the same host, so the running
/// simulator process must restart instead of applying the screen plan in place.
pub(super) fn needs_restart(current: Option<Bundle<'_>>, next: Option<Bundle<'_>>) -> bool {
    let (Some(current), Some(next)) = (current, next) else {
        return false;
    };
    if current.key != next.key {
        return false;
    }
    [app_code::IOS_BUNDLED, "app.ibc"].iter().any(|name| {
        std::fs::read(current.path.join(name)).ok() != std::fs::read(next.path.join(name)).ok()
    })
}

/// Digest of every app input except `app.rs`, so a pure `app.rs` edit can swap
/// `Frameworks/AppCode.dylib` in the installed simulator bundle without reinstalling `Hello.app`.
pub(super) fn non_code_digest(app: &Path) -> Option<String> {
    let mut entries = Vec::new();
    collect_non_code(app, app, &mut entries)?;
    if app.join("app.ts").is_file() {
        for path in exact_js_ts_build::calls::watch_inputs(app) {
            if path.is_file() && !path.starts_with(app) {
                entries.push((
                    path.clone(),
                    exact_toolchain::digest(&std::fs::read(&path).ok()?),
                ));
            }
        }
    }
    entries.sort_unstable();
    Some(exact_toolchain::digest(format!("{entries:?}").as_bytes()))
}

fn collect_non_code(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, String)>) -> Option<()> {
    for entry in std::fs::read_dir(dir).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name();
        let text = name.to_string_lossy();
        if text.starts_with('.') || matches!(text.as_ref(), "target" | "node_modules") {
            continue;
        }
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path).ok()?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_non_code(root, &path, out)?;
        } else if meta.is_file() && !text.ends_with(".log") {
            let rel = path.strip_prefix(root).ok()?.to_owned();
            if rel == Path::new("app.rs") {
                continue;
            }
            out.push((rel, exact_toolchain::digest(&std::fs::read(&path).ok()?)));
        }
    }
    Some(())
}

/// Atomically replaces `Frameworks/AppCode.dylib` inside an installed simulator `.app` bundle.
pub(super) fn replace_dylib(compiled: &Path, bundle: &Path) -> Result<()> {
    let target = bundle.join(app_code::IOS_BUNDLED);
    let parent = target.parent().ok_or("missing Frameworks folder")?;
    std::fs::create_dir_all(parent)?;
    let staged = parent.join(format!("AppCode.dylib.tmp.{}", std::process::id()));
    std::fs::copy(compiled, &staged)?;
    std::fs::rename(&staged, &target)?;
    Ok(())
}

/// Reads the running session's current URL from the edit socket before an `app.rs` restart.
#[cfg(unix)]
pub(super) fn current_url(dir: &Path) -> Option<String> {
    use std::{
        io::{BufRead, BufReader, Write},
        os::unix::net::UnixStream,
        time::Duration,
    };
    let mut socket = UnixStream::connect(dir.join("edit")).ok()?;
    let timeout = Some(Duration::from_secs(2));
    socket.set_read_timeout(timeout).ok()?;
    socket.set_write_timeout(timeout).ok()?;
    socket.write_all(&0u32.to_be_bytes()).ok()?;
    let mut reply = String::new();
    BufReader::new(socket).read_line(&mut reply).ok()?;
    let raw = serde_json::from_str::<serde_json::Value>(&reply).ok()?["url"]
        .as_str()?
        .trim()
        .to_owned();
    if raw.is_empty() {
        return None;
    }
    if raw.contains("://") {
        Some(raw)
    } else if raw.starts_with('/') {
        Some(format!("exact3://{raw}"))
    } else {
        Some(format!("exact3:///{raw}"))
    }
}

#[cfg(not(unix))]
pub(super) fn current_url(_: &Path) -> Option<String> {
    None
}

pub(super) fn publish(
    dir: &Path,
    current: Option<Bundle<'_>>,
    next: Option<Bundle<'_>>,
    running: &mut Option<String>,
    built: Option<String>,
) -> Result<()> {
    let (Some(current), Some(next)) = (current, next) else {
        return Err("This edit needs a different host.".into());
    };
    if current.key != next.key || resources(current.path)? != resources(next.path)? {
        return Err("The host or its resources changed.".into());
    }
    let bytes = std::fs::read(next.path.join("hello.plan"))?;
    send_edit(dir, &bytes)?;
    *running = built;
    Ok(())
}

#[cfg(unix)]
fn send_edit(dir: &Path, bytes: &[u8]) -> Result<()> {
    use std::{
        io::{BufRead, BufReader, Write},
        os::unix::net::UnixStream,
        time::Duration,
    };
    if bytes.len() > 2_097_152 {
        return Err("The plan exceeds the 2 MiB live edit limit.".into());
    }
    // simctl returns a PID before UIKit has opened the first scene.
    let until = std::time::Instant::now() + Duration::from_secs(10);
    let mut socket = loop {
        match UnixStream::connect(dir.join("edit")) {
            Ok(socket) => break socket,
            Err(e)
                if e.kind() == std::io::ErrorKind::NotFound
                    && std::time::Instant::now() < until =>
            {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(e.into()),
        }
    };
    let timeout = Some(Duration::from_secs(10));
    socket.set_read_timeout(timeout)?;
    socket.set_write_timeout(timeout)?;
    socket.write_all(&(bytes.len() as u32).to_be_bytes())?;
    socket.write_all(bytes)?;
    let mut reply = String::new();
    BufReader::new(socket).read_line(&mut reply)?;
    if !reply.ends_with('\n') {
        return Err("The simulator closed the connection before completing its reply.".into());
    }
    if serde_json::from_str::<serde_json::Value>(&reply)?["applied"] != true {
        return Err("The running session kept its frame. This edit requires a rebuild.".into());
    }
    Ok(())
}

#[cfg(not(unix))]
fn send_edit(_: &Path, _: &[u8]) -> Result<()> {
    Err("Simulator edits require macOS.".into())
}

#[cfg(unix)]
#[test]
fn ios_publish_changes_the_running_build_only_after_a_complete_reply() {
    use std::{
        fs,
        io::{Read, Write},
        os::unix::net::UnixListener,
    };

    let temp = tempfile::tempdir_in("/tmp").unwrap();
    let dir = temp.path();
    let listener = UnixListener::bind(dir.join("edit")).unwrap();
    let base = dir.join("base");
    let next = dir.join("next");
    fs::create_dir(&base).unwrap();
    fs::create_dir(&next).unwrap();
    let plan = next.join("hello.plan");
    let mut running = Some("first".to_owned());
    let save = |running: &mut Option<String>, key, name: &str| {
        publish(
            dir,
            Some(Bundle {
                path: &base,
                key: "core",
            }),
            Some(Bundle { path: &next, key }),
            running,
            Some(name.to_owned()),
        )
    };
    assert!(save(&mut running, "other", "second")
        .unwrap_err()
        .to_string()
        .contains("host"));
    fs::write(next.join("image"), "changed").unwrap();
    assert!(save(&mut running, "core", "second")
        .unwrap_err()
        .to_string()
        .contains("resources"));
    fs::write(base.join("image"), "changed").unwrap();
    fs::File::create(&plan).unwrap().set_len(2_097_153).unwrap();
    assert!(save(&mut running, "core", "second")
        .unwrap_err()
        .to_string()
        .contains("2 MiB"));
    for (name, reply, success) in [
        ("second", "{\"applied\":true}", false),
        ("second", "{\"applied\":false}\n", false),
        ("second", "{\"applied\":true}\n", true),
        ("first", "{\"applied\":true}\n", true),
    ] {
        fs::write(&plan, name).unwrap();
        let previous = running.clone();
        let result = std::thread::scope(|scope| {
            scope.spawn(|| {
                let (mut client, _) = listener.accept().unwrap();
                let mut frame = vec![0; 4 + name.len()];
                client.read_exact(&mut frame).unwrap();
                assert_eq!(frame[..4], (name.len() as u32).to_be_bytes());
                assert_eq!(&frame[4..], name.as_bytes());
                client.write_all(reply.as_bytes()).unwrap();
            });
            save(&mut running, "core", name)
        });
        assert_eq!(result.is_ok(), success);
        assert_eq!(
            running,
            if success {
                Some(name.to_owned())
            } else {
                previous
            }
        );
    }
}

#[cfg(unix)]
#[test]
fn ios_app_code_restart_reads_the_running_url_over_the_edit_socket() {
    use std::{
        fs,
        io::{Read, Write},
        os::unix::net::UnixListener,
    };

    let temp = tempfile::tempdir_in("/tmp").unwrap();
    let dir = temp.path();
    let base = dir.join("base");
    let next = dir.join("next");
    fs::create_dir_all(base.join("Frameworks")).unwrap();
    fs::create_dir_all(next.join("Frameworks")).unwrap();
    fs::write(base.join(app_code::IOS_BUNDLED), b"v1").unwrap();
    fs::write(next.join(app_code::IOS_BUNDLED), b"v1").unwrap();
    let b = Bundle {
        path: &base,
        key: "core",
    };
    let n = Bundle {
        path: &next,
        key: "core",
    };
    assert!(!needs_restart(Some(Bundle { ..b }), Some(Bundle { ..n })));
    fs::write(next.join(app_code::IOS_BUNDLED), b"v2").unwrap();
    assert!(needs_restart(Some(b), Some(n)));

    let listener = UnixListener::bind(dir.join("edit")).unwrap();
    let url = std::thread::scope(|scope| {
        scope.spawn(|| {
            let (mut client, _) = listener.accept().unwrap();
            let mut header = [0u8; 4];
            client.read_exact(&mut header).unwrap();
            assert_eq!(header, [0, 0, 0, 0]);
            client.write_all(b"{\"url\":\"/notes/42\"}\n").unwrap();
        });
        current_url(dir)
    });
    assert_eq!(url.as_deref(), Some("exact3:///notes/42"));

    let app = dir.join("app");
    fs::create_dir(&app).unwrap();
    fs::write(
        app.join("app.contract"),
        "component App:\n  view:\n    text \"a\"\n",
    )
    .unwrap();
    fs::write(app.join("app.rs"), "v1").unwrap();
    let d1 = non_code_digest(&app).unwrap();
    fs::write(app.join("app.rs"), "v2").unwrap();
    assert_eq!(non_code_digest(&app).unwrap(), d1);
    fs::write(
        app.join("app.contract"),
        "component App:\n  view:\n    text \"b\"\n",
    )
    .unwrap();
    assert_ne!(non_code_digest(&app).unwrap(), d1);

    let dylib = dir.join("compiled.dylib");
    fs::write(&dylib, b"new-bytes").unwrap();
    replace_dylib(&dylib, &base).unwrap();
    assert_eq!(
        fs::read(base.join(app_code::IOS_BUNDLED)).unwrap(),
        b"new-bytes"
    );
}
