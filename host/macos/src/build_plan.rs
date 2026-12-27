//! What `exact build macos --plan` checks without building.
use super::*;

pub(super) fn account_signing() -> String {
    format!("{ACCOUNT_SIGNING_REMEDY} Use --unsigned instead of --sign-identity, then embed the profile and sign the bundle.")
}

/// Refuse what the build refuses in the source, and list what it needs to sign.
pub fn record_signing_plan(
    result: &mut serde_json::Value,
    app_dir: &Path,
    options: &MacosBuildOptions,
    use_pack: bool,
    blockers: &mut Vec<String>,
) -> Result<Option<&'static str>, BuildError> {
    let config = configured(app_dir, options)?;
    result["info_plist"] = serde_json::json!(config.info_keys);
    // Plans inspect destinations without opening any resource files.
    let helper = crate::resources::declares_helper(app_dir).map_err(BuildError::Admission)?;
    if helper && !permits_helper(options) {
        blockers.push(HELPER_SIGNING.into());
    }
    let (plan, map, envelope, account) = compile_mapped_app(app_dir, None)?;
    let (whole, sites) = match map.unpruned() {
        Some((plan, map)) => (plan, map),
        None => (&plan, &map),
    };
    crate::admit::check_build_plan(whole, app_dir, sites, envelope.is_some())
        .map_err(|refusals| presentation(whole.clone(), sites.clone(), refusals))?;
    admit_manifest(
        app_dir,
        &plan,
        !use_pack && envelope.is_none(),
        options.release,
    )
    .map_err(BuildError::Admission)?;
    if use_pack && config.store {
        crate::calls::store_package(app_dir, &config, use_pack).map_err(BuildError::Admission)?;
    }
    if account.is_some() && options.signing_identity.is_some() {
        blockers.push(account_signing());
    }
    let packages = local::macos(&plan, app_dir).map_err(BuildError::Admission)?;
    if packages.needs_profile() {
        result["entitlements"] = crate::plist::module_entitlements(&packages).into();
        if options.unsigned {
            result["steps"] = serde_json::json!([EXTERNAL_PROFILE]);
            return Ok(Some(EXTERNAL_PROFILE));
        }
        blockers.push(BuildError::ExternalSigning.to_string());
    }
    Ok(None)
}
