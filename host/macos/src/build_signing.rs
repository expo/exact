//! One signing identity for the app, its nested code and the disk image.
use super::*;
use package::Notary;

pub(super) struct MacSigner {
    pub(super) identity: Option<String>,
    profile_developer_id: Option<bool>,
    widget_profile: bool,
}

impl MacSigner {
    pub(super) fn prepare(
        options: &MacosBuildOptions,
        identifier: &str,
        plan: &Path,
        contents: &Path,
        widget_plan: Option<&Path>,
        driver: impl FnOnce() -> std::process::Command,
    ) -> Result<Self, BuildError> {
        let identity = package::identity(options.signing_identity.as_deref());
        let selector = if !options.provisioning_profiles.is_empty() {
            Some(
                exact_apple_tool::sign::mac_profile(
                    driver(),
                    &options.provisioning_profiles,
                    widget_plan,
                    identity.ok_or(BuildError::ExternalSigning)?,
                    identifier,
                    plan,
                    contents,
                )
                .map_err(BuildError::Signing)?,
            )
        } else {
            None
        };
        Ok(Self {
            profile_developer_id: selector.as_ref().map(|pair| pair.1),
            widget_profile: widget_plan.is_some(),
            identity: selector
                .map(|pair| pair.0)
                .or_else(|| identity.map(str::to_owned)),
        })
    }

    pub(super) fn sign(
        &self,
        bundle: &Path,
        identifier: &str,
        helper: Option<&Path>,
        entitlements: Option<&Path>,
        widget: Option<&Path>,
        groups: &[&str],
        mut run: impl FnMut(&mut std::process::Command, &str) -> Result<(), String>,
    ) -> Result<(), BuildError> {
        let identity = self.identity.as_deref();
        let extension = bundle.join("Contents/PlugIns/ExactWidgets.appex");
        let app = self.profile_developer_id.map(|_| bundle);
        for target in app
            .into_iter()
            .chain(self.widget_profile.then_some(extension.as_path()))
        {
            let profile = target.join("Contents/embedded.provisionprofile");
            reject_if!(!profile.is_file() => BuildError::Signing(format!(
                "Missing {}. Rebuild the app with its provisioning profiles.", profile.display()
            )));
        }
        if let Some(path) = widget {
            package::sign_bundle(
                &extension,
                &format!("{identifier}.widgets"),
                None,
                identity,
                Some(path),
                &mut run,
            )
            .map_err(BuildError::Signing)?;
        }
        package::sign_bundle(bundle, identifier, helper, identity, entitlements, run)
            .map_err(BuildError::Signing)?;
        if let Some(group) = groups.iter().find(|g| !g.starts_with("group.")) {
            let info =
                run_tool!("codesign", "--display", "--verbose=4", bundle => "read signing team")?;
            plan::verify_team(group, &String::from_utf8_lossy(&info.stderr))?;
        }
        Ok(())
    }
}

pub(super) fn check_inputs(
    options: &MacosBuildOptions,
    release: &ReleaseOptions<'_>,
) -> Result<(), BuildError> {
    if plan::app_store(options) {
        reject_if!(release.notary.is_some() || release.dmg =>
            BuildError::Admission("Omit --dmg and notarization for the Mac App Store.".into()));
        if options.signing_identity.is_some()
            || !options.provisioning_profiles.is_empty()
            || release.installer_identity.is_some()
        {
            reject_if!(release.installer_identity.is_none_or(|id| matches!(id.trim(), "" | "-"))
                || options.signing_identity.is_none() || options.provisioning_profiles.is_empty() =>
                BuildError::Signing(STORE_SIGNING.into()));
        }
    } else {
        reject_if!(release.installer_identity.is_some() => BuildError::Admission(STORE_SIGNING.into()));
    }
    if let Some(credentials) = &release.notary {
        credentials.check_inputs()?;
        let id = package::identity(options.signing_identity.as_deref());
        reject_if!(options.unsigned || matches!(id, None | Some("-")) =>
            BuildError::Signing("Notarization requires a Developer ID identity.".into()));
    }
    for path in &options.provisioning_profiles {
        reject_if!(!path.is_file() => BuildError::Signing("Supply a Mac provisioning profile file with --provisioning-profile.".into()));
    }
    Ok(())
}

pub(super) fn resolve_notary(
    signer: &mut MacSigner,
    options: &MacosBuildOptions,
    release: &mut ReleaseOptions<'_>,
    defaults: Result<Option<Notary>, &'static str>,
) -> Result<(), BuildError> {
    let defaults = if options.release
        && !options.unsigned
        && options.signing_identity.is_some()
        && matches!(
            options.profile,
            None | Some(exact_toolchain_api::DistributionProfile::Direct)
        ) {
        defaults
    } else {
        Ok(None)
    };
    if release.notary.is_some() || !matches!(defaults, Ok(None)) {
        if let Some(developer_id) = signer.profile_developer_id {
            return select_notary(&mut release.notary, defaults, developer_id);
        }
        let id = signer
            .identity
            .as_deref()
            .ok_or(BuildError::ExternalSigning)?;
        let (selector, developer_id) =
            exact_apple_tool::sign::mac_identity(id, None).map_err(BuildError::Signing)?;
        select_notary(&mut release.notary, defaults, developer_id)?;
        signer.identity = Some(selector);
    }
    Ok(())
}

fn select_notary(
    selected: &mut Option<Notary>,
    defaults: Result<Option<Notary>, &'static str>,
    developer_id: bool,
) -> Result<(), BuildError> {
    if !developer_id {
        reject_if!(selected.is_some() => BuildError::Signing(
            "Notarization requires a Developer ID Application certificate.".into()));
        eprintln!("Skipping EXACT_NOTARY_* credentials because the certificate is not Developer ID Application.");
    } else if selected.is_none() {
        let input = defaults.map_err(|msg| BuildError::Signing(msg.into()))?;
        if let Some(notary) = &input {
            notary.check_inputs()?;
        }
        *selected = input;
    }
    Ok(())
}

#[test]
fn notary_defaults_only_apply_to_developer_id() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let key = || {
        Some(Notary::Key {
            path: file.path().into(),
            id: "ID".into(),
            issuer: None,
        })
    };
    let mut selected = None;
    select_notary(&mut selected, Ok(key()), false).unwrap();
    assert!(selected.is_none());
    select_notary(&mut selected, Err("incomplete"), false).unwrap();
    assert!(selected.is_none());
    select_notary(&mut selected, Ok(key()), true).unwrap();
    assert!(selected.is_some());
    for mut explicit in [key(), Some(Notary::Profile("Local".into()))] {
        assert!(matches!(
            select_notary(&mut explicit, Ok(None), false),
            Err(BuildError::Signing(_))
        ));
    }
}
