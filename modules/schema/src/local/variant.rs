//! `variants` in `app.json`: the app under another identity, installed beside the released one.

use serde_json::{Map, Value};

/// The variant that this process builds. The command line sets it before the first thread starts,
/// and the tools of a build inherit it.
pub const VARIANT: &str = "EXACT_VARIANT";

/// Schemes that many apps serve by design. The others are the app's own.
const SHARED_SCHEMES: [&str; 28] = [
    "bitcoin",
    "file",
    "ftp",
    "ftps",
    "geo",
    "http",
    "https",
    "im",
    "irc",
    "ircs",
    "magnet",
    "mailto",
    "matrix",
    "mms",
    "news",
    "nntp",
    "openpgp4fpr",
    "sftp",
    "sip",
    "sips",
    "sms",
    "smsto",
    "ssh",
    "tel",
    "urn",
    "webcal",
    "wtai",
    "xmpp",
];

/// Members that can spell an id of the app. The id in them follows the variant.
const NAMES_THE_APP: [&str; 8] = [
    "/id",
    "/auth/callback",
    "/protocol_handlers",
    "/host/ios/appGroups",
    "/host/ios/keychainGroups",
    "/host/ios/urlSchemes",
    "/host/macos/appGroups",
    "/host/macos/urlSchemes",
];

/// The name in [`VARIANT`], if any.
pub fn variant() -> Option<String> {
    std::env::var(VARIANT).ok().filter(|name| !name.is_empty())
}

/// Gives `json`, a parsed `app.json`, the identity of the chosen variant.
pub fn apply_variant(json: &mut Value) -> Result<(), String> {
    apply(json, variant().as_deref())
}

/// Gives `json` the identity of the variant `name`, and takes `variants` out of it.
pub fn apply(json: &mut Value, name: Option<&str>) -> Result<(), String> {
    let Some(variants) = json
        .as_object_mut()
        .and_then(|members| members.remove("variants"))
    else {
        return Ok(());
    };
    let Some(name) = name else {
        return Ok(());
    };
    let Some(variant) = variants.get(name) else {
        return Err(undeclared(&variants, name));
    };
    let suffix = variant["idSuffix"].as_str().unwrap_or_default();
    let id = |json: &Value, at: &str| json.pointer(at)?.as_str().map(str::to_owned);
    let mut ids: Vec<_> = ["/app/id", "/host/ios/bundleId"]
        .into_iter()
        .filter_map(|at| id(json, at))
        .collect();
    // An id can start with the other one.
    ids.sort_by_key(|id| std::cmp::Reverse(id.len()));
    for at in NAMES_THE_APP {
        if let Some(value) = json.pointer_mut(at) {
            follow(value, &ids, suffix);
        }
    }
    let handlers = json
        .pointer_mut("/protocol_handlers")
        .and_then(Value::as_array_mut);
    for handler in handlers.into_iter().flatten() {
        if let Some(Value::String(scheme)) = handler.get_mut("protocol") {
            let plain = scheme.trim_end_matches(':').to_ascii_lowercase();
            let own = !plain.starts_with("web+") && !SHARED_SCHEMES.contains(&plain.as_str());
            if own && !plain.ends_with(&suffix.to_ascii_lowercase()) {
                *scheme = format!("{}{suffix}", scheme.trim_end_matches(':'));
            }
        }
    }
    for at in ["/app/id", "/host/ios/bundleId"] {
        if let Some(Value::String(id)) = json.pointer_mut(at) {
            id.push_str(suffix);
        }
    }
    if let Some(Value::String(id)) = json.pointer_mut("/host/android/applicationId") {
        id.push_str(&suffix.replace('-', "_"));
    }
    if let Some(name) = variant.get("name") {
        for at in ["/app/name", "/name", "/short_name"] {
            if let Some(shown) = json.pointer_mut(at) {
                *shown = name.clone();
            }
        }
    }
    if let Some(icons) = variant.get("icons") {
        json["icons"] = icons.clone();
        for at in ["/color_scheme_dark", "/host/ios"] {
            if let Some(Value::Object(members)) = json.pointer_mut(at) {
                members.remove("icons");
                members.remove("icon");
            }
        }
    }
    if let Some(icon) = variant.pointer("/host/ios/icon") {
        json["host"]["ios"]["icon"] = icon.clone();
    }
    let settings = json.pointer_mut("/env").and_then(Value::as_array_mut);
    for entry in settings.into_iter().flatten() {
        let name = entry.as_str().or(entry["name"].as_str());
        let Some(value) = name.and_then(|name| variant["env"].get(name)) else {
            continue;
        };
        if let Value::String(name) = entry {
            *entry = Value::Object(Map::from_iter([("name".into(), name.as_str().into())]));
        }
        entry["value"] = value.clone();
    }
    Ok(())
}

fn undeclared(variants: &Value, name: &str) -> String {
    let names = variants.as_object().into_iter().flat_map(Map::keys);
    let names: Vec<_> = names.map(|name| format!("`{name}`")).collect();
    format!(
        "app.json declares no variant `{name}`. Choose {} or declare it in `variants`.",
        names.join(", ")
    )
}

/// Puts `suffix` after each of `ids` in the strings of `value`, where it stands as a whole.
fn follow(value: &mut Value, ids: &[String], suffix: &str) {
    match value {
        Value::String(text) => {
            let part = |c: char| c.is_ascii_alphanumeric() || c == '-';
            let found = ids.iter().find_map(|id| {
                text.match_indices(id.as_str())
                    .map(|(at, id)| (at, at + id.len()))
                    .find(|&(at, end)| {
                        !text[..at].ends_with(part) && !text[end..].starts_with(part)
                    })
            });
            if let Some((_, end)) = found {
                text.insert_str(end, suffix);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| follow(v, ids, suffix)),
        Value::Object(members) => members.values_mut().for_each(|v| follow(v, ids, suffix)),
        _ => {}
    }
}
