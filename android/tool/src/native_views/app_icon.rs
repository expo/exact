//! The launcher aliases of an app whose icon a person can change (LLP 1163).
//!
//! `ExactActivity` gives its launcher entry to one alias for each icon. A phone that shows an alias
//! keeps its name, so the names below cannot change between releases.

use super::{kotlin_literals, write, Result};
use crate::hybrid_verify::HYBRID_ACTIVITY;
use crate::verify::{attribute, quoted};
use contract::LauncherIcons;
use exact_module_schema::local::app_icon;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

pub(super) const ID: &str = app_icon::PACKAGE_ID;
/// The alias of the app's own icon. That of another icon ends with its name.
const OWN: &str = "exact.android.AppIcon";
const LAUNCHER: &str = "exact.modules.exact_app_icon.LauncherActivity";
const FILTER: &str = r#"            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
"#;

/// The icons of an app that has or had alternates.
pub(super) fn read(app: &Path, config: &serde_json::Value) -> Result<LauncherIcons> {
    if config["alternate_icons"].is_null() && !app.join(contract::RELEASED_ICONS).exists() {
        return Ok(LauncherIcons::default());
    }
    crate::hybrid_verify::app_manifest(app)?.launcher_icons(app)
}

fn resource(name: &str) -> String {
    format!("exact_app_icon_{}", name.to_ascii_lowercase())
}

/// Write the pictures into `res` and the Kotlin source of the aliases' activity into `dir`.
pub(super) fn stage(dir: &Path, res: &Path, icons: &LauncherIcons) -> Result<()> {
    for (name, png) in &icons.current {
        crate::hybrid_verify::adaptive_icon(res, &resource(name), png)?;
    }
    let current = kotlin_literals(icons.current.iter().map(|(name, _)| name))?;
    let retired = kotlin_literals(&icons.retired)?;
    let source = format!(
        "{}\ninternal val ICONS = listOf<String>({current})\ninternal val RETIRED = listOf<String>({retired})\n",
        app_icon::ANDROID_LAUNCHER
    );
    write(dir, "LauncherIcons.kt", source)
}

/// Move the launcher entry of the app's activity to the aliases.
pub(super) fn aliases(manifest: &str, icons: &LauncherIcons) -> Result<String> {
    let missing = "Alternate icons need one Android launch activity";
    let (start, end) = manifest.split_once(FILTER).ok_or(missing)?;
    let (body, tail) = end.split_once("    </application>").ok_or(missing)?;
    let alias = |suffix: &str, attributes: &str| {
        format!(
            "        <activity-alias android:name=\"{OWN}{suffix}\" android:targetActivity=\"{LAUNCHER}\" android:exported=\"true\"{attributes}>\n{FILTER}        </activity-alias>\n"
        )
    };
    let mut entries = format!(
        "        <activity android:name=\"{LAUNCHER}\" android:exported=\"false\" android:theme=\"@android:style/Theme.NoDisplay\" android:taskAffinity=\"\" android:excludeFromRecents=\"true\" android:noHistory=\"true\" />\n"
    );
    entries.push_str(&alias("", ""));
    for (name, _) in &icons.current {
        let icon = format!(
            r#" android:enabled="false" android:icon="@mipmap/{}""#,
            resource(name)
        );
        entries.push_str(&alias(&format!(".{name}"), &icon));
    }
    for name in &icons.retired {
        entries.push_str(&alias(&format!(".{name}"), r#" android:enabled="false""#));
    }
    Ok(format!("{start}{body}{entries}    </application>{tail}"))
}

/// Check the aliases in the tree that `aapt2` prints, and return the tree of the same app without
/// them. Its launch activity has the launcher entry, as the checks of every other app expect.
/// `icons` is `None` for an APK that is checked without its app's folder.
pub(crate) fn check(
    tree: &str,
    icons: Option<&LauncherIcons>,
    entries: &HashMap<&str, &[u8]>,
    dex: &HashSet<String>,
) -> Result<Option<String>> {
    const ACTIVITY: &str = "          E: activity ";
    const ALIAS: &str = "          E: activity-alias ";
    let invalid = |what: &str| format!("Android launcher icons: {what}. Rebuild the APK.");
    let mut rest: Vec<String> = Vec::new();
    let mut main = None;
    let mut trampolines = 0;
    let mut own = None;
    // Whether each other alias has an icon.
    let mut found: BTreeMap<String, bool> = BTreeMap::new();
    let mut lines = tree.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        let Some(element) = [ACTIVITY, ALIAS].into_iter().find(|e| line.starts_with(e)) else {
            rest.push(line.into());
            continue;
        };
        let mut block = line.to_owned();
        while let Some(row) = lines.next_if(|row| row.starts_with("           ")) {
            block.push_str(row);
        }
        let read = |key| attribute(&block, element, key).unwrap_or_default();
        let name = read("name(0x01010003)");
        let name = name
            .first()
            .and_then(|name| quoted(name))
            .unwrap_or_default();
        let private = read("exported(0x01010010)") == ["false"];
        if element == ACTIVITY && name == LAUNCHER {
            if !private || !dex.contains(LAUNCHER) || block.contains("E: intent-filter ") {
                return Err(invalid("their activity must be private and in the DEX"));
            }
            trampolines += 1;
            continue;
        }
        let suffix = name.strip_prefix(OWN).filter(|_| element == ALIAS);
        let Some(suffix) = suffix else {
            if name == HYBRID_ACTIVITY {
                main = Some(rest.len());
            }
            rest.push(block);
            continue;
        };
        let target = read("targetActivity(0x01010202)");
        let disabled = read("enabled(0x0101000e)") == ["false"];
        if private
            || target.first().and_then(|t| quoted(t)) != Some(LAUNCHER)
            || disabled == suffix.is_empty()
        {
            return Err(invalid(&format!("the alias {name} has other attributes")));
        }
        let filter: String = block
            .split_inclusive('\n')
            .skip_while(|row| !row.contains("E: intent-filter "))
            .collect();
        if !filter.contains("\"android.intent.category.LAUNCHER\"") {
            return Err(invalid(&format!("the alias {name} is not in the launcher")));
        }
        match suffix.strip_prefix('.') {
            Some(icon) => {
                let pictured = !read("icon(0x01010002)").is_empty();
                let file = format!("res/mipmap-anydpi-v26/{}.xml", resource(icon));
                if pictured && !entries.contains_key(&*file) {
                    return Err(invalid(&format!("{name} needs {file}")));
                }
                found.insert(icon.into(), pictured);
            }
            None => own = Some(filter),
        }
    }
    let expected: Option<BTreeMap<String, bool>> = icons.map(|icons| {
        let current = icons.current.iter().map(|(name, _)| (name.clone(), true));
        let retired = icons.retired.iter().map(|name| (name.clone(), false));
        current.chain(retired).collect()
    });
    if expected.is_some_and(|expected| expected != found) {
        return Err(invalid(&format!(
            "the APK has {:?}, which app.json and {} do not list",
            found.keys().collect::<Vec<_>>(),
            contract::RELEASED_ICONS
        )));
    }
    if found.is_empty() && own.is_none() && trampolines == 0 {
        return Ok(None);
    }
    let (Some(filter), Some(main), 1, false) = (own, main, trampolines, found.is_empty()) else {
        return Err(invalid(
            "an alias or the activity that it starts is missing",
        ));
    };
    if rest[main].contains("\"android.intent.category.LAUNCHER\"") {
        return Err(invalid("the app's activity is a second launcher entry"));
    }
    rest[main].push_str(&filter);
    Ok(Some(rest.concat()))
}
