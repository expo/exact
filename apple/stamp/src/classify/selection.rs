//! Compile the selected root and classify it with the manifest admitted for that root.

use super::*;

pub(crate) fn classify_and_compile(
    req: &ClassifyRequest<'_>,
) -> Result<ClassifiedCompiled, StampError> {
    compile_selection(req, None)
}

pub fn classify_selection(
    req: &ClassifyRequest<'_>,
    preview: Option<&str>,
) -> Result<PlanClassification, StampError> {
    Ok(compile_selection(req, preview)?.classification)
}

pub(crate) fn compile_selection(
    req: &ClassifyRequest<'_>,
    preview: Option<&str>,
) -> Result<ClassifiedCompiled, StampError> {
    let contract_path = req.app_dir.join("app.contract");
    if !contract_path.is_file() {
        return Err(StampError::new(
            "stamp.no-contract",
            format!("no app.contract found at `{}`", contract_path.display()),
        ));
    }
    let mut compiler = contract::CompileSession::new();
    let errors = |errors: Vec<contract::CompileError>| {
        let messages = contract::format_compile_errors(&errors);
        StampError::new(
            "stamp.compile-failed",
            format!("Contract compile failed: {messages}"),
        )
    };
    let (manifest, compiled) = if let Some(name) = preview {
        if req.sdk != SdkTarget::Simulator || req.development_host.is_none() {
            return Err(StampError::new(
                "stamp.compile-failed",
                "Use exact dev ios --preview on a Simulator.",
            ));
        }
        let compiled = compiler
            .compile_dev_preview(&contract_path, "ios", name)
            .map_err(errors)?;
        let PortCompiled::Ordinary(_, map) = &compiled else {
            return Err(StampError::new(
                "stamp.compile-failed",
                "Choose a preview without a collection.",
            ));
        };
        let (manifest, _) = map.admitted_manifest().ok_or_else(|| {
            StampError::new("stamp.manifest-invalid", "Missing preview manifest.")
        })?;
        (manifest.clone(), Some(compiled))
    } else {
        let manifest = contract::Manifest::read(req.app_dir).map_err(|e| {
            StampError::new("stamp.manifest-invalid", format!("invalid app.json: {e}"))
        })?;
        (manifest, None)
    };
    manifest
        .admit_data_actor(false, true)
        .map_err(|why| StampError::new("stamp.manifest-invalid", why))?;
    let mut reasons = Vec::new();
    if crate::icons::has_alternates(&manifest.json) {
        crate::icons::catalog(req.app_dir, &manifest.json, false)
            .map_err(|why| StampError::new("stamp.manifest-invalid", why))?;
        if req.development_host.is_some()
            && (req.host_target != Target::MacArm64 || !req.host_env.has_xcode)
        {
            push(
                &mut reasons,
                "icon_compiler_required",
                "Build alternate_icons on macOS with Xcode or remove alternate_icons.",
                Some("app.json"),
                Some("/alternate_icons".into()),
            );
        }
    }
    let compiled = match compiled {
        Some(compiled) => compiled,
        None => compiler
            .compile_path_ported_for_target(&contract_path, "ios")
            .map_err(errors)?,
    };
    classify_compiled(req, manifest, compiled, reasons)
}
