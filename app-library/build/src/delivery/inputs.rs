use super::*;
use code_config::LibraryDep;

pub(super) fn manifest(folder: &Path) -> Result<serde_json::Value, String> {
    let path = code_config::manifest_path(folder);
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(serde_json::Value::Null),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Use the same declarations to check compiler reports and to publish from a clean checkout.
fn declared(
    folder: &Path,
    lang: Language,
    target: &str,
    manifest: &serde_json::Value,
) -> Result<BTreeSet<PathBuf>, String> {
    let mut inputs = BTreeSet::new();
    if let Some(list) = manifest.pointer("/code/inputs") {
        let root = providers::module_folder(folder).unwrap_or(folder);
        let names: Vec<String> = serde_json::from_value(list.clone())
            .map_err(|_| "code.inputs must be a list of paths relative to the manifest")?;
        for name in names {
            if name.is_empty() || Path::new(&name).is_absolute() {
                return Err(format!("code.inputs needs a relative path, found {name:?}"));
            }
            let path = root.join(&name);
            inputs.insert(
                path.canonicalize()
                    .map_err(|e| format!("code.inputs: {name}: {e}"))?,
            );
        }
    }
    match lang {
        Language::Rust => {
            for path in cargo_toml::load(folder)?.files {
                if path.ends_with("Cargo.toml") {
                    inputs.insert(path.parent().unwrap().to_owned());
                }
            }
        }
        Language::Swift => {
            let cfg = swift_pkg::load_swift_config(folder, target)?;
            inputs.extend(cfg.sources);
            inputs.extend(cfg.archives);
            inputs.extend(cfg.watch);
            for dep in cfg.packages {
                if let swift_pkg::SwiftPackageDep::Local { path, .. } = dep {
                    inputs.insert(path);
                }
            }
        }
        Language::Kotlin => {
            let cfg = kotlin_maven::load_kotlin_config(folder, target)?;
            inputs.extend(cfg.sources);
            inputs.extend(cfg.local_jars);
            inputs.extend(cfg.watch);
            for binding in cfg.cinterop {
                inputs.extend(binding.def_file);
                inputs.extend(binding.sources);
            }
        }
        _ => {
            let cfg = code_config::load(folder, lang.id(), target)?;
            inputs.extend(cfg.sources);
            inputs.extend(cfg.includes);
            for dep in cfg.libraries {
                if let LibraryDep::Archive(path) | LibraryDep::Named { path, .. } = dep {
                    inputs.insert(path);
                }
            }
        }
    }
    Ok(inputs)
}

fn contract(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "contract")
}

fn include(module: bool, rel: &Path, host: Host) -> bool {
    let name = rel.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if matches!(
        name,
        ".git" | ".exact" | ".build" | "target" | ".zig-cache" | ".DS_Store" | "node_modules"
    ) {
        return false;
    }
    if rel.parent() == Some(Path::new("")) {
        if matches!(name, "module.json" | "app.json") {
            return false;
        }
        if module {
            return !Host::ALL
                .iter()
                .any(|other| *other != host && name == other.id());
        }
        if name == "modules" {
            return false;
        }
    }
    !contract(rel)
}

/// Only selected providers contribute. Page scripts and other modules have their own delivery paths.
pub(super) fn files(
    folder: &Path,
    lang: Language,
    host: Host,
    manifest: &serde_json::Value,
) -> Result<BTreeMap<String, PathBuf>, String> {
    let package = providers::module_folder(folder);
    let module = package.is_some();
    let root = package.unwrap_or(folder);
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let mut paths = declared(folder, lang, config_target(host), manifest)?;
    let mut files = BTreeMap::new();
    let mut pending = vec![root.clone()];
    let mut visited = BTreeSet::new();
    while let Some(path) = pending.pop().or_else(|| paths.pop_first()) {
        if contract(&path) {
            continue;
        }
        let path = path
            .canonicalize()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if !visited.insert(path.clone()) {
            continue;
        }
        if path.is_file() {
            if path != root.join("app.json") && path != root.join("module.json") {
                files.insert(display_rel(&root, &path), path);
            }
            continue;
        }
        for item in fs::read_dir(&path).map_err(|e| format!("{}: {e}", path.display()))? {
            let entry = item.map_err(|e| e.to_string())?;
            let file = entry.path();
            let rel = file.strip_prefix(&root).unwrap_or(&file);
            if !include(module, rel, host)
                || (!module
                    && matches!(
                        file.extension().and_then(|s| s.to_str()),
                        Some("ts" | "tsx" | "js" | "mjs")
                    ))
            {
                continue;
            }
            if entry.file_type().map_err(|e| e.to_string())?.is_symlink() {
                // Resolve aliases within this tree. A compiler must report an outside
                // target by its real name so that it needs a declaration too.
                if !file.canonicalize().is_ok_and(|p| p.starts_with(&root)) {
                    continue;
                }
            }
            pending.push(file);
        }
    }
    Ok(files)
}

pub(crate) fn check(
    pkg: &crate::Package<'_>,
    source: &Path,
    lang: Language,
    files: &[PathBuf],
) -> Result<(), String> {
    let folder = source.parent().unwrap();
    let root = providers::module_folder(folder).unwrap_or(folder);
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let work = pkg.work.canonicalize().map_err(|e| e.to_string())?;
    let sdk = pkg
        .root
        .join("app-library")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let manifest = manifest(folder)?;
    let inputs = declared(folder, lang, pkg.target, &manifest)?;
    let mut allowed: Vec<_> = inputs
        .iter()
        .filter_map(|p| p.canonicalize().ok())
        .collect();
    if lang == Language::Rust {
        if let Some(home) = std::env::var_os("CARGO_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir().map(|home| home.join(".cargo")))
        {
            allowed.extend([home.join("registry/src"), home.join("git/checkouts")]);
        }
    }
    for file in files {
        let Ok(path) = file.canonicalize() else {
            continue;
        };
        if path.starts_with(&root)
            || path.starts_with(&work)
            || path.starts_with(&sdk)
            || contract(&path)
            || crate::is_system_path(&path)
            || allowed.iter().any(|input| path.starts_with(input))
        {
            continue;
        }
        let name = display_rel(&root, &path);
        let line = serde_json::json!({"code":{"inputs":[name]}});
        return Err(format!(
            "{} reads {name} outside its folder. Add {line} to {}.",
            source.display(),
            code_config::manifest_path(folder).display()
        ));
    }
    Ok(())
}
