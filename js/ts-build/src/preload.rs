//! `web_module_preload` of app.json: the page downloads the files of a lazy import once it is idle,
//! and runs them at the import as before.
use crate::{bundle_error, BuildError, Metafile};
use std::collections::{BTreeMap, BTreeSet};

/// The names of the files that `file` imports statically, and its own.
fn collect<'a>(
    outputs: &BTreeMap<&'a str, &'a serde_json::Value>,
    file: &'a str,
    into: &mut BTreeSet<&'a str>,
) {
    let Some(output) = outputs.get(file).filter(|_| into.insert(file)) else {
        return;
    };
    for import in output["imports"].as_array().into_iter().flatten() {
        if import["kind"] == "import-statement" {
            if let Some(path) = import["path"].as_str() {
                collect(outputs, name(path), into);
            }
        }
    }
}

fn name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// `import` as app.ts would spell it. A path in a file of another directory starts there.
fn from_app(importer: &str, import: &str) -> String {
    if !import.starts_with("./") && !import.starts_with("../") {
        return import.to_owned();
    }
    let mut parts: Vec<_> = importer.split('/').collect();
    parts.pop();
    for part in import.split('/') {
        match part {
            "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => drop(parts.pop()),
            part => parts.push(part),
        }
    }
    match parts.first() {
        Some(&"..") => parts.join("/"),
        _ => format!("./{}", parts.join("/")),
    }
}

/// The end of the entry `index.mjs`, which asks for the files of the lazy `imports`. It bounds the
/// wait, because Chromium can leave an idle page without an idle callback for many seconds.
pub(crate) fn script(meta: &Metafile, imports: &[String]) -> Result<String, BuildError> {
    let mut lazy = BTreeMap::new();
    for (importer, input) in &meta.inputs {
        for import in input.imports.iter().filter(|i| i.kind == "dynamic-import") {
            let written = import.original.as_ref().unwrap_or(&import.path);
            let source = import.entry_point.as_ref().unwrap_or(&import.path);
            lazy.insert(from_app(importer, written), source);
        }
    }
    let outputs = meta.outputs.iter().map(|(path, out)| (name(path), out));
    let outputs: BTreeMap<_, _> = outputs.collect();
    let mut files = BTreeSet::new();
    for import in imports {
        let written = from_app("app.ts", import);
        let whole = |source: &&&String| written.strip_prefix("./") == Some(source.as_str());
        let source = lazy.get(&written).or_else(|| lazy.values().find(whole));
        let source = source.ok_or_else(|| {
            let known: Vec<_> = lazy.keys().map(|name| format!("{name:?}")).collect();
            let known = match known.is_empty() {
                true => "It has no import()".to_owned(),
                false => format!("Its lazy imports are {}", known.join(", ")),
            };
            bundle_error(format!(
                "web_module_preload in app.json names {import:?}, which the code of app.ts does not load with import(). {known}"
            ))
        })?;
        let mut outputs_of = outputs.iter();
        let file = outputs_of.find(|(_, out)| out["entryPoint"] == source.as_str());
        let (file, _) = file.ok_or_else(|| {
            bundle_error(format!("The bundler wrote no file for import({import:?})"))
        })?;
        collect(&outputs, file, &mut files);
    }
    let mut loaded = BTreeSet::new();
    collect(&outputs, "index.mjs", &mut loaded);
    let files: Vec<_> = files.difference(&loaded).collect();
    let files = serde_json::json!(files).to_string();
    Ok(include_str!("web-preload.js").replace("__EXACT_FILES__", &files))
}
