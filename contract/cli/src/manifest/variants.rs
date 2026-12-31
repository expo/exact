//! What a build of a variant keeps apart, and the rules of `variants` in `app.json`. The identity
//! itself is [`exact_module_schema::local::variant`], which the readers of native modules share.

use crate::preflight::{segment, Issues};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

pub use exact_module_schema::local::variant::{apply_variant, variant, VARIANT};

/// `name`, or a name of its own for the output of the chosen variant.
pub fn for_variant(name: &str) -> String {
    match variant() {
        Some(variant) => format!("{name}-{variant}"),
        None => name.to_owned(),
    }
}

/// Where the app declares its signed updates: `delivery.json`, or `delivery.<variant>.json`.
pub fn delivery_file(app: &Path) -> PathBuf {
    app.join(match variant() {
        Some(variant) => format!("delivery.{variant}.json"),
        None => "delivery.json".to_owned(),
    })
}

/// An update stream names its domain. A variant with a domain of its own refuses the updates of
/// the app and of every other variant, and they refuse its updates.
pub fn check_delivery_domain(app: &Path, domain: &str) -> Result<(), String> {
    let Some(variant) = variant() else {
        return Ok(());
    };
    let id = super::Manifest::read(app)?.id;
    if domain == id {
        return Ok(());
    }
    Err(format!(
        "delivery.{variant}.json: sign an update root for the domain {id:?}. With {domain:?}, this build and another one could install each other's updates."
    ))
}

/// What the schema cannot say: that no two builds install over each other, and that `env` gives
/// values only to settings of the app.
pub(super) fn check(json: &Value, issues: &mut Issues<'_>) {
    let Some(variants) = json["variants"].as_object() else {
        return;
    };
    let settings: Vec<_> = json["env"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.as_str().or(entry["name"].as_str()))
        .collect();
    let mut names: Vec<_> = [&json["app"]["name"], &json["name"], &json["short_name"]]
        .into_iter()
        .filter_map(|name| name.as_str().map(str::to_owned))
        .collect();
    let mut suffixes = Vec::new();
    for (key, variant) in variants {
        let at = format!("/variants/{}", segment(key));
        // Android ignores the difference between a hyphen and an underscore, a Mac's disk that of
        // letter case.
        let suffix = variant["idSuffix"].as_str().unwrap_or_default();
        let suffix = suffix.to_ascii_lowercase().replace('-', "_");
        if suffixes.contains(&suffix) {
            let why = "Give each variant an idSuffix of its own. Two apps with one id replace each other.";
            issues.add("manifest-value", format!("{at}/idSuffix"), why);
        }
        suffixes.push(suffix);
        let name = variant["name"].as_str().unwrap_or_default();
        if names.iter().any(|other| other.eq_ignore_ascii_case(name)) {
            let why =
                "Give each variant a name of its own. A Mac keeps one app of a name in a folder.";
            issues.add("manifest-value", format!("{at}/name"), why);
        }
        names.push(name.to_owned());
        for setting in variant["env"].as_object().into_iter().flat_map(Map::keys) {
            if !settings.contains(&setting.as_str()) {
                let why = format!("Add {setting:?} to `env` of the app, or remove it here.");
                issues.add(
                    "manifest-value",
                    format!("{at}/env/{}", segment(setting)),
                    why,
                );
            }
        }
    }
}

#[cfg(test)]
#[path = "variants_tests.rs"]
mod tests;
