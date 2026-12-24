//! What signed updates add to a hybrid APK, and that no other APK has any of it (LLP 1030.006).

use super::{check_platform_needed, verify, HashSet, HybridTools, Result};
use crate::delivery::PLAN_FILES;
use exact_delivery::{encode_hex, Blob, DeliveryBootstrap, ANDROID_HOST, ANDROID_PLAN};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub(super) const BOOTSTRAP: &str = "assets/delivery.json";
pub(super) const EMBEDDED: &str = "assets/delivery-assets.json";
pub(super) const LIB: &str = "lib/arm64-v8a/libexact_delivery.so";
const APPLICATION: &str = "exact.android.ExactDeliveryApplication";
const NATIVE: &str = "exact.android.DeliveryNative";
const METHODS: [&str; 11] = [
    "activate", "blob", "boot", "crashed", "files", "healthy", "open", "refuse", "shown", "stage", "status",
];

pub(super) struct Apk<'a> {
    pub expected: bool,
    pub allow_cleartext: bool,
    pub entry: &'a dyn Fn(&str) -> Option<&'a [u8]>,
    pub dex: &'a HashSet<String>,
    pub tree: &'a str,
}

pub(super) fn check(apk: &Apk<'_>, tools: &dyn HybridTools) -> Result<()> {
    let application = verify::attribute(apk.tree, "      E: application ", "name(0x01010003)");
    let runs = application
        .into_iter()
        .flatten()
        .any(|name| verify::quoted(name) == Some(APPLICATION));
    if !apk.expected {
        let class = [NATIVE, APPLICATION]
            .into_iter()
            .find(|c| apk.dex.contains(*c));
        reject_if!(runs || class.is_some() =>
            "APK without delivery.json has {} (violates P9)", class.unwrap_or(APPLICATION));
        return Ok(());
    }
    reject_if!(!runs => "AndroidManifest.xml must name {APPLICATION} for signed updates");
    for class in [NATIVE, APPLICATION] {
        reject_if!(!apk.dex.contains(class) => "signed updates need DEX class {class}");
    }
    let entry = |name: &str| {
        (apk.entry)(name).ok_or_else(|| format!("signed updates need {name}; rebuild the APK"))
    };
    let library = entry(LIB)?;
    check_platform_needed(LIB, &tools.needed(LIB, library)?)?;
    let exports = tools.exported(LIB, library)?;
    let mut exports: Vec<_> = verify::export_names(&exports).collect();
    exports.sort_unstable();
    let methods = METHODS.map(|name| format!("Java_exact_android_DeliveryNative_{name}"));
    reject_if!(exports != methods => "{LIB} exports {exports:?}, expected {methods:?}");

    let (bootstrap, _) = DeliveryBootstrap::parse_for_launch(entry(BOOTSTRAP)?)
        .map_err(|error| format!("{BOOTSTRAP}: {error}"))?;
    reject_if!(!apk.allow_cleartext && !bootstrap.origin.starts_with("https:") =>
        "release hybrid APK takes updates from {}; use https", bootstrap.origin);
    let embedded: BTreeMap<String, Blob> =
        serde_json::from_slice(entry(EMBEDDED)?).map_err(|error| format!("{EMBEDDED}: {error}"))?;
    let mut packaged = BTreeMap::new();
    for name in PLAN_FILES {
        if let Some(bytes) = (apk.entry)(&format!("assets/{name}")) {
            let blob = Blob {
                sha256: Sha256::digest(bytes).into(),
                bytes: bytes.len() as u64,
            };
            packaged.insert(name.to_owned(), blob);
        }
    }
    reject_if!(embedded != packaged =>
        "{EMBEDDED} does not name the packaged plan files; rebuild the APK");
    let plan = embedded.get("app.plan").map(|plan| encode_hex(plan.sha256));
    let plan = format!("{ANDROID_PLAN}{}", plan.unwrap_or_default());
    let linked = &bootstrap.linked_capabilities;
    reject_if!(!linked.contains(ANDROID_HOST) || !linked.contains(&plan) =>
        "{BOOTSTRAP} does not list the host features of the packaged plan; rebuild the APK");
    Ok(())
}

#[cfg(test)]
mod tests;
