//! SourceKit-LSP reads one command per source, including generated definitions.
use super::*;

pub(super) fn clear(out: &Path) -> Result<(), String> {
    if out
        .join("ExactEditor/compile_commands.json")
        .try_exists()
        .map_err(|e| e.to_string())?
    {
        publish(out, &[])?;
    }
    Ok(())
}

fn publish(out: &Path, entries: &[serde_json::Value]) -> Result<(), String> {
    let database = out.join("ExactEditor/compile_commands.json");
    let write = || -> std::io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(out)?;
        serde_json::to_writer(&mut file, entries)?;
        file.persist(&database)?;
        Ok(())
    };
    write().map_err(|error| format!("write {}: {error}", database.display()))
}

pub(super) fn export(
    ctx: &Build<'_>,
    inputs: &[(&Provider, Vec<PathBuf>)],
    search: &[String],
) -> Result<(), String> {
    if !inputs.iter().any(|(p, _)| local::app_owned(&p.package)) {
        return Ok(());
    }
    let directory = std::env::current_dir().map_err(|e| e.to_string())?;
    let compiler = crate::run("xcrun", &strings(&["--find", "swiftc"]))?;
    let mut entries = Vec::new();
    let mut imports = search.to_vec();
    for name in ["ExactModules", "ExactAppModules"] {
        add_import(ctx.out, name, &mut imports)?;
    }
    for (index, (provider, sources)) in inputs.iter().enumerate() {
        if local::app_owned(&provider.package) {
            let mut arguments =
                swift_link::module_command(&provider.module, "6", ctx.sdk, ctx.triple, []);
            arguments[0] = compiler.clone();
            arguments.extend_from_slice(&imports);
            // SourceKit looks up an open file by its resolved path.
            let paths = sources
                .iter()
                .map(|path| {
                    path.canonicalize()
                        .map_err(|e| format!("resolve {}: {e}", path.display()))
                })
                .collect::<Result<Vec<_>, _>>()?;
            arguments.extend(paths.iter().map(|p| p.display().to_string()));
            for file in paths {
                entries.push(serde_json::json!({
                    "directory": directory,
                    "file": file,
                    "arguments": arguments,
                }));
            }
        }
        if index + 1 < inputs.len() {
            add_import(ctx.out, &provider.module, &mut imports)?;
        }
    }
    publish(ctx.out, &entries)
}

// A reused work directory can still contain a removed provider's swiftmodule.
// Give the editor only the runtime and the preceding targets in this build.
fn add_import(out: &Path, name: &str, imports: &mut Vec<String>) -> Result<(), String> {
    let directory = out.join("ExactEditor").join(name);
    let link = directory.join(format!("{name}.swiftmodule"));
    let stage = || -> std::io::Result<()> {
        fs::create_dir_all(&directory)?;
        let target = Path::new("../..").join(link.file_name().unwrap());
        if fs::read_link(&link).as_deref().ok() != Some(&target) {
            std::os::unix::fs::symlink(target, &link)?;
        }
        Ok(())
    };
    stage().map_err(|error| format!("prepare {}: {error}", link.display()))?;
    imports.extend(["-I".into(), directory.display().to_string()]);
    Ok(())
}
