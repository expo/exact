//! Only the app decides which files Android may copy to a new device.

use super::{channels, write, BundleContribution, Result};
use std::path::Path;

pub(crate) fn attribute(name: &str) -> bool {
    matches!(
        name,
        "allowBackup" | "dataExtractionRules" | "fullBackupContent"
    )
}

pub(super) fn exclusions(app: &Path, config: &serde_json::Value) -> Result<String> {
    if config.pointer("/host/android/backupExcludes").is_none()
        && !app.join(".shells/app.json").is_file()
    {
        return Ok(String::new());
    }
    // The manifest schema restricts both fields to literal names safe in XML.
    let manifest = crate::hybrid_verify::app_manifest(app)?;
    let mut xml = String::new();
    if let Some(entries) = manifest.json["host"]["android"]["backupExcludes"].as_array() {
        for entry in entries {
            let domain = entry["domain"].as_str().unwrap();
            let path = entry["path"].as_str().unwrap();
            xml.push_str(&format!(r#"<exclude domain="{domain}" path="{path}"/>"#));
        }
    }
    Ok(xml)
}

pub(super) const FILES: [&str; 2] = ["res/xml/exact_backup.xml", "res/xml/exact_extraction.xml"];

pub(super) fn stage(
    dir: &Path,
    excludes: &str,
    contributions: &mut Vec<BundleContribution>,
) -> Result<()> {
    if excludes.is_empty() {
        return Ok(());
    }
    let folder = dir.join(channels::RESOURCES).join("xml");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    for (attribute, name, xml) in [
        ("fullBackupContent", "exact_backup", format!("<full-backup-content>{excludes}</full-backup-content>")),
        ("dataExtractionRules", "exact_extraction", format!("<data-extraction-rules><cloud-backup>{excludes}</cloud-backup><device-transfer>{excludes}</device-transfer></data-extraction-rules>")),
    ] {
        write(&folder, &format!("{name}.xml"), xml)?;
        contributions.push(BundleContribution::AndroidApplication {
            attribute: attribute.into(),
            value: format!("@xml/{name}"),
        });
    }
    Ok(())
}
