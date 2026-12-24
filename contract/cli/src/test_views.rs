//! Test-only gestures for local views (LLP 1172.025.000 §1.8).
use super::{SourceMap, Sources};
use exact_module_schema::local;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

/// The optional name and gestures of one declared view.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    /// The string prop that supplies the accessible name.
    pub name: Option<String>,
    /// A plain tap.
    pub tap: Option<Binding>,
    /// The start of a touch drag.
    pub down: Option<Binding>,
    /// The drag destination, after any travel time.
    #[serde(rename = "move")]
    pub movement: Option<Binding>,
    /// Release after the final hold.
    pub up: Option<Binding>,
}

/// One message to dispatch on the current mount.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    /// The exported event name.
    pub event: String,
    /// Positional arguments, with local coordinate placeholders on drags.
    pub args: Vec<serde_json::Value>,
}

/// The resolved package declarations shared with the authored test engine.
pub struct Declarations {
    app: PathBuf,
    sources: Arc<Sources>,
}

impl SourceMap {
    /// Keep the declarations without opening any fixture files.
    pub fn test_view_declarations(&self) -> Declarations {
        Declarations {
            app: self.compiled_app_root().to_owned(),
            sources: self.sources.clone(),
        }
    }
}

impl Declarations {
    /// Resolve against the same declarations as the placements, before the first gesture.
    pub fn load(&self, plan: &exact_plan::Plan) -> Result<BTreeMap<String, View>, String> {
        let packages: BTreeSet<_> = plan.views.iter().map(|v| plan.str(v.package)).collect();
        let mut fixtures = BTreeMap::new();
        for package in packages {
            let Ok(slug) = local::slug(package) else {
                continue;
            };
            let path = self.app.join("modules").join(slug).join("views.test.json");
            let at = |why: String| format!("{}: {why}", path.display());
            match path.symlink_metadata() {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Ok(m) if m.is_file() && m.len() <= 64 * 1024 => {}
                Ok(_) => return Err(at("use a regular file of at most 64 KiB".into())),
                Err(e) => return Err(at(e.to_string())),
            }
            let bytes = std::fs::read(&path).map_err(|e| at(e.to_string()))?;
            let file: BTreeMap<String, View> =
                serde_json::from_slice(&bytes).map_err(|e| at(e.to_string()))?;
            for (name, fixture) in file {
                let tag = local::view_tag(package, &name);
                let view = self
                    .sources
                    .views
                    .get(&tag)
                    .filter(|v| v.package == package)
                    .ok_or_else(|| {
                        at(format!("use a view declared in {package}, found {name:?}"))
                    })?;
                fixture
                    .check(&view.declared)
                    .map_err(|why| at(format!("{name}: {why}")))?;
                fixtures.insert(tag, fixture);
            }
        }
        Ok(fixtures)
    }
}

impl View {
    fn check(&self, view: &contract_lower::DeclaredView) -> Result<(), String> {
        if let Some(prop) = &self.name {
            if !view.props.get(prop).is_some_and(|ty| ty == "string") {
                return Err(format!("name needs a declared string prop, found {prop:?}"));
            }
        }
        let drag = [&self.down, &self.movement, &self.up];
        if drag.iter().any(|b| b.is_some()) && drag.iter().any(|b| b.is_none()) {
            return Err("supply down, move and up together for a drag".into());
        }
        for binding in std::iter::once(&self.tap).chain(drag).flatten() {
            let name = &binding.event;
            let types = view
                .events
                .get(name)
                .ok_or_else(|| format!("use a declared event, found {name:?}"))?;
            if binding.args.len() != types.len() {
                return Err(format!(
                    "{name} argument count must be {}, got {}",
                    types.len(),
                    binding.args.len()
                ));
            }
        }
        Ok(())
    }
}
