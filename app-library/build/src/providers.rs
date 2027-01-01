//! Resolve a package before choosing a compiler. Host-specific providers share
//! the declaration in the package root with the other native hosts.
use super::*;

pub(super) fn module_folder(dir: &Path) -> Option<&Path> {
    if dir.join("module.contract").is_file() {
        Some(dir)
    } else if matches!(dir.file_name()?.to_str()?, "linux" | "windows")
        && dir.parent()?.join("module.contract").is_file()
    {
        dir.parent()
    } else {
        None
    }
}

pub(super) fn provider_package(file: &Path) -> Option<String> {
    let folder = module_folder(file.parent()?)?;
    let slug = folder.file_name()?.to_str()?;
    let scope = if folder.parent()?.ends_with("packages") {
        "@exact"
    } else {
        "local"
    };
    Some(format!("{scope}/{slug}"))
}

fn sdk_root() -> PathBuf {
    std::env::var_os("EXACT_TOOLCHAIN_ROOT")
        .map(PathBuf::from)
        .or_else(|| {
            let exe = std::env::current_exe().ok()?;
            let bin = exe.parent()?;
            let root = bin.parent()?;
            (bin.ends_with("bin") && root.join("modules/packages").is_dir())
                .then(|| root.to_owned())
        })
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .ancestors()
                .nth(2)
                .unwrap()
                .to_owned()
        })
}

pub fn provider_roots(app: &Path) -> Vec<(String, PathBuf)> {
    provider_roots_for(app, None)
}

pub fn provider_roots_for(app: &Path, target: Option<&str>) -> Vec<(String, PathBuf)> {
    let Some(manifest) = fs::read(app.join("app.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
    else {
        return Vec::new();
    };
    let mut roots = Vec::new();
    for name in manifest["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p.as_str())
    {
        let Some((scope, slug)) = name.split_once('/') else {
            continue;
        };
        if slug.is_empty()
            || !slug
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            continue;
        }
        let root = match scope {
            "local" => app.join("modules").join(slug),
            "@exact" => sdk_root().join("modules/packages").join(slug),
            _ => continue,
        };
        if !root.join("module.contract").is_file() {
            continue;
        }
        let has_code = |p: &Path| {
            Language::ALL
                .iter()
                .any(|lang| p.join(lang.file_name()).is_file())
        };
        if has_code(&root) {
            roots.push((name.to_owned(), root));
        } else {
            for host in ["linux", "windows"] {
                let folder = root.join(host);
                if target.is_none_or(|t| t == host) && has_code(&folder) {
                    roots.push((name.to_owned(), folder));
                }
            }
        }
    }
    roots
}

pub fn detect_all(app: &Path) -> Result<Vec<(Language, PathBuf)>, String> {
    detect(app, None)
}

pub(super) fn detect_for_target(
    app: &Path,
    target: &str,
) -> Result<Vec<(Language, PathBuf)>, String> {
    let host = if target.contains("windows") {
        "windows"
    } else if target.contains("linux") && !target.contains("android") {
        "linux"
    } else {
        "other"
    };
    detect(app, Some(host))
}

pub(super) fn detect(app: &Path, target: Option<&str>) -> Result<Vec<(Language, PathBuf)>, String> {
    let mut found = Vec::new();
    let providers = provider_roots_for(app, target);
    for folder in std::iter::once(app).chain(providers.iter().map(|(_, dir)| dir.as_path())) {
        for lang in Language::ALL {
            let path = folder.join(lang.file_name());
            if path.is_file() {
                found.push((lang, path));
            }
        }
    }
    Language::check_large_runtimes(&found)?;
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_selected_host_builds_the_native_provider() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("app.json"), r#"{"packages":["local/stock"]}"#).unwrap();
        let stock = root.join("modules/stock");
        std::fs::create_dir_all(stock.join("linux")).unwrap();
        std::fs::write(
            stock.join("module.contract"),
            "module:\n  async tally() -> number\n",
        )
        .unwrap();
        let entry = stock.join("linux/app.rs");
        std::fs::write(&entry, "exact_app::export!(Count: tally);").unwrap();
        assert_eq!(
            detect_all_for(root, Host::Linux).unwrap(),
            [(Language::Rust, entry)]
        );
        assert!(detect_all_for(root, Host::Macos).unwrap().is_empty());
        assert!(detect_all_for(root, Host::Web).unwrap().is_empty());
    }
}
