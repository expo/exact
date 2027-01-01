//! The rows of a local collection in Spotlight and Shortcuts.
//!
//! `intents.entities` in app.json names the collection, and its plan gives the fields that
//! label a row. The collection's writer keeps the identifiers and labels (`apple/origin`, the
//! `rows` feature), so a row that no list shows is found too.
use contract::Manifest;
use exact_apple_tool::reject_if;
use exact_plan::{collection::CollectionPlan, TypeKind};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

/// The generated Swift file, whose App Intents the bundle's metadata describes.
pub(crate) const INTENTS: &str = "RowIntents.swift";

/// The one kind of `intents.entities` whose rows are the local collection's.
#[derive(Clone, Debug)]
pub struct Rows {
    /// The name of one row, as Shortcuts shows it.
    title: String,
    /// The path that opens a row, before and after its identifier.
    url: (String, String),
    search: bool,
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
        return Err(format!("intents.entities.{kind}.{key} offers the rows of a local collection to Spotlight and Shortcuts, and this Mac app keeps none. Remove `url` and `search`, or declare the collection with `origin:` and without an account."));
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
                "{at} has `url` or `search`, which offer the rows of the local collection. Set `rows` to `{name}`, or remove them.");
            continue;
        }
        reject_if!(offered.is_some() =>
            "{at} names the collection `{name}`, which another kind names already. Keep one of them.");
        let Some(url) = entity["url"].as_str() else {
            return Err(format!("{at} offers the rows of the collection `{name}`. Add the path that opens one, such as `\"url\": \"/{name}/%s\"`."));
        };
        contract::native::check_template(plan, url, "a b").map_err(|why| {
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
        let (before, after) = url.split_once("%s").expect("the schema requires %s");
        offered = Some(Rows {
            title: manifest.entity_title(kind)?,
            url: (before.to_owned(), after.to_owned()),
            search,
            label,
            detail: text("description"),
        });
    }
    Ok(offered)
}

const ROUTE: &str = r#"
import CoreSpotlight

@MainActor func waitsForSpotlight(_ app: ExactMacAppDelegate) -> Bool { true }

extension ExactMacAppDelegate {
  @MainActor func application(
    _ application: NSApplication, continue activity: NSUserActivity,
    restorationHandler: @escaping ([NSUserActivityRestoring]) -> Void
  ) -> Bool {
    guard activity.activityType == CSSearchableItemActionType,
      let id = activity.userInfo?[CSSearchableItemActivityIdentifier] as? String
    else { return false }
    if !started { startIfNeeded() }
    Task { @MainActor in
      let rows = await keptCollectionRows()
      let exists = rows.contains { $0.id.utf8.elementsEqual(id.utf8) }
      openMacProtocol(self, exists ? collectionRowRoute(id) : defaultStartURL)
    }
    return true
  }
}
"#;

const HEADER: &str = "
typedef void (*ExactRow)(void *, const uint8_t *, size_t, const uint8_t *, size_t, const uint8_t *, size_t);
void exact_origin_links_rows(void *, uint32_t, uint32_t, bool, void (*)(const void *));
void exact_rows_read(const void *, void *, ExactRow);
void exact_rows_drop(const void *);
void *exact_rows_owed(const void *, bool, bool *, void *, ExactRow);
bool exact_rows_finish(void *, bool);
";

impl Rows {
    /// Hand the labels to the collection's registry, which `swift` ends with.
    pub(crate) fn link(&self, header: &mut String, swift: &mut String) {
        header.push_str(HEADER);
        let detail = self.detail.map_or("UInt32.max".into(), |at| at.to_string());
        let call = format!(
            "    exact_origin_links_rows(links, {}, {detail}, collectionRowsSearch, collectionRowsChanged)\n",
            self.label
        );
        let end = swift
            .rfind("    return links\n")
            .expect("an origin registry");
        swift.insert_str(end, &call);
    }

    /// Write the app's own declarations, and name them with the sources that they call.
    pub(crate) fn sources(&self, work: &Path) -> Result<Vec<PathBuf>, String> {
        let intents = work.join(INTENTS);
        fs::write(&intents, self.swift()).map_err(|e| format!("write {INTENTS}: {e}"))?;
        Ok(vec![
            intents,
            exact_apple_tool::root().join("host/macos/swift/CollectionRows.swift"),
        ])
    }

    /// The declarations that need this app's names. The App Intents metadata takes literals only.
    fn swift(&self) -> String {
        let title = &self.title;
        let open = format!("Open {title}");
        let (before, after) = &self.url;
        let mut swift = include_str!("../swift/RowIntents.swift")
            .replace("\"OPEN\"", &format!("{open:?}"))
            .replace("\"ROW\"", &format!("{title:?}"));
        write!(
            swift,
            r#"
let collectionRowsSearch = {}

/// The path that opens a row.
func collectionRowRoute(_ id: String) -> String {{
  let plain = CharacterSet(
    charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-._~!*'()")
  return {before:?} + id.addingPercentEncoding(withAllowedCharacters: plain)! + {after:?}
}}
"#,
            self.search
        )
        .unwrap();
        if self.search {
            swift.push_str(ROUTE);
        }
        swift
    }
}

#[cfg(test)]
#[path = "rows_tests.rs"]
mod tests;
