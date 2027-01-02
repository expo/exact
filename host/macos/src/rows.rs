//! The rows of a local collection in Spotlight.
//!
//! `intents.entities` in app.json names the collection, and its plan gives the fields that
//! label a row. The collection's writer keeps the identifiers and labels (`apple/origin`, the
//! `rows` feature), so a row that no list shows is found too. A selected row opens as a link.
use contract::Manifest;
use exact_apple_tool::{build::native_views::ENCODE, reject_if};
use exact_core_route::Routes;
use exact_plan::{collection::CollectionPlan, TypeKind};
use std::fmt::Write;
use std::path::PathBuf;

/// The one kind of `intents.entities` whose rows are the local collection's.
#[derive(Clone, Debug)]
pub struct Rows {
    kind: String,
    /// The path that opens a row, with `%s` for its identifier.
    url: String,
    pub(crate) search: bool,
    label: usize,
    detail: Option<usize>,
}

/// Refuse what only a Mac app with a local collection can offer.
pub(crate) fn refuse(manifest: &Manifest) -> Result<(), String> {
    for (kind, entity) in kinds(manifest) {
        let key = if entity["search"] == true {
            "search"
        } else if entity.get("url").is_some() {
            "url"
        } else {
            continue;
        };
        return Err(format!("intents.entities.{kind}.{key} offers the rows of a local collection to Spotlight, and this Mac app keeps none. Remove `url` and `search: true`, or declare the collection with `origin:` and without an account."));
    }
    Ok(())
}

fn kinds(manifest: &Manifest) -> impl Iterator<Item = (&String, &serde_json::Value)> {
    let kinds = manifest.json["intents"]["entities"].as_object();
    kinds.into_iter().flatten()
}

/// The rows that the app offers from its local collection.
pub(crate) fn select(
    collection: &CollectionPlan,
    manifest: &Manifest,
) -> Result<Option<Rows>, String> {
    let (plan, declaration) = (collection.plan(), collection.declaration());
    let name = &declaration.name;
    let mut offered = None;
    for (kind, entity) in kinds(manifest) {
        let at = format!("intents.entities.{kind}");
        let search = entity["search"] == true;
        if entity["rows"] != name.as_str() {
            reject_if!(search || entity.get("url").is_some() =>
                "{at} has `url` or `search: true`, which offer the rows of the local collection. Set `rows` to `{name}`, or remove them.");
            continue;
        }
        reject_if!(offered.is_some() =>
            "{at} names the collection `{name}`, which another kind names already. Keep one of them.");
        let Some(url) = entity["url"].as_str() else {
            return Err(format!("{at} offers the rows of the collection `{name}`. Add the path that opens one, such as `\"url\": \"/{name}/%s\"`."));
        };
        // The running app asks the same of its plan.
        Routes::new(plan)
            .and_then(|routes| routes.template_route(url))
            .map_err(|why| {
                format!("{at}.url cannot open {url} ({why}). Declare the destination in routes with a string in place of %s.")
            })?;
        let mapped = manifest.maps_spotlight();
        reject_if!(search && mapped =>
            "{at}.search puts the rows into Spotlight, and app.spotlight lets a module open what it put there. Keep one of them.");
        let is_string = |id| plan.type_(plan.field(id).ty).kind == TypeKind::String;
        let fields: Vec<_> = plan.type_(declaration.shape).fields.iter().collect();
        let text = |wanted: &str| {
            (fields.iter()).position(|&id| plan.str(plan.field(id).name) == wanted && is_string(id))
        };
        let Some(label) = text("title").or_else(|| text("name")) else {
            return Err(format!("{at} needs a label for each row. Give the rows of `{name}` a string field `title` or `name`."));
        };
        offered = Some(Rows {
            kind: kind.clone(),
            url: url.to_owned(),
            search,
            label,
            detail: text("description"),
        });
    }
    Ok(offered)
}

const HEADER: &str = "
typedef void (*ExactRow)(void *, const uint8_t *, size_t, const uint8_t *, size_t, const uint8_t *, size_t);
void exact_origin_links_rows(void *, const char *, const char *, uint32_t, uint32_t, bool, void (*)(const void *));
void exact_rows_drop(const void *);
void *exact_rows_owed(const void *, bool, bool *, void *, ExactRow);
bool exact_rows_finish(void *, bool);
";

impl Rows {
    /// Hand the labels to the collection's registry, which `swift` ends with, and declare what
    /// the sources need to know of this app.
    pub(crate) fn link(&self, header: &mut String, swift: &mut String) {
        header.push_str(HEADER);
        let detail = self.detail.map_or("UInt32.max".into(), |at| at.to_string());
        let call = format!(
            "    exact_origin_links_rows(links, {:?}, {:?}, {}, {detail}, {}, collectionRowsChanged)\n",
            self.kind, self.url, self.label, self.search
        );
        let end = swift
            .rfind("    return links\n")
            .expect("an origin registry");
        swift.insert_str(end, &call);
        if self.search {
            write!(
                swift,
                "
@MainActor func appSpotlightRoute(_ id: String) -> String {{ rowRoute(id) ?? \"\" }}
private func rowRoute(_ raw: String) -> String? {{
  let template = {:?}
{ENCODE}",
                self.url
            )
            .unwrap();
        }
    }

    /// A selection takes the path of a provider's `app.spotlight`, which is that of a link.
    pub(crate) fn sources(&self) -> Vec<PathBuf> {
        let links =
            ["Spotlight", "MacSpotlight"].map(|name| format!("apple/spotlight/{name}.swift"));
        let links = links.into_iter().filter(|_| self.search);
        std::iter::once("host/macos/swift/CollectionRows.swift".into())
            .chain(links)
            .map(|path: String| exact_apple_tool::root().join(path))
            .collect()
    }
}

#[cfg(test)]
#[path = "rows_tests.rs"]
mod tests;
