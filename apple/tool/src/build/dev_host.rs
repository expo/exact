//! Unsigned development host packers (LLP 1242 D1–D2).
use super::*;
use exact_apple_stamp::{
    host_manifest::{sha256_hex, HostPackManifest, SdkMetadata, HOST_MANIFEST_REL_PATH},
    SdkTarget,
};
use module_pack::Kit;

pub(super) fn linked_minimum(build: &str) -> Result<String> {
    let mut versions = build.lines().filter_map(|line| {
        let (field, value) = line.trim().split_once(char::is_whitespace)?;
        (field == "minos").then(|| value.trim())
    });
    let version = versions
        .next()
        .ok_or("missing host LC_BUILD_VERSION minos")?;
    reject_if!(versions.next().is_some() => "ambiguous host LC_BUILD_VERSION minos");
    exact_apple_stamp::plist::validate_apple_version("minos", version)
        .map_err(|err| err.to_string())?;
    Ok(version.to_owned())
}

/// `DTXcode` packs major, minor and patch: Xcode 26.4.1 is `2641`.
pub(super) fn xcode_number(version: &str) -> String {
    let parts: Vec<u32> = version
        .trim()
        .split('.')
        .filter_map(|p| p.parse().ok())
        .collect();
    let part = |i: usize, or| parts.get(i).copied().unwrap_or(or);
    format!("{:02}{}{}", part(0, 16), part(1, 0), part(2, 0))
}

fn detect_sdk_metadata(simulator: bool, executable: &Path) -> Result<SdkMetadata> {
    let (_, platform_name, _) = catalogue::names(simulator);
    let query = |flag: &str| run("xcrun", &strings(&["--sdk", platform_name, flag]));
    let platform_version = query("--show-sdk-version")?;
    let build = query("--show-sdk-build-version")?;
    let load_commands = run(
        "xcrun",
        &strings(&["vtool", "-show-build", &executable.to_string_lossy()]),
    )?;
    let xcode_out = run("xcodebuild", &strings(&["-version"]))?;
    let mut xcode = "1600".to_string();
    let mut xcode_build = "16A242d".to_string();
    for line in xcode_out.lines() {
        if let Some(ver) = line.strip_prefix("Xcode ") {
            xcode = xcode_number(ver);
        } else if let Some(b) = line.strip_prefix("Build version ") {
            xcode_build = b.trim().to_string();
        }
    }
    Ok(SdkMetadata {
        name: format!("{platform_name}{platform_version}"),
        build,
        platform_name: platform_name.into(),
        platform_version,
        minimum_os_version: linked_minimum(&load_commands)?,
        xcode,
        xcode_build,
    })
}

fn validate_commit(commit: &str) -> Result<String> {
    reject_if!(commit.len() != 40 || !commit.bytes().all(|b| b.is_ascii_hexdigit()) =>
        "invalid 40-hex commit {commit:?}");
    Ok(commit.to_ascii_lowercase())
}

fn emit_pack(
    out: &Path,
    commit: &str,
    target: SdkTarget,
    bundle: &Path,
    link_map: &Path,
    kit: Kit,
) -> Result<PathBuf> {
    let commit = validate_commit(commit)?;
    let simulator = target == SdkTarget::Simulator;
    let mut manifest = HostPackManifest::default_for(target);
    manifest.sdk = stage_template(
        out,
        &commit,
        simulator,
        bundle,
        link_map,
        &mut manifest.hosts[0],
    )?;
    if !simulator {
        add_phone(out, &commit, &mut manifest, false)?;
    }
    manifest.commit = commit;
    module_pack::pack(out, &manifest, simulator, kit)?;
    let manifest_path = out.join(HOST_MANIFEST_REL_PATH);
    write_pretty(&manifest_path, &manifest)?;
    Ok(manifest_path)
}

fn stage_template(
    out: &Path,
    commit: &str,
    simulator: bool,
    bundle: &Path,
    link_map: &Path,
    host: &mut exact_apple_stamp::host_manifest::HostTemplate,
) -> Result<SdkMetadata> {
    let bundle_dst = out.join(&host.bundle_dir);
    if bundle_dst.exists() {
        fs::remove_dir_all(&bundle_dst)?;
    }
    resident::copy(bundle, &bundle_dst)?;
    if bundle_dst.join("_CodeSignature").exists() {
        fs::remove_dir_all(bundle_dst.join("_CodeSignature"))?;
    }
    // Strip placeholder per-app payloads; the stamper writes the target app's own plan,
    // development tables, and baked vectors, and `verify-payload` admits only the host
    // Mach-O binary and bundle metadata.
    for placeholder in [
        "hello.plan",
        "hello.sites",
        "hello.selections",
        "vectors.bin",
    ] {
        let p = bundle_dst.join(placeholder);
        if p.is_file() {
            fs::remove_file(&p)?;
        }
    }
    // The local simulator product is ad hoc signed. The signature is also
    // embedded in its Mach-O, independently of the bundle's signature files.
    if simulator {
        run(
            "/usr/bin/codesign",
            &[
                "--remove-signature".into(),
                bundle_dst.join(&host.executable_name).display().to_string(),
            ],
        )?;
    }
    let executable = bundle_dst.join(&host.executable_name);
    let exec_bytes = fs::read(&executable)?;
    host.host_bytes = exec_bytes.len() as u64;
    host.executable_sha256 = sha256_hex(&exec_bytes);
    let link_map = fs::read(link_map)?;
    let base_ledger = ledger::of_link_map(&link_map, host.host_bytes)?;
    let ledger_rel = format!("apple/{}/ledger.json", host.id);
    write_pretty(out.join(&ledger_rel), &base_ledger)?;
    host.ledger_path = Some(ledger_rel);
    host.symbols_id = Some(format!("exact-symbols-{}-{commit}.tar.zst", host.id));
    detect_sdk_metadata(simulator, &executable)
}

/// Packs an unsigned `dev-sim` (`ios-sim-host`, `PLATFORM_IOSSIMULATOR = 7`) directory
/// with `apple/manifest.json`, `apple/dev-sim/Hello.app`, and compact `ledger.json`.
/// A `quick` one is for this machine alone.
pub fn pack_dev_sim(out: &Path, commit: &str, quick: bool) -> Result<PathBuf> {
    simulator_pack(
        out,
        commit,
        if quick { Kit::LocalApp } else { Kit::Published },
    )
}

fn simulator_pack(out: &Path, commit: &str, kit: Kit) -> Result<PathBuf> {
    let mut recipe = prebuilt::Recipe::LIVE;
    recipe.quick = kit != Kit::Published;
    let prepared = prebuilt::prepare_for(recipe, |_| Ok(()))?;
    emit_pack(
        out,
        commit,
        SdkTarget::Simulator,
        &prepared.host.join("Hello.app"),
        &prepared.host.join("link.map"),
        kit,
    )
}

/// The Simulator pack of this checkout. A later launch finds it again until a file of the
/// checkout, a compiler or this program changes. `prepare` runs before a new pack is built.
pub fn checkout_pack(app: &Path, prepare: impl FnOnce() -> Result<()>) -> Result<PathBuf> {
    checkout_selection(app, false, prepare)
}

/// Build only the object the local launcher will link. Published kits carry both.
#[cfg(unix)]
pub fn checkout_selection(
    app: &Path,
    preview: bool,
    prepare: impl FnOnce() -> Result<()>,
) -> Result<PathBuf> {
    let (kind, kit) = if preview {
        ("preview-modules", Kit::LocalPreview)
    } else {
        ("modules", Kit::LocalApp)
    };
    prebuilt::keep(kind, checkout(app), module_pack::verify, |out| {
        prepare()?;
        simulator_pack(out, &revision()?, kit).map(drop)
    })
}

#[cfg(unix)]
fn revision() -> Result<String> {
    run("git", &strings(&["rev-parse", "HEAD"]))
}

#[cfg(unix)]
fn checkout(app: &Path) -> impl Fn() -> Result<String> + '_ {
    move || {
        let key = format!("{}{}", revision()?, linked::checkout_key(app)?);
        Ok(sha256_hex(key.as_bytes()))
    }
}

#[cfg(not(unix))]
pub fn checkout_selection(_: &Path, _: bool, _: impl FnOnce() -> Result<()>) -> Result<PathBuf> {
    Err(catalogue::requires_mac())
}

/// Packs an unsigned `dev-device` (`ios-dev-host`, `PLATFORM_IOS = 2`) directory on
/// `engine/core` (`StyleColumn::Ios`, unconditional `URLSession`, compiled without
/// `-D RESIDENT`) with `apple/manifest.json`, `apple/dev-device/Hello.app`, and `ledger.json`.
pub fn pack_dev_device(out: &Path, commit: &str) -> Result<PathBuf> {
    let product = core_product::build_dev_device()?;
    let host_dir = product
        .bundle
        .parent()
        .ok_or("dev-device bundle has no parent directory")?;
    emit_pack(
        out,
        commit,
        SdkTarget::Device,
        &product.bundle,
        &host_dir.join("link.map"),
        Kit::Published,
    )
}

fn add_phone(
    out: &Path,
    commit: &str,
    manifest: &mut HostPackManifest,
    simulator: bool,
) -> Result<()> {
    let placeholder = tempfile::tempdir()?;
    let source = placeholder.path().join("app.contract");
    fs::write(&source, "component Hello:\n  view:\n    text \"Hello\"\n")?;
    fs::write(
        placeholder.path().join("app.json"),
        r#"{"app":{"name":"Hello","id":"com.exact.hello"},"host":{"ios":{"minimumOS":"17.0"}}}"#,
    )?;
    let product = Options::development(simulator).link_standalone(
        "hello",
        &source,
        BuildAction::PhoneHost,
    )?;
    let map = product.bundle.parent().unwrap().join("link.map");
    let mut host = HostPackManifest::default_for(SdkTarget::Device)
        .hosts
        .remove(0);
    host.id = exact_apple_stamp::host_manifest::PHONE.into();
    host.surface_set.artifact_id = host.id.clone();
    host.bundle_dir = format!("apple/{}/Hello.app", host.id);
    manifest.sdk = stage_template(out, commit, simulator, &product.bundle, &map, &mut host)?;
    manifest.hosts.push(host);
    Ok(())
}

/// The pack of this checkout with the phone template alone, kept as [`checkout_pack`] is. Its
/// Simulator build exercises the same standalone link.
#[cfg(unix)]
pub fn phone_pack(app: &Path, simulator: bool) -> Result<PathBuf> {
    let kind = if simulator { "phone-sim" } else { "phone" };
    prebuilt::keep(
        kind,
        || linked::phone_key(app, simulator),
        module_pack::verify_hosts,
        |out| pack_phone(out, simulator),
    )
}

#[cfg(not(unix))]
pub fn phone_pack(_: &Path, _: bool) -> Result<PathBuf> {
    Err(catalogue::requires_mac())
}

#[cfg(unix)]
fn pack_phone(out: &Path, simulator: bool) -> Result<()> {
    let sdk = if simulator {
        SdkTarget::Simulator
    } else {
        SdkTarget::Device
    };
    let mut manifest = HostPackManifest::default_for(sdk);
    manifest.hosts.clear();
    let commit = revision()?;
    manifest.commit = validate_commit(&commit)?;
    add_phone(out, &commit, &mut manifest, simulator)?;
    write_pretty(out.join(HOST_MANIFEST_REL_PATH), &manifest)?;
    Ok(())
}
