use exact_plan_analysis::device::{Device, DEVICES};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const PAGE: &str = "contract/reference/APP-JSON.md";

const MANIFEST_SECTIONS: &[&str] = &[
    "Identity and install",
    "System integration",
    "Packages and modules",
    "Data, build and run",
    "Hosts and release",
    "Static web build",
];

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(repo().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn section_lines<'a>(page: &'a str, headings: &[&str]) -> Vec<&'a str> {
    let mut current: Option<&str> = None;
    let mut out = Vec::new();
    for line in page.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            current = Some(heading.trim());
            continue;
        }
        if current.is_some_and(|heading| headings.contains(&heading)) {
            out.push(line);
        }
    }
    out
}

fn first_column_keys(lines: &[&str]) -> (BTreeSet<String>, Vec<String>) {
    let mut seen = BTreeSet::new();
    let mut duplicates = Vec::new();
    for line in lines {
        let Some(rest) = line.strip_prefix("| `") else {
            continue;
        };
        let Some((name, _)) = rest.split_once("` |") else {
            continue;
        };
        if !seen.insert(name.to_owned()) {
            duplicates.push(name.to_owned());
        }
    }
    (seen, duplicates)
}

#[test]
fn every_manifest_key_has_a_row() {
    let schema: Value = serde_json::from_str(&read("tools/browser/app.schema.json")).unwrap();
    let expected: BTreeSet<String> = schema["properties"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    let page = read(PAGE);
    let (actual, duplicates) = first_column_keys(&section_lines(&page, MANIFEST_SECTIONS));
    let missing: Vec<&String> = expected.difference(&actual).collect();
    let stale: Vec<&String> = actual.difference(&expected).collect();
    assert!(
        duplicates.is_empty(),
        "{PAGE} has duplicate manifest key rows: {duplicates:?}"
    );
    assert!(
        missing.is_empty(),
        "{PAGE} needs a `| `key` |` row for: {missing:?}"
    );
    assert!(
        stale.is_empty(),
        "{PAGE} has stale manifest key rows not in tools/browser/app.schema.json: {stale:?}"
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
    let mut expected = BTreeSet::new();
    let dir = repo().join("modules/registry/declarations");
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            let text = std::fs::read_to_string(&path).unwrap();
            capabilities(&serde_json::from_str(&text).unwrap(), &mut expected);
        }
    }
    assert!(expected.len() >= 17, "found only {expected:?}");
    let page = read(PAGE);
    let (actual, duplicates) = first_column_keys(&section_lines(&page, &["Module capabilities"]));
    let missing: Vec<&String> = expected.difference(&actual).collect();
    let stale: Vec<&String> = actual.difference(&expected).collect();
    assert!(
        duplicates.is_empty(),
        "{PAGE} has duplicate capability rows: {duplicates:?}"
    );
    assert!(
        missing.is_empty(),
        "{PAGE} needs a `| `capability` |` row for: {missing:?}"
    );
    assert!(
        stale.is_empty(),
        "{PAGE} has stale capability rows not in modules/registry/declarations: {stale:?}"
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
    let expected: BTreeSet<String> = DEVICES.iter().map(device_item).collect();
    let mut actual = BTreeSet::new();
    let mut duplicates = Vec::new();
    for line in section_lines(&page, &["Device grants"]) {
        if line.starts_with("- `device.") && !actual.insert((*line).to_owned()) {
            duplicates.push((*line).to_owned());
        }
    }
    let missing: Vec<&String> = expected.difference(&actual).collect();
    let stale: Vec<&String> = actual.difference(&expected).collect();
    assert!(
        duplicates.is_empty(),
        "{PAGE} has duplicate device grant items:\n{}",
        duplicates.join("\n")
    );
    assert!(
        missing.is_empty(),
        "{PAGE} needs these device grant items as written:\n{}",
        missing
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(
        stale.is_empty(),
        "{PAGE} has stale or mismatched device grant items:\n{}",
        stale
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
}
