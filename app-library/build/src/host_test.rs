//! Builds and caches a host-native loadable shared library (`dylib`/`so`/`dll`) for `exact test`
//! using the same shared work folder as `exact check` (LLP 1279.000 D6).

use crate::{
    cargo_toml, check_work_dir, codegen, direct, fingerprint, host_target, lock_work,
    ContractPlans, CrateType, Host, Language, Package,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Result of preparing a compiled app library for hostless `exact test`.
#[derive(Clone, Debug)]
pub struct BuiltHostLibrary {
    pub language: Language,
    pub library: PathBuf,
    pub files: Vec<PathBuf>,
    pub rebuilt: bool,
}

/// Builds (or reuses from the shared `exact check` work directory) a dynamically loadable library
/// for the current machine. An unchanged second run skips Cargo, clang, and swiftc completely.
pub fn build_host_library(
    app: &Path,
    root: &Path,
    plans: Option<&ContractPlans>,
) -> Result<BuiltHostLibrary, String> {
    let Some((lang, source)) = crate::detect_for(app, Host::Hostless)? else {
        return Err(format!("no compiled app code file in {}", app.display()));
    };
    if lang == Language::Swift && !cfg!(target_os = "macos") {
        return Err("exact test can build app.swift only on macOS.".into());
    }
    let work = check_work_dir(app);
    let lock = lock_work(&work)?;
    let target = host_target();
    let app_canon = app.canonicalize().unwrap_or_else(|_| app.to_path_buf());
    let source_canon = source.canonicalize().unwrap_or(source);
    let cache_dir = work.join("host-test");
    let stamp_path = cache_dir.join("stamp.txt");
    let deps_path = cache_dir.join("deps.txt");
    let ext = Path::new(CrateType::Cdylib.artifact(&target))
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("so");

    let types_src = if lang == Language::Rust {
        let plans = plans
            .ok_or_else(|| "app.rs requires compiled Contract plans for exact_types.".to_owned())?;
        let rs_text = fs::read_to_string(&source_canon)
            .map_err(|e| format!("{}: {e}", source_canon.display()))?;
        let decl = direct::parse_export_header(&rs_text)?;
        let direct_surface = direct::inspect_for_build(&app_canon, &rs_text)?;
        Some(codegen::render_types_crate(plans, &decl, &direct_surface)?)
    } else {
        None
    };

    if let Ok(saved_deps) = read_deps(&deps_path) {
        if saved_deps.iter().all(|p| p.is_file()) {
            if let Ok(stamp) = compute_stamp(
                &app_canon,
                root,
                lang,
                &target,
                &source_canon,
                types_src.as_deref(),
                &saved_deps,
            ) {
                let hex = stamp.trim();
                let cached_lib = cache_dir.join(format!("libexact_app_code-{hex}.{ext}"));
                if cached_lib.is_file()
                    && fs::read_to_string(&stamp_path).ok().as_deref() == Some(stamp.as_str())
                {
                    return Ok(BuiltHostLibrary {
                        language: lang,
                        library: cached_lib,
                        files: saved_deps,
                        rebuilt: false,
                    });
                }
            }
        }
    }

    let built = Package {
        app,
        root,
        work: &work,
        target: &target,
        crate_type: CrateType::Cdylib,
        env: &[],
        plans,
    }
    .build_with_lock(false, &lock)?;

    fs::create_dir_all(&cache_dir).map_err(|e| format!("{}: {e}", cache_dir.display()))?;
    let mut deps: Vec<PathBuf> = built
        .files
        .into_iter()
        .filter(|p| p.is_file())
        .map(|p| p.canonicalize().unwrap_or(p))
        .collect();
    deps.sort();
    deps.dedup();
    let deps_text: String = deps
        .iter()
        .map(|p| format!("{}\n", p.to_string_lossy()))
        .collect();
    fs::write(&deps_path, deps_text.as_bytes())
        .map_err(|e| format!("{}: {e}", deps_path.display()))?;

    let stamp = compute_stamp(
        &app_canon,
        root,
        lang,
        &target,
        &source_canon,
        types_src.as_deref(),
        &deps,
    )?;
    let hex = stamp.trim();
    let cached_lib = cache_dir.join(format!("libexact_app_code-{hex}.{ext}"));
    let tmp_lib = cache_dir.join(format!("libexact_app_code-{hex}.tmp.{ext}"));
    fs::copy(&built.library, &tmp_lib).map_err(|e| {
        format!(
            "copy {} -> {}: {e}",
            built.library.display(),
            tmp_lib.display()
        )
    })?;
    fs::rename(&tmp_lib, &cached_lib)
        .map_err(|e| format!("rename {}: {e}", cached_lib.display()))?;

    if let Ok(entries) = fs::read_dir(&cache_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p != cached_lib
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("libexact_app_code-") && n.ends_with(ext))
            {
                let _ = fs::remove_file(p);
            }
        }
    }
    fs::write(&stamp_path, stamp.as_bytes())
        .map_err(|e| format!("{}: {e}", stamp_path.display()))?;

    Ok(BuiltHostLibrary {
        language: lang,
        library: cached_lib,
        files: deps,
        rebuilt: true,
    })
}

fn read_deps(path: &Path) -> Result<Vec<PathBuf>, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    Ok(text
        .lines()
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .collect())
}

fn compute_stamp(
    app: &Path,
    root: &Path,
    lang: Language,
    target: &str,
    source: &Path,
    types_src: Option<&str>,
    deps: &[PathBuf],
) -> Result<String, String> {
    let mut extra = vec!["host-test-v1", lang.id(), target];
    if let Some(types) = types_src {
        extra.push(types);
    }
    let mut content = vec![source.to_path_buf()];
    if lang == Language::Rust {
        let author = cargo_toml::load(app)?;
        content.extend(author.files);
    }
    let mut meta: Vec<PathBuf> = deps.to_vec();
    let abi_h = root.join("app-library/abi/include/exact_library.h");
    if abi_h.is_file() {
        meta.push(abi_h);
    }
    if lang == Language::C {
        let app_h = root.join("app-library/c/exact_app.h");
        if app_h.is_file() {
            meta.push(app_h);
        }
    }
    let meta_refs: Vec<&Path> = meta.iter().map(PathBuf::as_path).collect();
    fingerprint(&extra, &meta_refs, &content)
}
