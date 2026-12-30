//! Check app.ts against this publication's Contract source signatures (LLP 1172.011).
use super::{esm::Inputs, source_names};
use crate::diagnostic::{input_error, tools_unavailable};
use exact_diag::{Class, Diagnostic, Id, Range, Severity};
use exact_js_ts_build::{check_collected_with_direct, direct::DirectSurface, BuildError, Tools};
use std::path::Path;

// Only a release without a pin may use the contributor's tools or skip a check.
fn pinned(_app: &Path) -> Result<Option<Tools>, BuildError> {
    #[cfg(feature = "packed-toolchain")]
    if let Some(root) = std::env::var_os("EXACT_TOOLCHAIN_ROOT") {
        use exact_toolchain::{install_core_parts, manifest, Refusal, Use};
        let refused = |e: Refusal| {
            let why = format!("Cannot install the pinned TypeScript tools. {e}");
            BuildError::new(e.code, why)
        };
        let root = Path::new(&root);
        let core = manifest(root).map_err(refused)?;
        if core.parts.contains_key("typescript") {
            let parts =
                install_core_parts(root, &core, Use::WebTypescript, _app).map_err(refused)?;
            return Tools::resolve_in(&parts["typescript"].directory)
                .map(Some)
                .map_err(|e| BuildError::new("toolchain.part-mismatch", e.message));
        }
    }
    Ok(None)
}

pub(crate) fn required(app: &Path) -> Result<Tools, BuildError> {
    pinned(app)?.map_or_else(Tools::resolve, Ok)
}

pub(crate) const SKIPPED: Id = Id {
    name: "web.ts-check-skipped",
    title: "TypeScript signature checks were skipped",
    class: Class::Finding,
    severity: Severity::Warning,
};

pub(crate) fn signatures(
    plan: &exact_plan::Plan,
    map: &contract::SourceMap,
) -> Result<(String, Vec<String>), String> {
    let declarations = map
        .publication_declarations(plan, true, false)?
        .ok_or("Missing app.ts source declarations")?;
    let plan = declarations.widget_sources.as_ref().unwrap_or(plan);
    let mut text = declarations.text;
    if let Some((manifest, _)) = map.admitted_manifest() {
        let names = manifest.data_actor();
        let keys: Vec<_> = names
            .iter()
            .filter(|name| {
                !plan
                    .resource_pages
                    .iter()
                    .any(|page| plan.str(plan.resource(page.resource).source) == *name)
            })
            .map(|name| serde_json::json!(name).to_string())
            .collect();
        if !keys.is_empty() {
            let names = keys.join(" | ");
            text.push_str(&format!(
                "\nexport interface __ActorReads extends Record<Exclude<ResourceSource & ({names}), MutationSource>, true> {{}}\n"
            ));
        }
    }
    Ok((text, source_names(plan)))
}

pub(crate) fn check(
    app: &Path,
    plan: &exact_plan::Plan,
    map: &contract::SourceMap,
    inputs: &Inputs,
    expected_sources: Option<&[String]>,
    direct: Option<&DirectSurface>,
) -> Result<Option<Diagnostic>, Box<Diagnostic>> {
    let installed = pinned(app).map_err(tools_unavailable)?;
    let tools = match installed.map(Ok).unwrap_or_else(Tools::resolve) {
        Ok(tools) => tools,
        Err(error) => {
            return Ok(Some(Diagnostic::new(SKIPPED, format!(
                "TypeScript checking of app.ts and its Contract source signatures was skipped. {error}"
            ))))
        }
    };
    let (text, all_names) =
        signatures(plan, map).map_err(input_error("Check the Contract sources"))?;
    let names = expected_sources.unwrap_or(&all_names);
    check_collected_with_direct(&tools, inputs, &text, names, direct).map_err(|error| {
        if error.code.starts_with("toolchain.") {
            return tools_unavailable(error);
        }
        let mut diagnostic = Diagnostic::new(
            Id {
                name: error.code,
                title: "The app.ts module failed TypeScript checking",
                class: Class::Finding,
                severity: Severity::Error,
            },
            error.message,
        );
        if let Some(at) = error.location {
            let name = at.file.to_string_lossy().replace('\\', "/");
            if let Some(text) = inputs
                .get(&name)
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
            {
                let start = text
                    .split_inclusive('\n')
                    .take(at.line.saturating_sub(1) as usize)
                    .map(str::len)
                    .sum::<usize>()
                    + at.col.saturating_sub(1) as usize;
                diagnostic.range = Some(Range::in_text(name, text, start, start));
            }
        }
        Box::new(diagnostic)
    })?;
    Ok(None)
}
