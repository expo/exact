//! Compiles an app's surfaces for its pages (LLP 1009 D17).
use exact_static_web::SurfaceModule;
use std::{collections::BTreeMap, path::Path};

pub fn compile(
    app: &Path,
    rows: &BTreeMap<String, String>,
    plan: &exact_plan::Plan,
    map: &contract::SourceMap,
) -> Result<SurfaceModule, String> {
    use exact_apple_tool::build;
    let given = build::given_to_surfaces(plan, map);
    let module = build::web_surface_module(&exact_apple_tool::root(), app, rows, &given)
        .map_err(|e| e.to_string())?;
    Ok(SurfaceModule {
        files: module.files,
        sources: module.sources.into_iter().collect(),
    })
}
