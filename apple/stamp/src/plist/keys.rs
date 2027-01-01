//! The app's languages and the literal keys of app.json in a property list.

use super::{invalid_manifest, strings, xml_escape, PlistOptions};
use crate::StampError;
use exact_module_schema::local::LOCALIZATIONS;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

impl PlistOptions {
    /// Declare the languages of the app in `app_dir`.
    pub fn with_languages(
        mut self,
        app_dir: &Path,
        manifest: &contract::Manifest,
    ) -> Result<Self, StampError> {
        self.languages =
            languages(app_dir, manifest, &mut self.info_keys).map_err(invalid_manifest)?;
        Ok(self)
    }
}

/// The languages an Apple build declares: `CFBundleLocalizations`, which this takes out of the
/// app's literal keys, or else the ones that the app's own files name.
pub fn languages(
    app_dir: &Path,
    manifest: &contract::Manifest,
    keys: &mut BTreeMap<String, Value>,
) -> Result<Vec<String>, String> {
    match keys.remove(LOCALIZATIONS) {
        Some(tags) => Ok(strings(&tags).map(str::to_owned).collect()),
        None => contract::languages(app_dir, manifest),
    }
}

/// The keys that declare `languages`. The system keeps its own texts in a bundle's language,
/// and offers a choice of language in Settings, only for the ones the bundle names.
pub fn language_keys(languages: &[String]) -> BTreeMap<String, Value> {
    let Some(base) = languages.first() else {
        return BTreeMap::new();
    };
    BTreeMap::from([
        ("CFBundleDevelopmentRegion".into(), base.as_str().into()),
        (LOCALIZATIONS.into(), languages.into()),
    ])
}

/// Append the literal keys of app.json to a property list dictionary.
pub fn write_info_keys(xml: &mut String, keys: &BTreeMap<String, Value>) {
    fn write_value(xml: &mut String, value: &Value) {
        let _ = match value {
            // `info_keys` refuses null.
            Value::Null => Ok(()),
            Value::Bool(on) => write!(xml, "<{on}/>"),
            Value::Number(n) if n.is_f64() => write!(xml, "<real>{n}</real>"),
            Value::Number(n) => write!(xml, "<integer>{n}</integer>"),
            Value::String(text) => write!(xml, "<string>{}</string>", xml_escape(text)),
            Value::Array(items) => {
                xml.push_str("<array>");
                items.iter().for_each(|item| write_value(xml, item));
                xml.write_str("</array>")
            }
            Value::Object(entries) => {
                xml.push_str("<dict>");
                for (key, value) in entries {
                    let _ = write!(xml, "<key>{}</key>", xml_escape(key));
                    write_value(xml, value);
                }
                xml.write_str("</dict>")
            }
        };
    }
    for (key, value) in keys {
        let _ = write!(xml, "<key>{}</key>", xml_escape(key));
        write_value(xml, value);
        xml.push('\n');
    }
}

/// Keep explicit items first. A destination with a custom title or icon needs only one row.
pub fn ios_info_keys(manifest: &Value) -> Result<BTreeMap<String, Value>, String> {
    let mut keys = super::info_keys(manifest, exact_module_schema::Target::Ios)?;
    for shortcut in super::entries(&manifest["shortcuts"]) {
        let items = keys
            .entry("UIApplicationShortcutItems".into())
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or("Use an array for host.ios.infoPlist.UIApplicationShortcutItems.")?;
        let url = shortcut["url"]
            .as_str()
            .ok_or("Give each shortcut a url.")?;
        let kind = format!("exact.url.{url}");
        if items.iter().any(|item| {
            item["UIApplicationShortcutItemUserInfo"]["url"] == url
                || item["UIApplicationShortcutItemType"] == kind
        }) {
            continue;
        }
        let title = shortcut["short_name"]
            .as_str()
            .or_else(|| shortcut["name"].as_str())
            .ok_or("Give each shortcut a name.")?;
        super::validate_plist_xml_string("shortcuts.url", url)?;
        super::validate_plist_xml_string("shortcuts.name", title)?;
        let mut item = serde_json::json!({
            "UIApplicationShortcutItemType": kind,
            "UIApplicationShortcutItemTitle": title,
            "UIApplicationShortcutItemUserInfo": {"url":url}
        });
        for (field, value) in [
            (
                "UIApplicationShortcutItemSubtitle",
                shortcut["description"]
                    .as_str()
                    .filter(|text| !text.is_empty()),
            ),
            (
                "UIApplicationShortcutItemIconSymbolName",
                shortcut["apple"]["symbol"].as_str(),
            ),
        ] {
            if let Some(value) = value {
                super::validate_plist_xml_string(field, value)?;
                item[field] = value.into();
            }
        }
        items.push(item);
    }
    for (k, v) in swift_code_dict(manifest, "ios", "infoPlist")? {
        keys.insert(k, v);
    }
    Ok(keys)
}

/// Reads plist dictionary entries declared under `code.swift.<field>` and
/// `code.swift.<host>.<field>` in `app.json` (used for `infoPlist` and `entitlements`).
///
/// String values may be written as `{"env": "ENV_VAR"}` to inject secret keys from the build
/// environment without storing them in `app.json`.
pub fn swift_code_dict(
    manifest: &Value,
    host: &str,
    field: &str,
) -> Result<BTreeMap<String, Value>, String> {
    fn resolve_value(val: &Value, ctx: &str) -> Result<Value, String> {
        match val {
            Value::Null => Err(format!("app.json: `{ctx}` cannot be null.")),
            Value::Bool(b) => Ok(Value::Bool(*b)),
            Value::Number(n) => Ok(Value::Number(n.clone())),
            Value::String(s) => {
                super::validate_plist_xml_string(ctx, s)?;
                Ok(Value::String(s.clone()))
            }
            Value::Array(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(resolve_value(item, ctx)?);
                }
                Ok(Value::Array(out))
            }
            Value::Object(map) => {
                if map.len() == 1 {
                    if let Some(env_val) = map.get("env") {
                        let var = env_val
                            .as_str()
                            .filter(|s| !s.trim().is_empty())
                            .ok_or_else(|| {
                                format!("app.json: `{ctx}.env` must be a non-empty environment variable name.")
                            })?;
                        let resolved = std::env::var(var).map_err(|_| {
                            format!(
                                "app.json: `{ctx}` reads environment variable `{var}`, which is not set."
                            )
                        })?;
                        super::validate_plist_xml_string(ctx, &resolved)?;
                        return Ok(Value::String(resolved));
                    }
                }
                let mut out = serde_json::Map::with_capacity(map.len());
                for (k, v) in map {
                    if k.trim().is_empty() {
                        return Err(format!("app.json: `{ctx}` cannot contain an empty key."));
                    }
                    super::validate_plist_xml_string(ctx, k)?;
                    out.insert(k.clone(), resolve_value(v, &format!("{ctx}.{k}"))?);
                }
                Ok(Value::Object(out))
            }
        }
    }
    let mut out = BTreeMap::new();
    for (pointer, ctx) in [
        (
            format!("/code/swift/{field}"),
            format!("code.swift.{field}"),
        ),
        (
            format!("/code/swift/{host}/{field}"),
            format!("code.swift.{host}.{field}"),
        ),
    ] {
        let Some(val) = manifest.pointer(&pointer) else {
            continue;
        };
        let map = val
            .as_object()
            .ok_or_else(|| format!("app.json: `{ctx}` must be an object of plist values."))?;
        for (k, v) in map {
            if k.trim().is_empty() {
                return Err(format!("app.json: `{ctx}` cannot contain an empty key."));
            }
            super::validate_plist_xml_string(&ctx, k)?;
            let resolved = resolve_value(v, &format!("{ctx}.{k}"))?;
            out.insert(k.clone(), resolved);
        }
    }
    Ok(out)
}

/// Unions a string-array key from `extra` into `base`, removing the key from `extra` so it is
/// emitted once without duplicate `<key>` entries.
pub(super) fn merge_string_array_key(
    extra: &mut BTreeMap<String, Value>,
    key: &str,
    base: &[String],
) -> Vec<String> {
    let mut merged = base.to_vec();
    if let Some(Value::Array(items)) = extra.get(key) {
        if items.iter().all(Value::is_string) {
            if let Some(Value::Array(items)) = extra.remove(key) {
                for item in items {
                    if let Value::String(s) = item {
                        if !merged.contains(&s) {
                            merged.push(s);
                        }
                    }
                }
            }
        }
    }
    merged
}

impl super::Entitlements {
    /// Merges extra entitlements from `code.swift.<host>.entitlements`, routing first-class fields
    /// into their typed slots so no duplicate `<key>` is ever emitted in `entitlements.plist`.
    pub fn merge_extra(&mut self, extra: BTreeMap<String, Value>) {
        fn extend_unique(dst: &mut Vec<String>, items: &[Value]) {
            for s in items.iter().filter_map(Value::as_str) {
                if !dst.iter().any(|x| x == s) {
                    dst.push(s.to_owned());
                }
            }
        }
        for (k, v) in extra {
            match (k.as_str(), &v) {
                ("com.apple.security.application-groups", Value::Array(items)) => {
                    extend_unique(&mut self.application_groups, items);
                }
                ("keychain-access-groups", Value::Array(items)) => {
                    extend_unique(&mut self.keychain_access_groups, items);
                }
                ("com.apple.developer.associated-domains", Value::Array(items)) => {
                    extend_unique(&mut self.associated_domains, items);
                }
                ("com.apple.developer.applesignin", Value::Array(items)) => {
                    extend_unique(&mut self.apple_sign_in, items);
                }
                ("aps-environment", Value::String(s)) => {
                    self.aps_environment = Some(s.clone());
                }
                ("com.apple.developer.mail-client", Value::Bool(b)) => {
                    self.mail_client = *b;
                }
                _ => match self.devices.entry(k) {
                    std::collections::btree_map::Entry::Occupied(mut e) => {
                        if let (Value::Array(dst), Value::Array(src)) = (e.get_mut(), &v) {
                            for item in src {
                                if !dst.contains(item) {
                                    dst.push(item.clone());
                                }
                            }
                        } else {
                            e.insert(v);
                        }
                    }
                    std::collections::btree_map::Entry::Vacant(e) => {
                        e.insert(v);
                    }
                },
            }
        }
    }
}
