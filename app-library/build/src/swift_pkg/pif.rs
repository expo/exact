//! Swift Build (`.build/manifest.pif`) import graph extraction for `app.swift` packages:
//! resource `.bundle` discovery, `.xcframework` slice selection, Swift macro host plugins,
//! C/C++ header paths and module maps, linker settings, and conditional `-lc++` detection
//! (LLP 1279 D6).

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Outputs extracted from Swift Build's `.build/manifest.pif` for one destination.
#[derive(Clone, Debug, Default)]
pub(crate) struct PifImports {
    pub(crate) swiftc_flags: Vec<String>,
    pub(crate) extra_archives: Vec<PathBuf>,
    pub(crate) link_flags: Vec<String>,
    pub(crate) resource_bundles: Vec<PathBuf>,
    pub(crate) frameworks: Vec<PathBuf>,
}

pub(crate) fn swift_build_supports_swiftbuild() -> bool {
    Command::new("xcrun")
        .args(["swift", "build", "--help"])
        .output()
        .is_ok_and(|o| {
            o.status.success() && String::from_utf8_lossy(&o.stdout).contains("swiftbuild")
        })
}

fn index_xcf_refs(node: &Value, out: &mut BTreeMap<String, PathBuf>) {
    if let (Some(guid), Some(path)) = (
        node.get("guid").and_then(Value::as_str),
        node.get("path").and_then(Value::as_str),
    ) {
        let p = PathBuf::from(path);
        if p.extension().is_some_and(|e| e == "xcframework") {
            out.insert(guid.to_owned(), p);
        }
    }
    if let Some(children) = node.get("children").and_then(Value::as_array) {
        for child in children {
            index_xcf_refs(child, out);
        }
    }
}

fn filter_selected(filters: Option<&Value>, platform: &str, environment: Option<&str>) -> bool {
    let Some(arr) = filters.and_then(Value::as_array) else {
        return true;
    };
    if arr.is_empty() {
        return true;
    }
    arr.iter().any(|f| {
        f.get("platform").and_then(Value::as_str) == Some(platform)
            && f.get("environment").and_then(Value::as_str) == environment
    })
}

fn value_as_str_vec<'a>(val: &'a Value, ctx: &str) -> Result<Vec<&'a str>, String> {
    let arr = val
        .as_array()
        .ok_or_else(|| format!("{ctx}: expected JSON string array"))?;
    arr.iter()
        .map(|v| {
            v.as_str()
                .ok_or_else(|| format!("{ctx}: expected string entry"))
        })
        .collect()
}

/// Parses `.build/manifest.pif` starting at `PACKAGE-TARGET:ExactSwiftDeps` for `(arch, sdk,
/// config_name)` and collects search paths, macro plugins, resource bundles, `.xcframework`
/// slices, and linker settings.
#[allow(clippy::too_many_arguments)]
pub(crate) fn extract_pif_imports(
    manifest_bytes: &[u8],
    build_dir: &Path,
    bin_dir: &Path,
    arch: &str,
    sdk: &str,
    config_name: &str,
    local_pkg_dirs: &[PathBuf],
) -> Result<PifImports, String> {
    let (platform, environment, destination) = match sdk {
        "macosx" => ("macos", None, "macos"),
        "iphoneos" => ("ios", None, "ios"),
        "iphonesimulator" => ("ios", Some("simulator"), "ios-simulator"),
        "watchos" => ("watchos", None, "watchos"),
        "watchsimulator" => ("watchos", Some("simulator"), "watchos-simulator"),
        other => return Err(format!("unsupported SwiftPM destination `{other}`")),
    };

    let suffix = bin_dir
        .file_name()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix(config_name))
        .ok_or_else(|| {
            format!(
                "expected SwiftPM {config_name} products directory, got {}",
                bin_dir.display()
            )
        })?;
    let generated = bin_dir
        .parent()
        .and_then(Path::parent)
        .ok_or("missing SwiftPM output directory")?
        .join(format!("Intermediates.noindex/GeneratedModuleMaps{suffix}"));

    let root_arr: Vec<Value> =
        serde_json::from_slice(manifest_bytes).map_err(|e| format!("parse SwiftPM PIF: {e}"))?;
    let mut targets: BTreeMap<String, &Value> = BTreeMap::new();
    let mut xcf_paths: BTreeMap<String, PathBuf> = BTreeMap::new();
    for obj in &root_arr {
        match obj.get("type").and_then(Value::as_str) {
            Some("target") => {
                if let Some(contents) = obj.get("contents") {
                    if let Some(guid) = contents.get("guid").and_then(Value::as_str) {
                        targets.insert(guid.to_owned(), contents);
                    }
                }
            }
            Some("project") => {
                if let Some(tree) = obj.pointer("/contents/groupTree") {
                    index_xcf_refs(tree, &mut xcf_paths);
                }
            }
            _ => {}
        }
    }

    let mut out = PifImports::default();
    let mut bundles: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut frameworks: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut binaries: BTreeSet<PathBuf> = BTreeSet::new();

    let mut pending = vec!["PACKAGE-TARGET:ExactSwiftDeps".to_owned()];
    let mut seen = BTreeSet::new();
    while let Some(id) = pending.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        let target = targets
            .get(&id)
            .copied()
            .ok_or_else(|| format!("missing SwiftPM target `{id}`"))?;
        let product_type = target.get("productTypeIdentifier").and_then(Value::as_str);
        let configs = target
            .get("buildConfigurations")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let find_cfg = || {
            configs
                .iter()
                .find(|c| c.get("name").and_then(Value::as_str) == Some(config_name))
        };

        if product_type == Some("com.apple.product-type.tool.host-build") {
            if let Some(cfg) = find_cfg() {
                collect_macro_plugin(cfg, bin_dir, config_name, &mut out.swiftc_flags)?;
            }
            continue;
        }
        if let Some(deps) = target.get("dependencies").and_then(Value::as_array) {
            for dep in deps.iter().rev() {
                if filter_selected(dep.get("platformFilters"), platform, environment) {
                    if let Some(guid) = dep.get("guid").and_then(Value::as_str) {
                        pending.push(guid.to_owned());
                    }
                }
            }
        }

        let cfg = find_cfg()
            .ok_or_else(|| format!("missing SwiftPM {config_name} settings for `{id}`"))?;

        let phases = target.get("frameworksBuildPhase").into_iter().chain(
            target
                .get("buildPhases")
                .and_then(Value::as_array)
                .into_iter()
                .flatten(),
        );
        for phase in phases {
            if phase.get("type").and_then(Value::as_str) != Some("com.apple.buildphase.frameworks")
            {
                continue;
            }
            for file in phase
                .get("buildFiles")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if filter_selected(file.get("platformFilters"), platform, environment) {
                    if let Some(r) = file.get("fileReference").and_then(Value::as_str) {
                        if let Some(path) = xcf_paths.get(r) {
                            binaries.insert(path.clone());
                        }
                    }
                }
            }
        }

        if product_type == Some("com.apple.product-type.bundle") {
            let name = cfg
                .pointer("/buildSettings/TARGET_NAME")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("missing bundle name for `{id}`"))?;
            if name.contains('/') || name.contains("..") {
                return Err(format!("invalid SwiftPM bundle name `{name}`"));
            }
            let path = bin_dir.join(format!("{name}.bundle"));
            if path.is_symlink() || !path.is_dir() {
                return Err(format!(
                    "expected SwiftPM resource bundle at {}",
                    path.display()
                ));
            }
            let key = name.to_ascii_lowercase();
            if let Some(other) = bundles.get(&key) {
                if other != &path {
                    return Err(format!(
                        "duplicate SwiftPM resource bundle `{name}`: {} and {}",
                        other.display(),
                        path.display()
                    ));
                }
            } else {
                bundles.insert(key, path);
            }
        }

        if let Some(imparted) = cfg
            .pointer("/impartedBuildProperties/buildSettings")
            .and_then(Value::as_object)
        {
            for (key, value) in imparted {
                let mut setting = key.as_str();
                if let Some((base, filter)) = key.split_once("[__platform_filter=") {
                    let mut dests = filter.trim_end_matches(']').split(';');
                    if !dests.any(|d| d == destination) {
                        continue;
                    }
                    setting = base;
                }
                if matches!(
                    setting,
                    "HEADER_SEARCH_PATHS" | "OTHER_SWIFT_FLAGS" | "OTHER_LDFLAGS"
                ) {
                    let flags = value_as_str_vec(value, &format!("{id} {key}"))?;
                    apply_setting(
                        setting,
                        flags,
                        &generated,
                        platform == "macos",
                        &mut out.swiftc_flags,
                        &mut out.link_flags,
                    )?;
                }
            }
        }
    }

    for xcf in binaries {
        select_xcframework(
            &xcf,
            build_dir,
            local_pkg_dirs,
            arch,
            platform,
            environment,
            &mut frameworks,
            &mut out,
        )?;
    }

    out.resource_bundles = bundles.into_values().collect();
    for fw in frameworks.into_values() {
        let parent = fw
            .parent()
            .ok_or_else(|| format!("framework {} has no parent directory", fw.display()))?;
        let name = fw
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("non-UTF-8 framework name: {}", fw.display()))?;
        let parent_str = parent.display().to_string();
        append_once(&mut out.swiftc_flags, &["-F", &parent_str]);
        append_once(&mut out.link_flags, &["-F", &parent_str]);
        append_once(&mut out.link_flags, &["-framework", name]);
        out.frameworks.push(fw);
    }
    if !out.frameworks.is_empty() {
        append_once(&mut out.link_flags, &["-ObjC"]);
    }

    Ok(out)
}

fn collect_macro_plugin(
    cfg: &Value,
    bin_dir: &Path,
    config_name: &str,
    swiftc_flags: &mut Vec<String>,
) -> Result<(), String> {
    let Some(names) = cfg.pointer("/buildSettings/SWIFT_IMPLEMENTS_MACROS_FOR_MODULE_NAMES") else {
        return Ok(());
    };
    let modules = value_as_str_vec(names, "SWIFT_IMPLEMENTS_MACROS_FOR_MODULE_NAMES")?;
    let name = cfg
        .pointer("/buildSettings/TARGET_NAME")
        .and_then(Value::as_str)
        .ok_or("missing SwiftPM macro target name")?;
    if Path::new(name).file_name() != Some(OsStr::new(name)) || name.contains('#') {
        return Err(format!("invalid SwiftPM macro target `{name}`"));
    }
    let exe = bin_dir.with_file_name(config_name).join(name);
    if exe.is_symlink() || !exe.is_file() {
        return Err(format!(
            "missing SwiftPM host macro executable at {}",
            exe.display()
        ));
    }
    for module in modules {
        if module.is_empty() || !module.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return Err(format!("invalid SwiftPM macro module `{module}`"));
        }
        append_once(
            swiftc_flags,
            &[
                "-load-plugin-executable",
                &format!("{}#{module}", exe.display()),
            ],
        );
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn select_xcframework(
    xcf_path: &Path,
    build_dir: &Path,
    local_pkg_dirs: &[PathBuf],
    arch: &str,
    platform: &str,
    variant: Option<&str>,
    frameworks: &mut BTreeMap<String, PathBuf>,
    out: &mut PifImports,
) -> Result<(), String> {
    let canon = xcf_path
        .canonicalize()
        .map_err(|e| format!("{}: {e}", xcf_path.display()))?;
    let build_canon = build_dir
        .canonicalize()
        .unwrap_or_else(|_| build_dir.to_path_buf());
    let mut allowed = canon.starts_with(build_canon.join("artifacts"))
        || canon.starts_with(build_canon.join("checkouts"));
    for pkg in local_pkg_dirs {
        let pkg_canon = pkg.canonicalize().unwrap_or_else(|_| pkg.clone());
        allowed |= canon.starts_with(pkg_canon);
    }
    if !allowed {
        return Err(format!(
            "{} lies outside declared local Swift packages and SwiftPM dependencies.",
            canon.display()
        ));
    }
    let plist = canon.join("Info.plist");
    if plist.is_symlink() || !plist.is_file() {
        return Err(format!(
            "{} is missing Info.plist or is a symlink.",
            canon.display()
        ));
    }
    let plutil = Command::new("/usr/bin/plutil")
        .args(["-extract", "AvailableLibraries", "json", "-o", "-"])
        .arg(&plist)
        .output()
        .map_err(|e| format!("plutil {}: {e}", plist.display()))?;
    if !plutil.status.success() {
        return Err(format!(
            "plutil {}: {}",
            plist.display(),
            String::from_utf8_lossy(&plutil.stderr).trim()
        ));
    }
    let libs: Vec<Value> = serde_json::from_slice(&plutil.stdout)
        .map_err(|e| format!("parse {}: {e}", plist.display()))?;
    let mut matches = libs.iter().filter(|l| {
        l.get("SupportedPlatform").and_then(Value::as_str) == Some(platform)
            && l.get("SupportedPlatformVariant").and_then(Value::as_str) == variant
            && l.get("SupportedArchitectures")
                .and_then(Value::as_array)
                .is_some_and(|arches| arches.iter().any(|a| a.as_str() == Some(arch)))
    });
    let dest = format!("{arch} {platform} {}", variant.unwrap_or("device"));
    let lib = matches
        .next()
        .ok_or_else(|| format!("{} has no slice for {dest}.", canon.display()))?;
    if matches.next().is_some() {
        return Err(format!(
            "{} has multiple slices for {dest}.",
            canon.display()
        ));
    }
    let lib_id = lib
        .get("LibraryIdentifier")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{}: slice missing LibraryIdentifier", plist.display()))?;
    let lib_path = lib
        .get("LibraryPath")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{}: slice missing LibraryPath", plist.display()))?;
    let headers_path = lib.get("HeadersPath").and_then(Value::as_str);

    let slice_dir = safe_child(&canon, lib_id, true)?;
    if lib_path.ends_with(".framework") {
        let fw = safe_child(&slice_dir, lib_path, true)?;
        let stem = fw
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("non-UTF-8 framework name")?;
        let key = stem.to_ascii_lowercase();
        if let Some(prev) = frameworks.get(&key) {
            if prev != &fw {
                return Err(format!(
                    "duplicate framework `{stem}`: {} and {}",
                    prev.display(),
                    fw.display()
                ));
            }
        } else {
            frameworks.insert(key, fw);
        }
    } else if lib_path.ends_with(".a") {
        let archive = safe_child(&slice_dir, lib_path, false)?;
        if !out.extra_archives.contains(&archive) {
            out.extra_archives.push(archive);
        }
        if let Some(headers) = headers_path {
            let hdr_dir = safe_child(&slice_dir, headers, true)?;
            append_once(
                &mut out.swiftc_flags,
                &["-Xcc", &format!("-I{}", hdr_dir.display())],
            );
        }
    } else {
        return Err(format!(
            "{} slice `{lib_path}` must be a .framework or .a library.",
            canon.display()
        ));
    }
    Ok(())
}

fn safe_child(root: &Path, name: &str, expect_dir: bool) -> Result<PathBuf, String> {
    let p = root.join(name);
    let ok_name =
        Path::new(name).components().count() == 1 && p.file_name() == Some(OsStr::new(name));
    let ok_kind = if expect_dir { p.is_dir() } else { p.is_file() };
    if !ok_name || p.is_symlink() || !ok_kind {
        return Err(format!(
            "expected a {} inside {} for `{name}`",
            if expect_dir { "directory" } else { "file" },
            root.display()
        ));
    }
    Ok(p)
}

fn append_once(args: &mut Vec<String>, group: &[&str]) {
    if !args.windows(group.len()).any(|w| w == group) {
        args.extend(group.iter().map(|s| (*s).to_owned()));
    }
}

fn apply_setting(
    name: &str,
    flags: Vec<&str>,
    generated: &Path,
    mac: bool,
    search: &mut Vec<String>,
    links: &mut Vec<String>,
) -> Result<(), String> {
    let is_lib_flag = |flag: &str| {
        flag.strip_prefix("-l").is_some_and(|lib| {
            !lib.is_empty()
                && !lib.starts_with('-')
                && !flag.starts_with("-load-")
                && lib
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_+.-".contains(&b))
        })
    };
    let mut iter = flags.into_iter();
    while let Some(flag) = iter.next() {
        match name {
            "HEADER_SEARCH_PATHS" if Path::new(flag).is_absolute() => {
                append_once(search, &["-Xcc", &format!("-I{flag}")]);
            }
            "OTHER_SWIFT_FLAGS" if flag == "-Xcc" => {
                if let Some(next) = iter.next() {
                    if let Some(map) = next.strip_prefix("-fmodule-map-file=") {
                        let resolved =
                            map.replace("$(GENERATED_MODULEMAP_DIR)", &generated.to_string_lossy());
                        if !Path::new(&resolved).is_file() {
                            return Err(format!("missing SwiftPM module map `{resolved}`"));
                        }
                        append_once(search, &["-Xcc", &format!("-fmodule-map-file={resolved}")]);
                    }
                }
            }
            "OTHER_SWIFT_FLAGS" if flag.starts_with("-cxx-interoperability-mode=") => {
                append_once(search, &[flag]);
            }
            "OTHER_SWIFT_FLAGS" if mac && flag.starts_with("-I/") => {
                append_once(search, &["-Xcc", flag]);
            }
            "OTHER_LDFLAGS" if mac && flag.starts_with("-L/") => {
                append_once(links, &[flag]);
            }
            "OTHER_LDFLAGS" if matches!(flag, "-framework" | "-weak_framework") => {
                let fw = iter.next().ok_or("missing SwiftPM framework name")?;
                append_once(links, &[flag, fw]);
            }
            "OTHER_LDFLAGS" if is_lib_flag(flag) => {
                append_once(links, &[flag]);
            }
            _ => {}
        }
    }
    Ok(())
}

/// Inspects undefined symbols in a static archive or framework binary to decide whether C++
/// runtime linkage (`-lc++`) is actually needed. Returns `false` for pure Swift or C archives.
pub(crate) fn binary_needs_libcxx(path: &Path) -> bool {
    let Ok(out) = Command::new("xcrun").args(["nm", "-u"]).arg(path).output() else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().any(|line| {
        let sym = line.trim();
        sym == "___gxx_personality_v0"
            || sym.starts_with("___cxa_")
            || sym.starts_with("__ZNSt")
            || sym.starts_with("__ZSt")
            || sym.starts_with("__ZTVN10__cxxabiv1")
            || sym.starts_with("__Znwm")
            || sym.starts_with("__Znam")
            || sym.starts_with("__ZdlPv")
            || sym.starts_with("__ZdaPv")
    })
}

/// Returns true if a `.framework` binary is a static archive (`!<arch>\n`) rather than a dylib.
pub(crate) fn framework_is_static(framework: &Path) -> bool {
    let Some(stem) = framework.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    let bin = framework.join(stem);
    let Ok(mut f) = fs::File::open(&bin) else {
        return false;
    };
    let mut magic = [0u8; 8];
    if f.read_exact(&mut magic).is_err() {
        return false;
    }
    if &magic == b"!<arch>\n" {
        return true;
    }
    Command::new("/usr/bin/file")
        .arg("-b")
        .arg(&bin)
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("ar archive"))
}
