//! The app manifest reference (`contract/reference/APP-JSON.md`) has a row
//! for every top-level key of `tools/browser/app.schema.json` and every
//! capability a module declaration grants, and an item for every device grant
//! as `exact_plan_analysis::device::DEVICES` derives it.

use exact_plan_analysis::device::{Device, DEVICES};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const PAGE: &str = "contract/reference/APP-JSON.md";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(repo().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn rows_missing(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let page = read(PAGE);
    names
        .into_iter()
        .filter(|name| {
            !page
                .lines()
                .any(|line| line.starts_with(&format!("| `{name}` |")))
        })
        .collect()
}

#[test]
fn every_manifest_key_has_a_row() {
    let schema: Value = serde_json::from_str(&read("tools/browser/app.schema.json")).unwrap();
    let keys = schema["properties"].as_object().unwrap().keys().cloned();
    let missing = rows_missing(keys);
    assert!(
        missing.is_empty(),
        "{PAGE} needs a `| `key` |` row for: {missing:?}"
    );
}

fn capabilities(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            if map.get("kind").and_then(Value::as_str) == Some("capability") {
                if let Some(name) = map.get("name").and_then(Value::as_str) {
                    out.insert(name.to_owned());
                }
            }
            map.values().for_each(|v| capabilities(v, out));
        }
        Value::Array(items) => items.iter().for_each(|v| capabilities(v, out)),
        _ => {}
    }
}

#[test]
fn every_module_capability_has_a_row() {
    let mut names = BTreeSet::new();
    let dir = repo().join("modules/registry/declarations");
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            let text = std::fs::read_to_string(&path).unwrap();
            capabilities(&serde_json::from_str(&text).unwrap(), &mut names);
        }
    }
    assert!(names.len() >= 17, "found only {names:?}");
    let missing = rows_missing(names);
    assert!(
        missing.is_empty(),
        "{PAGE} needs a `| `capability` |` row for: {missing:?}"
    );
}

fn quoted(items: impl IntoIterator<Item = String>) -> String {
    items
        .into_iter()
        .map(|item| format!("`{item}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn device_item(device: &Device) -> String {
    let line = if device.purpose {
        format!("`device.{} <key>`", device.name)
    } else {
        format!("`device.{}`", device.name)
    };
    let ios = quoted(device.ios.iter().map(|key| key.to_string()));
    let android = quoted(device.android.iter().map(|permission| {
        permission
            .trim_start_matches("android.permission.")
            .to_owned()
    }));
    let parts: Vec<String> = [
        (!ios.is_empty()).then(|| format!("iOS {ios}")),
        (!android.is_empty()).then(|| format!("Android {android}")),
        device.needs.map(|name| format!("needs `device.{name}`")),
        device
            .narrows
            .map(|name| format!("instead of `device.{name}`")),
        device
            .conflicts
            .map(|name| format!("not with `device.{name}`")),
    ]
    .into_iter()
    .flatten()
    .collect();
    let says = if parts.is_empty() {
        "no iOS key or Android permission".to_owned()
    } else {
        parts.join("; ")
    };
    format!("- {line}: {says}.")
}

#[test]
fn every_device_grant_has_its_item() {
    let page = read(PAGE);
    let missing: Vec<String> = DEVICES
        .iter()
        .map(device_item)
        .filter(|row| !page.lines().any(|line| line == row))
        .collect();
    assert!(
        missing.is_empty(),
        "{PAGE} needs these device grant items as written:\n{}",
        missing.join("\n")
    );
}
