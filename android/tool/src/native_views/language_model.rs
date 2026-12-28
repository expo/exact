//! The on-device prompt client and its locked ML Kit libraries (LLP 1133.016).
use super::{libraries::Libraries, Result};
use exact_module_schema::{
    local::{self, language_model},
    ModuleSchema, Target,
};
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
const PROJECT: [(&str, &str); 4] = files![
    "prompt/": "build.gradle", "settings.gradle", "gradle.lockfile", "gradle/verification-metadata.xml"
];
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
    for text in PROJECT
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

pub(super) fn link(libraries: &mut Libraries, dir: &Path, min_sdk: u32) -> Result<()> {
    libraries
        .link_package(ID, &PROJECT, MANIFEST, None, dir, min_sdk)
        .map_err(|e| format!("The language model links ML Kit with Gradle. {e}"))
}
