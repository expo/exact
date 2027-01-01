use super::*;
use syn::visit::Visit;

// The build already reads Cargo dep-info and the compiler dependency records
// into Built.files. Retain author inputs for a later update without recording
// the location of either the checkout or the installed toolchain.
fn record_path(app: &Path, host: Host, entry: &Path, lang: Language) -> PathBuf {
    app.join(".exact/compiled-inputs")
        .join(host.id())
        .join(crate::library_work(app, entry))
        .join(lang.id())
}

pub(in crate::delivery) fn reported(
    app: &Path,
    host: Host,
    entry: &Path,
    lang: Language,
    root: &Path,
) -> Result<Vec<PathBuf>, String> {
    let file = record_path(app, host, entry, lang);
    let bytes = match fs::read(&file) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    let paths: Vec<PathBuf> =
        serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(paths
        .into_iter()
        .filter_map(|p| root.join(p).canonicalize().ok())
        .filter(|p| p.starts_with(root))
        .collect())
}

pub(crate) fn record(
    app: &Path,
    host: Host,
    entry: &Path,
    lang: Language,
    files: &[PathBuf],
) -> Result<(), String> {
    let root = providers::module_folder(entry.parent().unwrap_or(app)).unwrap_or(app);
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let mut relative = BTreeSet::new();
    for path in files {
        let Ok(file) = path.canonicalize() else {
            continue;
        };
        let Ok(rel) = file.strip_prefix(&root) else {
            continue;
        };
        if !rel.starts_with(".exact") && !rel.starts_with("target") && file.is_file() {
            relative.insert(rel.to_owned());
        }
    }
    let dest = record_path(app, host, entry, lang);
    fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
    crate::write_changed(
        &dest,
        &serde_json::to_string(&relative).map_err(|e| e.to_string())?,
    )
}

// A source-only publication can precede the first build on this machine.
pub(super) fn includes(parsed: &syn::File, dir: &Path) -> Vec<PathBuf> {
    #[derive(Default)]
    struct Includes(Vec<String>);
    impl<'ast> Visit<'ast> for Includes {
        fn visit_macro(&mut self, node: &'ast syn::Macro) {
            if node.path.segments.last().is_some_and(|s| {
                matches!(
                    s.ident.to_string().as_str(),
                    "include_str" | "include_bytes" | "include"
                )
            }) {
                if let Ok(path) = node.parse_body::<syn::LitStr>() {
                    self.0.push(path.value());
                }
            }
        }
    }
    let mut includes = Includes::default();
    includes.visit_file(parsed);
    includes.0.into_iter().map(|name| dir.join(name)).collect()
}
