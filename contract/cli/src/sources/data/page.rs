//! The packages that TypeScript imports and the web does not have.
use super::{line_span, Loader, Origin, Walked};
use crate::{sources::platform::EntryCalls, PreflightDiagnostic};
use contract_syntax::File;
use exact_module_schema::local::page_script;
use serde_json::Value;
use std::collections::BTreeSet;

impl Loader<'_, '_> {
    /// The sources that the routes and the reached components ask for. A name that they only run as
    /// an action or a command is not among them, whatever another component asks for.
    fn requested(&self, names: &[String]) -> BTreeSet<String> {
        let mut requested = BTreeSet::new();
        let mut collect = |unit: usize, mut file: File| {
            let names = contract_syntax::scope::requested_sources(&mut file).into_iter();
            requested.extend(names.filter(|name| !self.names_module(unit, name)));
        };
        let routes = self.units[0].file.routes.clone();
        collect(
            0,
            File {
                routes,
                ..File::default()
            },
        );
        for (unit, index) in self.reached(self.imports.as_ref(), true, names).1 {
            let loaded = &self.units[unit];
            let parts = loaded.parts.iter().filter(|part| part.component == index);
            let members =
                parts.map(|part| (part.unit, self.units[part.unit].file.members.as_ref()));
            let own = (unit, Some(&loaded.file.components[index]));
            for (unit, component) in std::iter::once(own).chain(members) {
                let mut file = File::default();
                file.components.extend(component.cloned());
                collect(unit, file);
            }
        }
        requested
    }

    /// Refuse the import of such a package where a page that runs `app.ts` has it. A page that does
    /// not run `app.ts` leaves the package out, as it does a call for another platform. The web
    /// publisher refuses what only it can judge: an import without a name, which one setting of
    /// app.json erases, and the import of a page that runs `app.ts` only for its files. The units
    /// hold the components as the web selects them.
    pub(in crate::sources) fn select_page_script(
        &mut self,
        files: &[Walked],
        compiled: &BTreeSet<String>,
        manifest: &Value,
        names: &[String],
        calls: &mut EntryCalls,
    ) {
        let bare: BTreeSet<_> = files
            .iter()
            .flat_map(|file| &file.script.imports)
            .filter(|(_, names, _)| names.bare)
            .map(|(id, ..)| id)
            .collect();
        let missing: Vec<_> = self
            .package_metadata
            .iter()
            .filter_map(|(&index, metadata)| {
                let (Origin::Pinned(name) | Origin::Package { name, .. }) =
                    &self.sources.origins[index]
                else {
                    return None;
                };
                let (why, hosts) = metadata.as_ref()?.lacks_web()?;
                let imported = self.units[index].file.modules.iter().any(|m| m.imported);
                let only_here = !compiled.contains(name)
                    && !self.sources.linked_locals.contains(name)
                    && !exact_library_build::supplies_missing(self.app_root, "web", name, why);
                let reached = imported || bare.contains(name);
                (reached && only_here).then(|| (index, name.clone(), why.to_owned(), hosts))
            })
            .collect();
        if missing.is_empty() {
            return;
        }
        let library = exact_library_build::sources(self.app_root, exact_library_build::Host::Web)
            .unwrap_or_default();
        calls.run.get_or_insert_with(|| calls.written.clone());
        let requests: BTreeSet<_> = self
            .units
            .iter()
            .flat_map(|unit| &unit.file.sources)
            .filter(|source| !source.lines.is_empty())
            .map(|source| &source.name)
            .collect();
        let sources = self.requested(names).iter().any(|name| {
            name != "empty"
                && !exact_plan::host_owned_source(name)
                && !requests.contains(name)
                && !library.contains(name)
        });
        let runs = page_script::runs(self.app_root, manifest, sources, false);
        for (index, name, why, hosts) in missing {
            let site = files.iter().filter(|_| runs).find_map(|file| {
                let mut imports = file.script.imports.iter();
                let (_, _, at) = imports
                    .find(|(id, names, _)| *id == name && (names.all || !names.names.is_empty()))?;
                Some((file, *at))
            });
            if let Some((file, at)) = site {
                let bundling = page_script::bundling(manifest);
                let message = page_script::refusal(bundling, &name, &hosts, Some(&why));
                let span = line_span(&file.script.text, at);
                let refusal =
                    PreflightDiagnostic::unsupported_import(&file.file, span, name, message);
                self.declaration_diagnostics.push(refusal);
            }
            calls.unrun.insert(index);
            for m in &mut self.units[index].file.modules {
                m.imported = false;
            }
        }
    }
}
