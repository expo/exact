//! What an app's `delivery.json` adds to its APK (LLP 1172.014; LLP 1193 D1; P9).
//!
//! Without the file the APK takes exactly the inputs it always took, under Hello's ledger row.
//! With it the build validates the bootstrap against the wall clock, compiles
//! `ExactDelivery.java` beside the Activity, links the native library with
//! `--features delivery`, stores the file, and measures the APK against the delivery row.

use crate::build::io;
use crate::{Product, Result};
use exact_delivery::DeliveryBootstrap;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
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
pub(crate) const PLAN_FILES: [&str; 2] = ["app.plan", "app.ibc"];

/// Writes what a hybrid APK holds for signed updates (LLP 1030.006): `delivery.json`, checked
/// against the wall clock, and `delivery-assets.json` with the digest of each embedded file an
/// update can replace. `facts` are the build's `name=value` answers, set when not empty or 0.
pub fn stage_delivery(app: &Path, assets: &Path, facts: &[&str]) -> Result<()> {
    let source = app.join("delivery.json");
    let fact = |name: &str| {
        let value = facts
            .iter()
            .find_map(|f| f.strip_prefix(name)?.strip_prefix('='));
        value.map(|value| !matches!(value, "" | "0"))
    };
    let unsupported = [
        ("open-url", "openURL"),
        ("world", "a world"),
        ("launch-requests", "requests that start at launch"),
    ];
    for (name, what) in unsupported {
        let set = fact(name).ok_or_else(|| format!("stage-delivery needs {name}=<value>"))?;
        if set {
            return Err(format!(
                "Android cannot update an app with {what} yet. Remove {} to build it without signed updates.",
                source.display()
            ));
        }
    }
    let bootstrap = read(&source)?;
    if bootstrap.target != "android-arm64" {
        return Err(format!(
            "{} is for {:?}. Sign one with target \"android-arm64\" for this APK.",
            source.display(),
            bootstrap.target
        ));
    }
    if !bootstrap.origin.starts_with("https:") && fact("cleartext") != Some(true) {
        return Err(format!(
            "{} has the local origin {}, which Android refuses in a release. Use https, or pass --allow-cleartext for local testing.",
            source.display(),
            bootstrap.origin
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
    let store = |name: &str, body: serde_json::Result<Vec<u8>>| {
        let body = body.map_err(|error| format!("serialize {name}: {error}"))?;
        io(fs::write(assets.join(name), body), "store delivery files")
    };
    store("delivery.json", serde_json::to_vec(&bootstrap))?;
    store("delivery-assets.json", serde_json::to_vec(&embedded))
}
