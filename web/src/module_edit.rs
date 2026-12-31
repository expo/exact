//! A development save of `app.ts` that changes only what its module does (LLP 1243.001 D5).
//!
//! The documents name the module by an address that its contents decide. When every other input
//! is as it was, the last build's documents differ from the new ones only in that address, in the
//! addresses of the scripts that hold it and in the digest of the inputs.

use crate::{app_data::esm::AppModule, modules::Modules, ColdEntries, Prepared};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine as _;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

type Files = BTreeMap<String, Vec<u8>>;

/// The files of `app.ts` in a publication.
pub(crate) struct Module {
    files: Files,
    /// What the documents can know of the module, without its address.
    facts: String,
}

impl Module {
    /// Read the module before its files join the others.
    pub(crate) fn read(app: &AppModule, modules: &Modules, assets: &Files) -> Self {
        let mut app = app.clone();
        let mut files = std::mem::take(&mut app.assets);
        if modules.bundled_app_ts {
            let bundled = |(name, _): &(&String, &Vec<u8>)| name.starts_with("exact-app-modules/");
            files.extend(
                assets
                    .iter()
                    .filter(bundled)
                    .map(|(name, bytes)| (name.clone(), bytes.clone())),
            );
        }
        let mut facts = format!("{modules:?}{app:?}");
        for name in files.keys() {
            if let Some(digest) = address(name) {
                facts = facts.replace(digest, "#");
            }
        }
        Self { files, facts }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// The module with a digest of the site's other inputs: `others`, the plan, how its documents
    /// open, and the assets that are not among `inputs`.
    pub(crate) fn edit<'a>(
        self,
        others: impl Iterator<Item = (&'a String, &'a Vec<u8>)>,
        plan: &[u8],
        entries: ColdEntries,
        (assets, inputs): (&crate::assets::Cache, &Files),
    ) -> Edit {
        let mut digest = Sha256::new();
        let others = others.flat_map(|(name, bytes)| [name.as_bytes(), bytes]);
        for part in others.chain([plan, self.facts.as_bytes(), &[entries as u8]]) {
            digest.update((part.len() as u64).to_le_bytes());
            digest.update(part);
        }
        crate::assets::fingerprint(&mut digest, assets, inputs);
        Edit {
            environment: digest.finalize().into(),
            module: self.files,
        }
    }
}

/// What a build has read when it could still take the last site.
pub(crate) struct Edit {
    /// A digest of every input of the site but the contents of its module.
    environment: [u8; 32],
    module: Files,
}

/// The part of a published name that its contents decide.
fn address(name: &str) -> Option<&str> {
    let digest = |part: &&str| part.len() == 12 && part.bytes().all(|b| b.is_ascii_hexdigit());
    name.split(['/', '.']).find(digest)
}

fn unaddressed(name: &str) -> String {
    address(name).map_or_else(|| name.to_owned(), |digest| name.replace(digest, "#"))
}

/// The last site of a development session.
#[derive(Default)]
pub(crate) struct Cache {
    last: Option<(Edit, Prepared)>,
    #[cfg(test)]
    pub(crate) reused: usize,
}

impl Cache {
    pub(crate) fn keep(&mut self, edit: Edit, site: &Prepared) {
        self.last = Some((edit, copied(site)));
    }

    /// The site of a build that differs from the last only in its module.
    pub(crate) fn reuse(&mut self, edit: &Edit, inputs_sha256: &str) -> Option<Prepared> {
        let (last, site) = self.last.as_ref()?;
        if last.environment != edit.environment || last.module.len() != edit.module.len() {
            return None;
        }
        let mut site = copied(site);
        for name in last.module.keys() {
            site.files.remove(name);
        }
        let mut renamed = Names::new();
        for (old, new) in last.module.keys().zip(edit.module.keys()) {
            if let (Some(old), Some(new)) = (address(old), address(new)) {
                let known = renamed.insert(old.to_owned(), new.to_owned());
                if known.is_some_and(|known| known != new) {
                    return None;
                }
            }
            // The bundler names a lazy chunk by its contents. Only the module loads it, unless a
            // document names it, which a full build then writes.
            if unaddressed(old) != unaddressed(new) {
                let chunk = old.rsplit('/').next()?.as_bytes();
                let named = |bytes: &Vec<u8>| memchr::memmem::find(bytes, chunk).is_some();
                if site.files.values().any(named) {
                    return None;
                }
            }
        }
        renamed.insert(site.inputs_sha256, inputs_sha256.to_owned());
        renamed.retain(|old, new| old != new);
        site.files = readdressed(site.files, &renamed);
        site.files.extend(edit.module.clone());
        site.inputs_sha256 = inputs_sha256.to_owned();
        #[cfg(test)]
        {
            self.reused += 1;
        }
        Some(site)
    }
}

/// What a later build can take from `site`. The development server applies no policy, and the
/// caller knows the build's own plan and assets.
fn copied(site: &Prepared) -> Prepared {
    Prepared {
        permissions_policy: site.permissions_policy.clone(),
        local_workers: site.local_workers,
        statuses: site.statuses.clone(),
        files: site.files.clone(),
        inputs_sha256: site.inputs_sha256.clone(),
        closure: site.closure.clone(),
        control_needs: site.control_needs.clone(),
        static_route_reasons: site.static_route_reasons.clone(),
        long_list_hints: site.long_list_hints.clone(),
        warnings: site.warnings.clone(),
        enumerated_urls: site.enumerated_urls.clone(),
        ..Prepared::default()
    }
}

type Names = BTreeMap<String, String>;

/// `files` with the new names. A file that holds one gets another digest, so what names the file
/// by its digest changes too.
fn readdressed(mut files: Files, names: &Names) -> Files {
    let mut renamed = names.clone();
    let changed = loop {
        let changed: Files = files
            .iter()
            .filter_map(|(name, bytes)| Some((name.clone(), replaced(bytes, &renamed)?)))
            .collect();
        let mut next = names.clone();
        for (name, bytes) in &changed {
            let [old, new] = [&files[name], bytes].map(Sha256::digest);
            next.insert(STANDARD.encode(old), STANDARD.encode(new));
            let [old, new] = [old, new].map(|d| (URL_SAFE_NO_PAD.encode(d), format!("{d:x}")));
            next.insert(old.0, new.0);
            next.insert(old.1[..12].to_owned(), new.1[..12].to_owned());
        }
        if next == renamed {
            break changed;
        }
        renamed = next;
    };
    for (name, bytes) in changed {
        files.remove(&name);
        let name = replaced(name.as_bytes(), &renamed)
            .map(|name| String::from_utf8(name).expect("an ASCII digest"))
            .unwrap_or(name);
        files.insert(name, bytes);
    }
    files
}

/// `bytes` with the new names, or `None` if it holds no old one.
fn replaced(bytes: &[u8], names: &Names) -> Option<Vec<u8>> {
    let mut out: Option<Vec<u8>> = None;
    for (old, new) in names {
        let text = out.as_deref().unwrap_or(bytes);
        let mut places = memchr::memmem::find_iter(text, old).peekable();
        if places.peek().is_none() {
            continue;
        }
        let mut next = Vec::with_capacity(text.len());
        let mut from = 0;
        for at in places {
            next.extend_from_slice(&text[from..at]);
            next.extend_from_slice(new.as_bytes());
            from = at + old.len();
        }
        next.extend_from_slice(&text[from..]);
        out = Some(next);
    }
    out
}

#[cfg(test)]
#[path = "module_edit_tests.rs"]
mod tests;
