//! Project only the app approvals used by a selected Apple provider.
use super::*;

/// A scoped name after `local/` is reserved for a linked Swift provider.
/// It cannot collide with an app-owned slug. Keep the declaration identity
/// for target checks and exclude the provider from app source discovery.
pub fn provider_interface(id: &str) -> &str {
    match id.strip_prefix("local/") {
        Some(media::PACKAGE_ID) => media::PACKAGE_ID,
        _ => id,
    }
}

pub fn bind_ios_calls(file: &mut contract_syntax::File) {
    for m in &mut file.modules {
        if m.package == media::PACKAGE_ID
            && m.request
                .strip_prefix("schema:")
                .and_then(|s| s.split_once(':'))
                .is_some_and(|(slice, _)| slice == media::AUDIO)
            && matches!(m.declared.as_str(), media::START | media::STOP)
        {
            m.package.insert_str(0, "local/");
        }
    }
}

#[derive(Default, serde::Serialize)]
pub struct AppleAccess {
    pub names: Vec<String>,
    pub purposes: BTreeMap<String, String>,
    pub schemes: BTreeSet<String>,
}

pub fn apple_access(
    app: &Path,
    id: &str,
    target: Target,
    required: &[GrantSpec],
) -> Result<AppleAccess, String> {
    let mut result = AppleAccess::default();
    if required.is_empty() {
        return Ok(result);
    }
    let bytes = fs::read(child(app, "app.json")?).map_err(|e| e.to_string())?;
    let manifest: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    for grant in required {
        if let (Target::Ios, GrantSpec::Capability { name }) = (target, grant) {
            if matches!(name.as_str(), "fs.read" | "fs.write") {
                if !permits_temporary_files(&manifest, name) {
                    return Err(format!("{id} requires {name} app:/tmp in app.json grants"));
                }
                result.names.push(name.clone());
                continue;
            }
        }
        let name = approved_capability(&manifest, id, grant)?;
        result.names.push(name.clone());
        let key = match name.as_str() {
            "auth.redirect" => {
                let settings = &manifest["host"][target.as_str()];
                let field = format!("host.{}.urlSchemes", target.as_str());
                if target == Target::Macos && settings.get("urlSchemes").is_none() {
                    // Older Mac apps register callback schemes as protocol handlers.
                    result.schemes.extend(protocol_routes(app)?.into_keys());
                } else if let Some(items) = settings["urlSchemes"].as_array() {
                    for value in items {
                        let scheme = value.as_str().unwrap_or_default().to_ascii_lowercase();
                        if !valid_scheme(&scheme) || matches!(scheme.as_str(), "http" | "https") {
                            return Err(format!("{id} needs a custom callback scheme in app.json {field} for {name}"));
                        }
                        result.schemes.insert(scheme);
                    }
                }
                if result.schemes.is_empty() {
                    return Err(format!(
                        "{id} needs an app callback scheme in app.json {field} for {name}"
                    ));
                }
                continue;
            }
            "media.camera" => "NSCameraUsageDescription",
            "photos.library" => "NSPhotoLibraryUsageDescription",
            "media.microphone" => "NSMicrophoneUsageDescription",
            _ => continue,
        };
        let purpose = manifest["apple"]["permissions"][key]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                format!("{id} requires a purpose for {name} in app.json apple.permissions.{key}")
            })?;
        result.purposes.insert(key.into(), purpose.into());
    }
    Ok(result)
}
