//! What an app's `delivery.json` adds to its APK (LLP 1172.014; LLP 1193 D1; P9).
//!
//! Without the file the APK takes exactly the inputs it always took, under Hello's ledger row.
//! With it the build validates the bootstrap against the wall clock, compiles
//! `ExactDelivery.java` beside the Activity, links the native library with
//! `--features delivery`, stores the file, and measures the APK against the delivery row.

use crate::build::io;
use crate::{Product, Result};
use exact_delivery::{encode_hex, DeliveryBootstrap, ANDROID_HOST, ANDROID_PLAN};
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

pub(crate) fn read(path: &Path) -> Result<DeliveryBootstrap> {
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

/// The version of what a plan and its bytecode call in the installed library.
const RUNTIME_ABI: u32 = 1;

/// The files of a hybrid APK that one plan determines. An update replaces them together.
pub(crate) const PLAN_FILES: [&str; 3] = ["app.plan", "app.ibc", "vectors.bin"];

/// Digests of the embedded files that an update can replace.
pub(crate) const EMBEDDED: &str = "assets/delivery-assets.json";

/// Identifies an APK by its bootstrap, code, libraries and assets, each file by its path in the
/// APK and the SHA-256 of its content, which compression does not change. A device that finds
/// another identity drops the updates it took for the APK before.
pub(crate) fn apk_id<'a>(
    bootstrap: &DeliveryBootstrap,
    files: impl Iterator<Item = (&'a str, [u8; 32])>,
) -> String {
    let bootstrap = DeliveryBootstrap {
        embedded_bundle_id: None,
        ..bootstrap.clone()
    };
    let files: BTreeMap<_, _> = files
        .filter(|(name, _)| {
            let content = ["assets/", "lib/", "classes"].map(|start| name.starts_with(start));
            content.contains(&true) && ![ASSET, EMBEDDED].contains(name)
        })
        .collect();
    let mut id = Sha256::new();
    id.update(serde_json::to_vec(&bootstrap).expect("a bootstrap is JSON"));
    for (name, digest) in files {
        id.update(format!("{name}\0"));
        id.update(digest);
    }
    encode_hex(id.finalize().into())
}

/// Writes what a hybrid APK holds for signed updates (LLP 1030.006): `delivery.json`, checked
/// against the wall clock, with the identity of the APK and the host features it links; and
/// `delivery-assets.json` with the digest of each embedded file an update can replace.
///
/// `stage` holds the APK's `assets`, `lib` and `dex`. `facts` has the build's `name=value`
/// answers, one per line, and `modules` the sources it generated for the app's modules.
pub fn stage_delivery(app: &Path, stage: &Path, facts: &Path, modules: &Path) -> Result<()> {
    let source = app.join("delivery.json");
    let assets = &stage.join("assets");
    let facts = io(fs::read_to_string(facts), "read the build's facts")?;
    let mut facts: BTreeMap<&str, &str> = facts.lines().filter_map(|l| l.split_once('=')).collect();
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
        (
            assets.join("launch.exls").exists(),
            "requests that start at launch",
        ),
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
    let built = (exact_plan::FORMAT_VERSION, RUNTIME_ABI);
    if (bootstrap.plan_format, bootstrap.runtime_abi) != built {
        return Err(format!(
            "{} is for plan format {} and runtime ABI {}. Sign one for plan format {} and runtime ABI {}, which this build has.",
            source.display(),
            bootstrap.plan_format,
            bootstrap.runtime_abi,
            built.0,
            built.1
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
    let plan = encode_hex(plan.sha256);
    linked.insert(ANDROID_HOST.into());
    linked.insert(format!("{ANDROID_PLAN}{plan}"));
    // The engine reads the plans of a compiler with its own schema and no others.
    let schema = (exact_plan::FORMAT_DIGEST, exact_schema::SCHEMA_DIGEST);
    linked.insert(format!(
        "{ANDROID_HOST}.schema:{:016x}{:016x}",
        schema.0, schema.1
    ));
    linked.extend(features(assets, &facts, modules)?);
    let mut packaged = BTreeMap::new();
    for (folder, prefix) in [("assets", "assets/"), ("lib", "lib/"), ("dex", "")] {
        for (name, path) in files(&stage.join(folder))? {
            let bytes = io(fs::read(path), "read a packaged file")?;
            packaged.insert(format!("{prefix}{name}"), Sha256::digest(bytes).into());
        }
    }
    let packaged = packaged.iter().map(|(name, digest)| (&**name, *digest));
    bootstrap.embedded_bundle_id = Some(apk_id(&bootstrap, packaged));
    let store = |name: &str, body: serde_json::Result<Vec<u8>>| {
        let body = body.map_err(|error| format!("serialize {name}: {error}"))?;
        io(fs::write(assets.join(name), body), "store delivery files")
    };
    store("delivery.json", serde_json::to_vec(&bootstrap))?;
    store("delivery-assets.json", serde_json::to_vec(&embedded))
}

/// What this APK links and an update cannot bring (LLP 1172.014 E7): each host feature, with
/// the value the build compiled in if it has one, the manifest, the sources generated for
/// the app's modules, account and links, and each bundled image, font and video.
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
        let digest = encode_hex(Sha256::digest(bytes).into());
        digest[..16].to_owned()
    };
    let digest = |path: &PathBuf| -> Result<String> {
        io(fs::read(path), "read a packaged file").map(|bytes| short(&bytes))
    };
    let mut sources = files(modules)?;
    if let Some(manifest) = sources.remove("AndroidManifest.xml") {
        linked.insert(format!("{ANDROID_HOST}.manifest:{}", digest(&manifest)?));
    }
    sources.retain(|name, _| [".kt", ".json"].iter().any(|kind| name.ends_with(kind)));
    let code: Result<String> = sources
        .iter()
        .map(|(name, path)| Ok(format!("{name} {}\n", digest(path)?)))
        .collect();
    if !sources.is_empty() {
        linked.insert(format!(
            "{ANDROID_HOST}.modules:{}",
            short(code?.as_bytes())
        ));
    }
    let mut bundled = files(&assets.join("app_assets"))?;
    // Font stacks name the bundled fonts, so they stay with them.
    let stacks = assets.join("font-stacks.json");
    if stacks.is_file() {
        bundled.insert("font-stacks.json".into(), stacks);
    }
    for (name, path) in bundled {
        linked.insert(format!(
            "{ANDROID_HOST}.file:assets/{name}#{}",
            digest(&path)?
        ));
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
