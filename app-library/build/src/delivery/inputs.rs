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

fn explicit(folder: &Path, manifest: &serde_json::Value) -> Result<BTreeSet<PathBuf>, String> {
    let mut inputs = BTreeSet::new();
    let file = code_config::manifest_path(folder);
    let error = |why: String| format!("{}: code.inputs: {why}", file.display());
    if let Some(list) = manifest.pointer("/code/inputs") {
        let root = providers::module_folder(folder).unwrap_or(folder);
        let names: Vec<String> = serde_json::from_value(list.clone())
            .map_err(|_| error("expected a list of relative paths".into()))?;
        for name in names {
            if name.is_empty() || Path::new(&name).is_absolute() {
                return Err(error(format!("expected a relative path, found {name:?}")));
            }
            let path = root.join(&name);
            inputs.insert(
                path.canonicalize()
                    .map_err(|e| error(format!("{name}: {e}")))?,
            );
        }
    }
    Ok(inputs)
}

pub(super) fn validate(folder: &Path) -> Result<(), String> {
    explicit(folder, &manifest(folder)?).map(drop)
}

fn declared(folder: &Path, lang: Language, target: &str) -> Result<BTreeSet<PathBuf>, String> {
    let mut inputs = BTreeSet::new();
    match lang {
        Language::Rust => {
            for path in cargo_toml::load(folder)?.files {
                if path.ends_with("Cargo.toml") && path.parent() != Some(folder) {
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
    inputs.remove(&code_config::manifest_path(folder));
    Ok(inputs)
}

fn source(path: &Path, lang: Language) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let ext = path
        .extension()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let native = crate::code_text::extensions(Language::Cpp).contains(&ext)
        || matches!(
            ext,
            "hh" | "hxx" | "h++" | "cxx" | "inl" | "inc" | "modulemap"
        );
    crate::code_text::extensions(lang).contains(&ext)
        || match lang {
            Language::Rust => matches!(name, "Cargo.toml" | "Cargo.lock"),
            Language::Swift => native || name == "Package.resolved" || matches!(ext, "m" | "mm"),
            Language::Kotlin => matches!(name, "kotlin.lock.json" | "AndroidManifest.xml"),
            Language::C | Language::Cpp | Language::Zig => native,
            _ => false,
        }
}

// Search the entry's immediate siblings. Only a declared folder can add a subtree.
// For a package or include directory take code and headers. An explicit input
// directory opts in to data files too.
fn collect(
    path: &Path,
    lang: Language,
    recursive: bool,
    data: bool,
    files: &mut BTreeSet<PathBuf>,
) -> Result<(), String> {
    for item in fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))? {
        let entry = item.map_err(|e| e.to_string())?;
        let file = entry.path();
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if kind.is_dir() {
            if recursive
                && !matches!(
                    entry.file_name().to_str(),
                    Some("target" | ".git" | ".exact" | ".build" | ".zig-cache" | "node_modules")
                )
            {
                collect(&file, lang, true, data, files)?;
            }
        } else if data || source(&file, lang) {
            if kind.is_file() {
                files.insert(file);
            } else if kind.is_symlink() && file.is_file() {
                files.insert(
                    file.canonicalize()
                        .map_err(|e| format!("{}: {e}", file.display()))?,
                );
            }
        }
    }
    Ok(())
}

fn selected(
    folder: &Path,
    lang: Language,
    target: &str,
    manifest: &serde_json::Value,
) -> Result<BTreeSet<PathBuf>, String> {
    let folder = folder.canonicalize().map_err(|e| e.to_string())?;
    let mut files = BTreeSet::new();
    collect(&folder, lang, false, false, &mut files)?;
    for (paths, data) in [
        (declared(&folder, lang, target)?, false),
        (explicit(&folder, manifest)?, true),
    ] {
        for path in paths {
            let path = path
                .canonicalize()
                .map_err(|e| format!("{}: {e}", path.display()))?;
            if path.is_dir() {
                collect(&path, lang, true, data, &mut files)?;
            } else {
                files.insert(path);
            }
        }
    }
    Ok(files)
}

pub(super) fn files(
    folder: &Path,
    lang: Language,
    host: Host,
    manifest: &serde_json::Value,
) -> Result<BTreeMap<String, PathBuf>, String> {
    let root = providers::module_folder(folder)
        .unwrap_or(folder)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    Ok(selected(folder, lang, config_target(host), manifest)?
        .into_iter()
        .map(|p| (display_rel(&root, &p), p))
        .collect())
}

pub(crate) fn check(
    pkg: &crate::Package<'_>,
    source: &Path,
    lang: Language,
    files: &[PathBuf],
) -> Result<(), String> {
    let folder = source.parent().unwrap();
    let root = providers::module_folder(folder)
        .unwrap_or(folder)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let selected = selected(folder, lang, pkg.target, &manifest(folder)?)?;
    let mut supplied = vec![pkg.work.to_owned()];
    for dir in [
        "modules/registry",
        "modules/packages",
        "app-library/sdk",
        "app-library/slab",
        "app-library/abi",
        "app-library/c",
        "app-library/cpp",
        "app-library/swift",
        "app-library/kotlin",
        "app-library/zig",
        "app-library/blood",
        "app-library/laser",
    ] {
        supplied.push(pkg.root.join(dir));
    }
    if lang == Language::Rust {
        // The generated screenshot provider uses exact-fs and exact-grants.
        supplied.extend([pkg.root.join("fs"), pkg.root.join("grants")]);
        if let Some(home) = std::env::var_os("CARGO_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir().map(|p| p.join(".cargo")))
        {
            supplied.extend([home.join("registry/src"), home.join("git/checkouts")]);
        }
    }
    let supplied: Vec<_> = supplied
        .iter()
        .filter_map(|p| p.canonicalize().ok())
        .collect();
    let config = code_config::manifest_path(folder);
    // Other drivers append the manifest and Contract files for live reload.
    // Cargo only lists them when the author embeds their bytes.
    let mut watched = BTreeSet::new();
    if lang != Language::Rust {
        watched.extend(config.canonicalize().ok());
        if let Some(plans) = pkg.plans {
            watched.extend(
                plans
                    .contract_files
                    .iter()
                    .filter_map(|p| p.canonicalize().ok()),
            );
        }
    }
    for file in files {
        let Ok(path) = file.canonicalize() else {
            continue;
        };
        if selected.contains(&path)
            || watched.contains(&path)
            || crate::is_system_path(&path)
            || supplied.iter().any(|p| path.starts_with(p))
        {
            continue;
        }
        let name = display_rel(&root, &path);
        let line = serde_json::json!({"code":{"inputs":[name]}});
        return Err(format!(
            "{} reads undeclared input {name}. Add {line} to {}.",
            source.display(),
            config.display()
        ));
    }
    Ok(())
}
