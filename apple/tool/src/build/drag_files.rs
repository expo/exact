//! File offers are independent of uploads. The bytecode may omit their read grants.
use exact_grants::{Grant, GrantSet, Operation};

pub fn drag_reads(
    plan: &exact_plan::Plan,
    map: &contract::SourceMap,
) -> Result<Vec<String>, String> {
    if !crate::selection::drag_files(plan) {
        return Ok(Vec::new());
    }
    let root = map.compiled_app_root();
    let entry = root.join("app.ts");
    let lines = if entry.is_file() {
        let file = entry.canonicalize().map_err(|e| e.to_string())?;
        if !file.starts_with(root) {
            return Err("Keep app.ts inside the app directory.".into());
        }
        let source = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
        exact_js_ts_build::check_app_grants(&source)
            .map_err(|e| e.message)?
            .map_or(String::new(), |export| export.files.join("\n"))
    } else {
        String::new()
    };
    let grants = GrantSet::parse(&lines)?;
    let reads: Vec<_> = grants
        .iter()
        .filter_map(|g| match g {
            Grant::FsRead(prefix) => Some(prefix.components().join("/")),
            _ => None,
        })
        .collect();
    for path in map.drag_paths() {
        let name = &path.text;
        if !name.starts_with("app:")
            || name.starts_with("app:/tmp/")
            || (!path.whole && "app:/tmp/".starts_with(name))
        {
            continue;
        }
        let granted = if path.whole {
            grants.permits(&Operation::FsRead { path: name.clone() })
        } else {
            let start = if "app:/data/".starts_with(name) {
                "app:/data/"
            } else {
                name
            };
            reads.iter().any(|prefix| {
                let folder = format!("{prefix}/");
                start.starts_with(&folder) || prefix.starts_with(start)
            })
        };
        if !granted {
            return Err(format!("A link drags `{name}`, which app.ts does not let the app read. Add a line such as `fs.read app:/data` to its `grants`."));
        }
    }
    Ok(reads)
}

pub fn emit_drag_files(out: &mut String, enabled: bool, reads: &[String], mac: bool) {
    if !enabled {
        out.push_str("\n@inline(__always) func savedLinkFile(_ path: String, _ name: String, _ resources: URL?, _ remaining: Int) -> LinkPhoto? { nil }\n");
        return;
    }
    out.push_str(include_str!("../../../motion/SavedLinkFile.swift"));
    let mac = if mac {
        "(Bundle.main.bundleIdentifier ?? \"\", NSTemporaryDirectory())"
    } else {
        "nil"
    };
    let prefixes: Vec<_> = reads.iter().map(String::as_bytes).collect();
    out.push_str(&format!("\nfunc savedLinkFile(_ path: String, _ name: String, _ resources: URL?, _ remaining: Int) -> LinkPhoto? {{\n  LinkPhoto.saved(path, name, ExactAppFiles(home: NSHomeDirectory(), mac: {mac}), {prefixes:?}, remaining)\n}}\n"));
}
