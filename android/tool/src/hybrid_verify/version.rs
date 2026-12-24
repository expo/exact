use super::HybridVerifyOptions;
use crate::{verify, Result};
use contract::Manifest;
use std::env;

/// Only the final field, the label, may contain colons or line breaks.
pub fn hybrid_settings(app: &std::path::Path, play: bool) -> Result<String> {
    let manifest = Manifest::read(app)?;
    let package = super::hybrid_package(&manifest.json)?;
    let label = if manifest.declared {
        &manifest.name
    } else {
        "Exact"
    };
    let version = if play {
        None
    } else {
        HybridVerifyOptions::default()
            .with_version_env()?
            .apk_version(&manifest)?
    };
    let fields = version.map_or_else(|| ":".into(), |v| format!("{}:{}", v.code, v.name));
    Ok(format!("{package}:{fields}:{label}"))
}

pub(super) struct ApkVersion {
    pub(super) code: u32,
    pub(super) name: String,
}

impl HybridVerifyOptions {
    pub(super) fn with_version_env(self) -> Result<Self> {
        let setting = |key| match env::var(key) {
            Ok(value) => Ok(Some(value)),
            Err(env::VarError::NotPresent) => Ok(None),
            Err(_) => Err(format!("Set {key} to a UTF-8 string.")),
        };
        Ok(Self {
            version_override: setting("EXACT_VERSION")?,
            build_number_override: setting("EXACT_BUILD_NUMBER")?,
            ..self
        })
    }

    pub(super) fn apk_version(&self, manifest: &Manifest) -> Result<Option<ApkVersion>> {
        let version = self.version_override.as_deref();
        let build = self.build_number_override.as_deref();
        if let Some(value) = version {
            reject_if!(!Manifest::valid_version(value) =>
                "Set EXACT_VERSION to a numeric version with one to three parts.");
        }
        let name = version.or(manifest.version());
        let build = build.or(manifest.build_number("android"));
        if name.is_none() && build.is_none() {
            return Ok(None);
        }
        let raw = build.unwrap_or("1");
        let code = raw
            .parse::<u32>()
            .ok()
            .filter(|n| (1..=2_100_000_000).contains(n) && n.to_string() == raw)
            .ok_or("Set EXACT_BUILD_NUMBER, host.android.buildNumber or app.buildNumber to a decimal string from 1 to 2100000000 without leading zeros.")?;
        Ok(Some(ApkVersion {
            code,
            name: name.unwrap_or_default().to_owned(),
        }))
    }
}

impl ApkVersion {
    pub(super) fn verify(&self, tree: &str) -> Result<()> {
        let values = |key| verify::attribute(tree, "  E: manifest ", key);
        let names = values("versionName(0x0101021c)");
        let name_matches = match names.as_deref() {
            Some([]) => self.name.is_empty(),
            Some([value]) => verify::quoted(value) == Some(self.name.as_str()),
            _ => false,
        };
        // Badging omits the high word of Android's installed longVersionCode.
        let code = self.code.to_string();
        let major = values("versionCodeMajor(0x01010576)");
        reject_if!(!name_matches
            || !matches!(major.as_deref(), Some([] | ["0"]))
            || values("versionCode(0x0101021b)") != Some(vec![code.as_str()]) =>
            "Signed APK must have versionCode '{}' and versionName '{}'. Relink Android resources for this build.", self.code, self.name);
        Ok(())
    }
}

#[cfg(test)]
#[path = "version_tests.rs"]
mod tests;
