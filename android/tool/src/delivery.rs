//! What an app's `delivery.json` adds to its APK (LLP 1172.014; LLP 1193 D1; P9).
//!
//! Without the file the APK takes exactly the inputs it always took, under Hello's ledger row.
//! With it the build validates the bootstrap against the wall clock, compiles
//! `ExactDelivery.java` beside the Activity, links the native library with
//! `--features delivery`, stores the file, and measures the APK against the delivery row.

use crate::build::io;
use crate::{Product, Result};
use exact_delivery::{DeliveryBootstrap, ANDROID_HOST, ANDROID_PLAN};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Where the validated bootstrap is stored in the APK.
pub(crate) const ASSET: &str = "assets/delivery.json";
pub(crate) const JAVA: &str = "android/session/java/dev/exact/core/ExactDelivery.java";
/// The Cargo feature of `exact-android-hello` that links the delivery entry points.
pub(crate) const FEATURE: &str = "delivery";

/// What an opted-in Hello adds to its APK.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Delivery {
    /// The Java source compiled with the Activity.
    pub java: PathBuf,
    /// The canonical validated `delivery.json`, stored at [`ASSET`].
    pub bootstrap: Vec<u8>,
}

/// Reads what `product` takes from `app_dir`'s `delivery.json`. Only Hello carries a native
/// library, so only Hello reads it; an unreadable, malformed, forged or expired file is
/// refused with its fix.
pub(crate) fn inputs(
    workspace: &Path,
    product: Product,
    app_dir: &Path,
) -> Result<Option<Delivery>> {
    let path = app_dir.join("delivery.json");
    if matches!(product, Product::Reference) || !path.is_file() {
        return Ok(None);
    }
    let bootstrap = read(&path)?;
    let bootstrap = serde_json::to_vec(&bootstrap)
        .map_err(|error| format!("serialize {}: {error}", path.display()))?;
    Ok(Some(Delivery {
        java: workspace.join(JAVA),
        bootstrap,
    }))
}

fn read(path: &Path) -> Result<DeliveryBootstrap> {
    let raw = fs::read(path).map_err(|error| {
        format!(
            "read {}: {error}; supply a readable delivery.json",
            path.display()
        )
    })?;
    let (bootstrap, _) = DeliveryBootstrap::parse_and_validate(&raw).map_err(|error| {
        format!(
            "invalid {}: {error}; fix the signed root or delivery.json fields",
            path.display()
        )
    })?;
    Ok(bootstrap)
}

/// The files of a hybrid APK that one plan determines. An update replaces them together.
pub(crate) const PLAN_FILES: [&str; 3] = ["app.plan", "app.ibc", "vectors.bin"];

/// Writes what a hybrid APK holds for signed updates (LLP 1030.006): `delivery.json`, checked
/// against the wall clock, with the host features this build links; and `delivery-assets.json`
/// with the digest of each embedded file an update can replace.
///
/// `facts` has the build's `name=value` answers, one per line, and `modules` the sources it
/// generated for the app's modules.
pub fn stage_delivery(app: &Path, assets: &Path, facts: &Path, modules: &Path) -> Result<()> {
    let source = app.join("delivery.json");
    let facts = io(fs::read_to_string(facts), "read the build's facts")?;
    let mut facts: BTreeMap<&str, &str> =
        facts.lines().filter_map(|l| l.split_once('=')).collect();
    let mut fact = |name: &str| {
        facts
            .remove(name)
            .map(|value| !matches!(value, "" | "0"))
            .ok_or_else(|| format!("stage-delivery needs {name}=<value>"))
    };
    let cleartext = fact("cleartext")?;
    let unsupported = [
        (fact("open-url")?, "openURL"),
        (fact("world")?, "a world"),
        (assets.join("launch.exls").exists(), "requests that start at launch"),
    ];
    if let Some((_, what)) = unsupported.iter().find(|(used, _)| *used) {
        return Err(format!(
            "Android cannot update an app with {what} yet. Remove {} to build it without signed updates.",
            source.display()
        ));
    }
    let mut bootstrap = read(&source)?;
    if bootstrap.target != "android-arm64" {
        return Err(format!(
            "{} is for {:?}. Sign one with target \"android-arm64\" for this APK.",
            source.display(),
            bootstrap.target
        ));
    }
    if !bootstrap.origin.starts_with("https:") && !cleartext {
        return Err(format!(
            "{} has the local origin {}, which Android refuses in a release. Use https, or pass --allow-cleartext for local testing.",
            source.display(),
            bootstrap.origin
        ));
    }
    let linked = &mut bootstrap.linked_capabilities;
    if linked.iter().any(|name| name.starts_with("host.")) {
        return Err(format!(
            "{} cannot declare host capabilities. The build records the ones it links.",
            source.display()
        ));
    }
    let mut embedded = BTreeMap::new();
    for name in PLAN_FILES {
        let path = assets.join(name);
        if path.is_file() {
            let bytes = io(fs::read(path), "read an embedded file")?;
            let blob = exact_delivery::Blob {
                sha256: Sha256::digest(&bytes).into(),
                bytes: bytes.len() as u64,
            };
            embedded.insert(name, blob);
        }
    }
    let plan = embedded.get("app.plan").ok_or("the APK has no app.plan")?;
    let plan = exact_delivery::encode_hex(plan.sha256);
    linked.insert(ANDROID_HOST.into());
    linked.insert(format!("{ANDROID_PLAN}{plan}"));
    linked.extend(features(assets, &facts, modules)?);
    let store = |name: &str, body: serde_json::Result<Vec<u8>>| {
        let body = body.map_err(|error| format!("serialize {name}: {error}"))?;
        io(fs::write(assets.join(name), body), "store delivery files")
    };
    store("delivery.json", serde_json::to_vec(&bootstrap))?;
    store("delivery-assets.json", serde_json::to_vec(&embedded))
}

/// What this APK links and an update cannot bring (LLP 1172.014 E7): each host feature, with
/// the value the build compiled in if it has one, the manifest, the code of the app's modules,
/// and each bundled image, font and video.
fn features(
    assets: &Path,
    facts: &BTreeMap<&str, &str>,
    modules: &Path,
) -> Result<BTreeSet<String>> {
    let mut linked = BTreeSet::new();
    for (name, value) in facts {
        let name = name.replace('_', "-");
        match *value {
            "" | "0" => false,
            "1" => linked.insert(format!("{ANDROID_HOST}.{name}")),
            value => linked.insert(format!("{ANDROID_HOST}.{name}:{value}")),
        };
    }
    let short = |bytes: &[u8]| {
        let digest = exact_delivery::encode_hex(Sha256::digest(bytes).into());
        digest[..16].to_owned()
    };
    let digest = |path: &PathBuf| -> Result<String> {
        io(fs::read(path), "read a packaged file").map(|bytes| short(&bytes))
    };
    let mut sources = files(modules)?;
    if let Some(manifest) = sources.remove("AndroidManifest.xml") {
        linked.insert(format!("{ANDROID_HOST}.manifest:{}", digest(&manifest)?));
    }
    sources.retain(|name, _| name.ends_with(".kt") || name.ends_with(".json"));
    let code: Result<String> = sources
        .iter()
        .map(|(name, path)| Ok(format!("{name} {}\n", digest(path)?)))
        .collect();
    if !sources.is_empty() {
        linked.insert(format!("{ANDROID_HOST}.modules:{}", short(code?.as_bytes())));
    }
    let mut bundled = files(&assets.join("app_assets"))?;
    // Font stacks name the bundled fonts, so they stay with them.
    let stacks = assets.join("font-stacks.json");
    if stacks.is_file() {
        bundled.insert("font-stacks.json".into(), stacks);
    }
    for (name, path) in bundled {
        linked.insert(format!("{ANDROID_HOST}.file:assets/{name}#{}", digest(&path)?));
    }
    Ok(linked)
}

/// Every file under `root`, by its path from there.
fn files(root: &Path) -> Result<BTreeMap<String, PathBuf>> {
    let mut found = BTreeMap::new();
    let mut folders = vec![root.to_owned()];
    while let Some(folder) = folders.pop().filter(|folder| folder.is_dir()) {
        for entry in io(fs::read_dir(folder), "list files")? {
            let path = io(entry, "list files")?.path();
            if path.is_dir() {
                folders.push(path);
            } else if let Ok(name) = path.strip_prefix(root) {
                let name = name.to_string_lossy().replace('\\', "/");
                found.insert(name, path);
            }
        }
    }
    Ok(found)
}
