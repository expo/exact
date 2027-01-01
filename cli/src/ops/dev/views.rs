//! The views of the served site that load apart, and whether an open page can take the ones of a
//! new build without a reload (LLP 1243.001 D6).

use super::server::same_tree;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::Path,
};

/// Each view's address by the name that the page's loader knows.
#[derive(Clone, Debug)]
pub(super) struct Views {
    paths: BTreeMap<String, String>,
    revision: String,
    /// The first revision since which every published page differs from the served one in these
    /// addresses at most.
    since: String,
}

/// The run that published a revision, and its number in that run.
fn published(revision: &str) -> Option<(&str, u64)> {
    let (run, generation) = revision.rsplit_once('-')?;
    Some((run, generation.parse().ok()?))
}

impl Views {
    /// The views in the result of the build that published `revision`.
    pub(super) fn read(result: &serde_json::Value, revision: &str) -> Option<Self> {
        let regions = &result["regions"];
        if regions["client_shell"] != true {
            return None;
        }
        // The documents name a view as their import map resolves it, without the first slash.
        let paths = regions["templates"]
            .as_object()?
            .iter()
            .map(|(name, path)| {
                let path = path.as_str()?.trim_start_matches('/');
                Some((name.clone(), path.to_owned()))
            });
        Some(Self {
            paths: paths.collect::<Option<_>>()?,
            revision: revision.to_owned(),
            since: revision.to_owned(),
        })
    }

    /// The same views in the site of `revision`.
    pub(super) fn at(&self, revision: &str) -> Self {
        Self {
            paths: self.paths.clone(),
            revision: revision.to_owned(),
            since: revision.to_owned(),
        }
    }

    /// Take over the open pages of `before` if the site at `to` differs from the one at `from` only
    /// in its views. A page with one of the changed views reloads by itself.
    pub(super) fn follow(&mut self, before: &Self, from: &Path, to: &Path) {
        if self.paths.keys().eq(before.paths.keys())
            && same_but_views((from, &before.paths), (to, &self.paths)).unwrap_or(false)
        {
            self.since.clone_from(&before.since);
        }
    }

    /// The addresses for a page that shows `revision`, unless that page has to reload.
    pub(super) fn answer(&self, revision: &str) -> Option<String> {
        let (run, generation) = published(revision)?;
        let (this_run, first) = published(&self.since)?;
        let (_, newest) = published(&self.revision)?;
        (run == this_run && (first..=newest).contains(&generation)).then(|| {
            serde_json::json!({"revision": self.revision, "paths": self.paths}).to_string()
        })
    }
}

type Site<'a> = (&'a Path, &'a BTreeMap<String, String>);

fn same_but_views(from: Site<'_>, to: Site<'_>) -> io::Result<bool> {
    let names = |dir: &Path| -> io::Result<Vec<_>> {
        let mut names = fs::read_dir(dir)?
            .map(|entry| Ok(entry?.file_name()))
            .collect::<io::Result<Vec<_>>>()?;
        // The documents name every file under `regions`. No page reads the provenance.
        names.retain(|name| name != "regions" && name != "provenance.json");
        names.sort();
        Ok(names)
    };
    let files = names(from.0)?;
    let mut same = files == names(to.0)?;
    for name in files {
        let (a, b) = (from.0.join(&name), to.0.join(&name));
        let document = a.extension().is_some_and(|kind| kind == "html");
        same = same
            && if document {
                without_views(&a, from.1)? == without_views(&b, to.1)?
            } else {
                same_tree(&a, &b)?
            };
    }
    Ok(same)
}

/// The document with the names of its views in place of their addresses, and without the markup of
/// the page that it opens with. An open page has drawn its own rows, and the shared script changes
/// with what every page draws.
fn without_views(file: &Path, paths: &BTreeMap<String, String>) -> io::Result<String> {
    const MAP: &str = r#"<script type="importmap">"#;
    let mut page = fs::read_to_string(file)?;
    let end_of = |page: &str, start: &str, end: &str| {
        let from = page.find(start)? + start.len();
        Some(from..from + page[from..].find(end)?)
    };
    if let Some(tag) = end_of(&page, "<body", ">") {
        if let Some(length) = page[tag.end..].find("<script") {
            page.replace_range(tag.end..tag.end + length, "");
        }
    }
    // The map lists the digests in the order of the addresses, which an edit changes.
    if let Some(range) = end_of(&page, MAP, "</script>") {
        let mut map: serde_json::Value = serde_json::from_str(&page[range.clone()])?;
        if let Some(digests) = map["integrity"].as_object_mut() {
            let views: BTreeSet<_> = paths.values().map(String::as_str).collect();
            digests.retain(|address, _| !views.contains(address.trim_start_matches('/')));
        }
        page.replace_range(range, &map.to_string());
    }
    for (name, path) in paths {
        page = page.replace(path, name);
    }
    Ok(page)
}

#[cfg(test)]
#[path = "views_tests.rs"]
mod tests;
