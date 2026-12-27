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

/// Shared development hosts use the same executable for apps with different grants.
pub fn stage_drag_reads(
    bundle: &std::path::Path,
    plan: &exact_plan::Plan,
    map: &contract::SourceMap,
) -> Result<(), String> {
    if crate::selection::drag_files(plan) {
        let reads = drag_reads(plan, map)?;
        let data = serde_json::to_vec(&reads).map_err(|e| e.to_string())?;
        std::fs::write(bundle.join("ExactDragReads.json"), data).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn emit_drag_files(out: &mut String, enabled: bool, mac: bool) {
    const SIGNATURE: &str = "func namedLinkFiles(_ paths: [String], _ names: [String], _ resources: URL?) -> [LinkPhoto]?";
    if !enabled {
        out.push_str(&format!("\n@inline(__always) {SIGNATURE} {{ nil }}\n"));
        return;
    }
    out.push_str(include_str!("../../../motion/SavedLinkFile.swift"));
    let mac = if mac {
        "(Bundle.main.bundleIdentifier ?? \"\", NSTemporaryDirectory())"
    } else {
        "nil"
    };
    out.push_str(&format!(
        "
{SIGNATURE} {{
  let storage = ExactAppFiles(home: NSHomeDirectory(), mac: {mac})
  return LinkPhoto.collection(paths, names, resources, storage)
}}
"
    ));
}
