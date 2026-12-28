//! The on-device prompt client and its locked ML Kit libraries (LLP 1133.016).
use super::{libraries::Libraries, maps, push, Result};
use exact_module_schema::{
    local::{self, language_model},
    ModuleSchema, Target,
};
use exact_pkg_notifications as notifications;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path};

pub(super) const ID: &str = language_model::PACKAGE_ID;
pub(super) const PACKAGE: &str = "exact.modules.exact_language_model";
pub(super) const BIND: &str = "com.google.android.apps.aicore.service.BIND_SERVICE";

macro_rules! files {
    ($dir:literal: $($name:literal),*) => {
        [$(($name, include_str!(concat!(
            "../../../../modules/packages/language-model/android/", $dir, $name
        )))),*]
    };
}
// Gradle resolves a single copy of Guava, AndroidX and the transport runtime for the app.
fn project(plan: &exact_plan::Plan) -> [(&'static str, &'static str); 5] {
    let (options, lock) = match (maps::used(plan), push::used(plan)) {
        (false, false) => ("partner=model", files!["prompt/": "gradle.lockfile"]),
        (true, false) => ("partner=maps", files!["prompt/": "maps.lockfile"]),
        (false, true) => ("partner=push", files!["prompt/": "push.lockfile"]),
        (true, true) => ("partner=both", files!["prompt/": "both.lockfile"]),
    };
    let [build, settings, checksums] = files![
        "prompt/": "build.gradle", "settings.gradle", "gradle/verification-metadata.xml"
    ];
    [
        build,
        settings,
        checksums,
        ("gradle.properties", options),
        ("gradle.lockfile", lock[0].1),
    ]
}
const MANIFEST: &str = files!["prompt/": "AndroidManifest.xml"][0].1;
const SOURCES: [(&str, &str); 3] = files!["": "Model.kt", "Availability.kt", "Prompt.kt"];

pub(super) fn provider(plan: &exact_plan::Plan) -> Option<&str> {
    local::provider_ids(plan).find(|id| local::provider_interface(id) == ID)
}

pub(super) fn sources(schema: &ModuleSchema) -> Result<BTreeMap<&str, &'static str>> {
    let mut files = BTreeMap::new();
    for slice in &schema.slices {
        for path in slice
            .adapter_sources(Target::Android)
            .ok_or("Missing ML Kit adapter")?
        {
            let name = path
                .strip_prefix("android/")
                .ok_or("Expected a Kotlin source")?;
            let (_, text) = SOURCES
                .iter()
                .find(|(n, _)| *n == name)
                .ok_or_else(|| format!("Unknown ML Kit source {path}"))?;
            files.insert(name, *text);
        }
    }
    Ok(files)
}

pub(super) fn record(
    plan: &exact_plan::Plan,
    id: &str,
) -> Result<(ModuleSchema, BTreeMap<String, String>)> {
    let schema = language_model::linked(plan, id)?;
    let mut hash = Sha256::new();
    for text in project(plan)
        .map(|(_, text)| text)
        .into_iter()
        .chain([MANIFEST])
        .chain(sources(&schema)?.into_values())
    {
        hash.update(Sha256::digest(text));
    }
    Ok((
        schema,
        [(ID.into(), format!("{:x}", hash.finalize()))].into(),
    ))
}

pub(super) fn link(
    libraries: &mut Libraries,
    plan: &exact_plan::Plan,
    dir: &Path,
    min_sdk: u32,
) -> Result<()> {
    let mut packages = Vec::new();
    if push::used(plan) {
        packages.push((
            notifications::ANDROID_PUSH_MANIFEST,
            Some(notifications::ANDROID_PUSH_NATIVE),
        ));
    }
    if maps::used(plan) {
        packages.push((maps::REVIEWED[0].1, Some(maps::NATIVE)));
    }
    packages.push((MANIFEST, None));
    libraries
        .link_packages(ID, &project(plan), &packages, dir, min_sdk)
        .map_err(|e| format!("The language model links ML Kit with Gradle. {e}"))
}
