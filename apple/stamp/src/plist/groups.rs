//! The App Groups that an app shares with its extensions.
/// Strings also reach generated share and widget extensions. A module
/// group reaches only the named extensions and the containing app.
pub(super) fn declared_app_groups<'a>(
    manifest: &'a contract::Manifest,
    extension: Option<&'a str>,
    inherit: bool,
) -> impl Iterator<Item = &'a str> {
    let rows = &manifest.json["host"]["ios"]["appGroups"];
    rows.as_array()
        .into_iter()
        .flatten()
        .filter_map(move |entry| {
            if let Some(id) = entry.as_str() {
                return inherit.then_some(id);
            }
            if let Some(bundle) = extension {
                let ids = entry["extensions"].as_array()?;
                if !ids.iter().any(|id| id == bundle) {
                    return None;
                }
            }
            entry["id"].as_str()
        })
}

/// The group that `share_target` delivers through comes first.
pub(super) fn app_groups(manifest: &contract::Manifest, identifier: &str) -> Vec<String> {
    let share = (manifest.json.get("share_target")).map(|_| share_group(identifier));
    let own: Vec<_> = share
        .into_iter()
        .chain(widgets_group(manifest, identifier))
        .collect();
    let declared = declared_app_groups(manifest, None, true).map(str::to_owned);
    let declared = declared.filter(|group| !own.contains(group));
    own.iter().cloned().chain(declared).collect()
}

/// Where the app saves the values of its widgets (LLP 1126.000 D8).
pub(super) fn widgets_group(manifest: &contract::Manifest, identifier: &str) -> Option<String> {
    manifest.json.pointer("/widgets/0")?;
    Some(format!("group.{identifier}.widgets"))
}

pub fn share_group(identifier: &str) -> String {
    format!("group.{identifier}.share")
}
