//! A development save of `app.ts` that changes only what its module does (LLP 1243.001 D5).
//!
//! The documents name the module by an address that its contents decide. When every other input
//! is as it was, the last build's documents differ from the new ones only in that address, in the
//! addresses of the scripts that hold it and in the digest of the inputs.

use crate::{
    app_data::esm::AppModule, chunk_api, modules::Modules, output_measure::CheckJobs, plan::Plan,
    ColdEntries, Prepared,
};
use exact_js_ts_build::{timed, ToolTimes};
use links::Links;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, time::Duration};

mod links;

type Files = BTreeMap<String, Vec<u8>>;

/// The files of `app.ts` in a publication.
pub(crate) struct Module {
    entry: String,
    files: Files,
    /// What the documents can know of the module, without its address.
    facts: String,
}

impl Module {
    /// Read the module before its files join the others.
    pub(crate) fn read(app: &AppModule, modules: &Modules, assets: &Files) -> Option<Self> {
        let mut app = app.clone();
        let mut modules = modules.clone();
        let calls = crate::app_data::esm::stateless_calls(&app.assets);
        let mut files = std::mem::take(&mut app.assets);
        // Only the entry may move in the document. Keep all other addresses in the facts,
        // including the separate TypeScript module of a combined entry.
        let entry = if modules.bundled_app_ts {
            let entry = std::mem::take(modules.loaders.get_mut("app")?);
            let (directory, _) = entry.rsplit_once('/')?;
            let prefix = format!("{directory}/");
            files.extend(
                assets
                    .iter()
                    .filter(|(path, _)| path.starts_with(&prefix))
                    .map(|(path, bytes)| (path.clone(), bytes.clone())),
            );
            entry
        } else if app.typescript {
            std::mem::take(&mut app.asset_path)
        } else {
            return None;
        };
        let facts = format!("{modules:?}{app:?}{calls}");
        files.contains_key(&entry).then_some(Self {
            entry,
            files,
            facts,
        })
    }

    /// The module with a digest of the site's other inputs: `others`, the plan, how its documents
    /// open, and the assets that are not among `inputs`.
    pub(crate) fn edit<'a>(
        self,
        others: impl Iterator<Item = (&'a String, &'a Vec<u8>)>,
        plan: &[u8],
        entries: ColdEntries,
        (assets, inputs): (&crate::assets::Cache, &Files),
    ) -> Option<Edit> {
        let mut digest = Sha256::new();
        let others = others.flat_map(|(name, bytes)| [name.as_bytes(), bytes]);
        // A page can quote the module's URL as text. Only projection can tell those
        // occurrences from the imports.
        let entry = memchr::memmem::Finder::new(self.entry.as_bytes());
        if self.facts.contains(&self.entry) {
            return None;
        }
        for part in others.chain([plan, &[entries as u8]]) {
            if entry.find(part).is_some() {
                return None;
            }
            digest.update((part.len() as u64).to_le_bytes());
            digest.update(part);
        }
        crate::assets::fingerprint(&mut digest, assets, inputs);
        Some(Edit {
            key: Projection {
                inputs: digest.finalize().into(),
                requirements: Sha256::digest(self.facts.as_bytes()).into(),
                files: self.files.len(),
            },
            entry: self.entry,
            module: self.files,
        })
    }
}

/// All that can change the documents apart from the entry URL.
struct Projection {
    inputs: [u8; 32],
    requirements: [u8; 32],
    files: usize,
}

/// What a build has read when it could still take the last site.
pub(crate) struct Edit {
    key: Projection,
    entry: String,
    module: Files,
}

/// The last site that was projected, which every later edit starts from.
struct Base {
    edit: Edit,
    site: Prepared,
    /// Read for the first edit that changes an address.
    links: Option<Links>,
}

/// What a reuse did after the app's tools ran, for the end of `web_prepare`.
#[derive(Default)]
pub(crate) struct Work {
    /// The files that hold a new address.
    rewritten: usize,
    readdress: Duration,
    policies: Duration,
}

impl Work {
    pub(crate) fn check(self, tools: Option<ToolTimes>) -> [(&'static str, usize); 3] {
        let [check, bundle] = tool_times(tools);
        [("reused_check", 1), check, bundle]
    }

    pub(crate) fn site(self, tools: Option<ToolTimes>, files: usize) -> [(&'static str, usize); 6] {
        let [check, bundle] = tool_times(tools);
        [
            ("reused_files", files),
            ("rewritten_files", self.rewritten),
            check,
            bundle,
            ("readdress_ms", self.readdress.as_millis() as usize),
            ("policies_ms", self.policies.as_millis() as usize),
        ]
    }
}

fn tool_times(tools: Option<ToolTimes>) -> [(&'static str, usize); 2] {
    let tools = tools.unwrap_or_default();
    [("typescript_ms", tools.check), ("bundle_ms", tools.bundle)]
        .map(|(name, time)| (name, time.as_millis() as usize))
}

/// The last site of a development session.
#[derive(Default)]
pub(crate) struct Cache {
    last: Option<Box<Base>>,
    /// Only the proof that the omitted arms passed survives their check.
    checked: Option<Box<Projection>>,
    pub(crate) translation: Option<Box<crate::translation_edit::Edit>>,
    #[cfg(test)]
    pub(crate) reused: usize,
    #[cfg(test)]
    pub(crate) scans: usize,
    #[cfg(test)]
    pub(crate) compilations: usize,
    #[cfg(test)]
    pub(crate) projections: usize,
}

impl Cache {
    pub(crate) fn keep(&mut self, edit: Edit, site: &Prepared, omitted: bool) {
        if omitted {
            self.checked = Some(Box::new(edit.key));
            return;
        }
        let regions = site.regions.as_ref();
        let whole = regions.is_none_or(|regions| regions["client_shell"] == true);
        self.last = (whole && site.route_loading.is_none()).then(|| {
            Box::new(Base {
                edit,
                site: copied(site),
                links: None,
            })
        });
    }

    pub(crate) fn forget(&mut self) {
        self.last = None;
    }

    /// Compare the same facts for both plans, after admitting the current TypeScript against
    /// each one's declarations. A check needs no files. A publication must also update every URL.
    fn matching<'a>(&self, edit: Option<&'a Edit>, omitted: bool) -> Option<&'a Edit> {
        let last = if omitted {
            self.checked.as_deref()
        } else {
            self.last.as_deref().map(|last| &last.edit.key)
        };
        let reason = match (edit, last) {
            (None, _) => "no reusable data module",
            (_, None) => "no previous projection",
            (Some(edit), Some(last)) if last.inputs != edit.key.inputs => "plan or inputs changed",
            (Some(edit), Some(last))
                if last.requirements != edit.key.requirements || last.files != edit.key.files =>
            {
                "module requirements changed"
            }
            _ => return edit,
        };
        projection(omitted, "project", reason);
        None
    }

    pub(crate) fn reuse(
        &mut self,
        edit: Option<&Edit>,
        omitted: bool,
        inputs_sha256: &str,
        plan: &Plan,
        manifest: &serde_json::Value,
        head: &chunk_api::HeadSources,
        jobs: &CheckJobs,
    ) -> Option<(Prepared, Work)> {
        let edit = self.matching(edit, omitted)?;
        if omitted {
            projection(true, "reuse", "omitted arms already checked");
            return Some(Default::default());
        }
        let site = self.readdress(edit, inputs_sha256, plan, manifest, head, jobs);
        if site.is_some() {
            projection(false, "reuse", "only module contents may differ");
        } else {
            projection(false, "project", "cannot update module references");
        }
        site
    }

    /// The site of a build that differs from the last only in its module.
    fn readdress(
        &mut self,
        edit: &Edit,
        inputs_sha256: &str,
        plan: &Plan,
        manifest: &serde_json::Value,
        head: &chunk_api::HeadSources,
        jobs: &CheckJobs,
    ) -> Option<(Prepared, Work)> {
        let mut work = Work::default();
        let mut site = timed(&mut work.readdress, || {
            let (site, rewritten) = self.renamed(edit, inputs_sha256, jobs)?;
            work.rewritten = rewritten;
            Some(site)
        })?;
        timed(&mut work.policies, || {
            site.update_policies(plan, manifest, head)
        })?;
        #[cfg(test)]
        {
            self.reused += 1;
        }
        Some((site, work))
    }

    /// The last site with the module of `edit`, except for its policies, and how many of its files
    /// hold a new address.
    fn renamed(
        &mut self,
        edit: &Edit,
        inputs_sha256: &str,
        jobs: &CheckJobs,
    ) -> Option<(Prepared, usize)> {
        let Base {
            edit: last,
            site,
            links,
        } = self.last.as_deref_mut()?;
        let mut site = copied(site);
        for name in last.module.keys() {
            site.files.remove(name);
        }
        let mut rewritten = 0;
        if last.entry != edit.entry || site.inputs_sha256 != inputs_sha256 {
            let links = links.get_or_insert_with(|| {
                #[cfg(test)]
                {
                    self.scans += 1;
                }
                Links::read(&site, last, jobs)
            });
            // The bundler may rename and reorder lazy chunks. Replace them as a set. If a
            // document also names a disappearing chunk, only projection can update that link.
            if (links.chunks.iter()).any(|name| !edit.module.contains_key(name)) {
                return None;
            }
            rewritten = links.readdress(&mut site, &edit.entry, inputs_sha256);
            if let Some(regions) = &site.regions {
                for file in documents(&regions["policies"])? {
                    sort_import_map(site.files.get_mut(&file)?)?;
                }
            }
        }
        site.files.extend(edit.module.clone());
        site.inputs_sha256 = inputs_sha256.to_owned();
        Some((site, rewritten))
    }
}

fn documents(policies: &serde_json::Value) -> Option<Vec<String>> {
    Some(policies.as_object()?.keys().cloned().collect())
}

impl Prepared {
    fn update_policies(
        &mut self,
        plan: &Plan,
        manifest: &serde_json::Value,
        head: &chunk_api::HeadSources,
    ) -> Option<()> {
        // Read the inline scripts, including import maps, from the updated documents.
        let map = chunk_api::ImportMap::default();
        let split = self
            .regions
            .as_mut()
            .map(|regions| &mut regions["policies"]);
        for rows in self.head_policies.iter_mut().chain(split) {
            *rows = chunk_api::policies(
                &documents(rows)?,
                (&self.files).into(),
                &map,
                false,
                plan.facts.links_wasm(),
                plan.facts.modules.workers,
                head,
            )
            .ok()?;
        }
        if let Some((rows, worker, _)) = &mut self.reader_policies {
            (*rows, *worker) = chunk_api::reader_policies(
                &documents(rows)?,
                (&self.files).into(),
                &map,
                plan,
                manifest,
                head,
            )
            .ok()?;
            if let Some(regions) = &mut self.regions {
                regions["policies"] = rows.clone();
            }
        }
        Some(())
    }
}

fn projection(omitted: bool, action: &str, reason: &str) {
    use contract_syntax::progress;
    if progress::asked() {
        let plan = if omitted { "omitted" } else { "selected" };
        progress::write(&format!(
            r#""boundary":"web_projection","plan":"{plan}","action":"{action}","reason":"{reason}""#
        ));
    }
}

/// The caller supplies the new build's plan, assets and lowering witness.
fn copied(site: &Prepared) -> Prepared {
    Prepared {
        head_policies: site.head_policies.clone(),
        reader_policies: site.reader_policies.clone(),
        permissions_policy: site.permissions_policy.clone(),
        local_workers: site.local_workers,
        statuses: site.statuses.clone(),
        files: site.files.clone(),
        inputs_sha256: site.inputs_sha256.clone(),
        closure: site.closure.clone(),
        regions: site.regions.clone(),
        control_needs: site.control_needs.clone(),
        static_route_reasons: site.static_route_reasons.clone(),
        long_list_hints: site.long_list_hints.clone(),
        warnings: site.warnings.clone(),
        enumerated_urls: site.enumerated_urls.clone(),
        ..Prepared::default()
    }
}

/// Put a split document's import map back in the order of its addresses.
fn sort_import_map(html: &mut Vec<u8>) -> Option<()> {
    // The site can give the tag more attributes, before or after this one.
    let tag = memchr::memmem::find(html, br#"type="importmap""#)?;
    let from = tag + memchr::memchr(b'>', &html[tag..])? + 1;
    let to = from + memchr::memmem::find(&html[from..], b"</script>")?;
    let map: serde_json::Value = serde_json::from_slice(&html[from..to]).ok()?;
    html.splice(
        from..to,
        crate::sanitize::escape_inline_script(&map.to_string()).bytes(),
    );
    Some(())
}

#[cfg(test)]
#[path = "module_edit_tests.rs"]
mod tests;
