//! Shared admission and native shared-library build for Linux and Windows compiled app code
//! (`app.rs`, `app.c`, LLP 1279 D2, D5, D6).
use crate::{
    c::{find_msvc_tool, find_unix_cc},
    check_sources, detect_for, grants, lock_work, plain_http, run, sends, sources, uses_direct,
    write_changed, write_entry, ContractPlans, CrateType, Host, Language, Package,
};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Exported C symbol that returns the `AppLibraries` table in a desktop app-code library.
pub const EXPORT: &str = "exact_app_libraries";

/// File name of the compiled app-code shared library beside the host executable.
pub const fn library_file(host: Host) -> &'static str {
    match host {
        Host::Windows => "exact_app_code.dll",
        _ => "libexact_app_code.so",
    }
}

/// Summary of an admitted compiled app-code file on a desktop host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopAppCode {
    pub language: Language,
    /// All sources exported by `app.rs` or `app.c`.
    pub exported: Vec<String>,
    /// Sources declared by this host's plan that `app.rs` or `app.c` owns.
    pub owned: Vec<String>,
    /// Sources declared by this host's plan that remain for `app.ts`.
    pub script_sources: Vec<String>,
    /// Whether `app.ts` imports direct functions (`exact:app` / `exact:table`) from `app.rs`.
    pub uses_direct: bool,
    /// Whether the compiled library is actually used by this host's plan.
    pub used: bool,
    /// Whether `app.json` grants `net.fetch`.
    pub sends_http: bool,
    /// Whether `app.json` grants plain `http://` `net.fetch`.
    pub sends_plain_http: bool,
}

impl DesktopAppCode {
    pub fn file_name(&self) -> &'static str {
        self.language.file_name()
    }
}

/// Whether `app`'s compiled code answers any source or direct function for `plan_sources`.
pub fn uses_any(app: &Path, plan_sources: &[String]) -> bool {
    let Ok(own) = sources(app) else {
        return false;
    };
    if plan_sources
        .iter()
        .any(|name| own.iter().any(|source| source == name))
    {
        return true;
    }
    !plan_sources.is_empty() && uses_direct(app)
}

/// Checks compiled app code beside `app.contract` for Linux or Windows. Returns `Ok(None)` when
/// no compiled app-code file exists.
pub fn check_desktop(
    app: &Path,
    host: Host,
    manifest: &serde_json::Value,
    plan_sources: &[String],
    collection: bool,
) -> Result<Option<DesktopAppCode>, String> {
    let Some((language, _)) = detect_for(app, host)? else {
        return Ok(None);
    };
    let file = language.file_name();
    if collection {
        return Err(format!(
            "Use {file} in a standalone app without collections."
        ));
    }
    if app.join("delivery.json").exists() {
        return Err(format!(
            "An app with {file} takes no signed updates yet. Remove delivery.json."
        ));
    }
    if host == Host::Linux && manifest.pointer("/host/linux/updates").is_some() {
        return Err(format!(
            "An app with {file} takes no signed updates yet. Remove host.linux.updates from app.json."
        ));
    }
    if manifest
        .pointer("/rust/module/package")
        .and_then(|v| v.as_str())
        .is_some()
        && !crate::drawing_only_module(app)
    {
        return Err(format!(
            "Use either {file} or rust.module.package, not both."
        ));
    }
    let data_actor = manifest["dataActor"].as_object().is_some_and(|obj| {
        obj.get("sources")
            .and_then(|v| v.as_array())
            .is_some_and(|arr| !arr.is_empty())
            || !obj.is_empty()
    });
    if data_actor {
        return Err(format!("Remove dataActor from app.json when using {file}."));
    }

    grants(manifest)?;
    crate::check_service_grants(app, manifest, Some(host))?;
    let store_sources: Vec<String> = if host == Host::Linux {
        manifest
            .pointer("/host/linux/store/sources")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect()
    } else {
        Vec::new()
    };
    let app_plan_sources: Vec<String> = plan_sources
        .iter()
        .filter(|name| !store_sources.iter().any(|s| s == *name))
        .cloned()
        .collect();
    let exported = check_sources(app, language, &app_plan_sources)?;
    if let Some(overlap) = exported
        .iter()
        .find(|name| store_sources.iter().any(|s| s == *name))
    {
        return Err(format!(
            "{file} and host.linux.store both answer `{overlap}`. Remove it from {file}."
        ));
    }
    let owned: Vec<String> = app_plan_sources
        .iter()
        .filter(|name| exported.iter().any(|e| e == *name))
        .cloned()
        .collect();
    let script_sources: Vec<String> = app_plan_sources
        .iter()
        .filter(|name| !owned.iter().any(|o| o == *name))
        .cloned()
        .collect();
    let has_ts = app.join("app.ts").is_file();
    if let Some(missing) = script_sources.first().filter(|_| !has_ts) {
        return Err(format!("Export `{missing}` from {file} or add app.ts."));
    }
    let direct = language == Language::Rust && uses_direct(app);
    let used = !owned.is_empty() || (!app_plan_sources.is_empty() && direct);
    let sends_http = sends(manifest) || crate::opens_sockets(manifest);
    let sends_plain_http = plain_http(manifest)? != exact_grants::PlainHttp::NONE;
    Ok(Some(DesktopAppCode {
        language,
        exported,
        owned,
        script_sources,
        uses_direct: direct,
        used,
        sends_http,
        sends_plain_http,
    }))
}

/// Compiles `app.rs` or `app.c` into a shared library at `out_lib` exporting only
/// `exact_app_libraries`, and returns the source files it was compiled from.
pub fn build_shared(
    app: &Path,
    root: &Path,
    work: &Path,
    host: Host,
    target: &str,
    manifest: &serde_json::Value,
    plans: Option<&ContractPlans>,
    release: bool,
    out_lib: &Path,
) -> Result<Vec<PathBuf>, String> {
    let lock = lock_work(work)?;
    let Some((lang, _)) = detect_for(app, host)? else {
        return Err(format!("compiled app code is missing in {}", app.display()));
    };
    let file = lang.file_name();
    let expected = sources(app)?;
    let entry = write_entry(work, manifest, &expected)?;
    if let Some(parent) = out_lib.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }

    let env: &[(&str, &str)] = if target.contains("windows-msvc") {
        &[(
            "CARGO_ENCODED_RUSTFLAGS",
            "-C\x1ftarget-feature=+crt-static",
        )]
    } else {
        &[]
    };
    let built = Package {
        app,
        root,
        work,
        target,
        crate_type: CrateType::StaticLib,
        env,
        plans,
    }
    .build_with_lock(release, &lock)?;
    let archive = built.library;

    if target.contains("windows-msvc") {
        link_windows_msvc(work, target, release, &entry, &archive, out_lib, file)?;
    } else {
        link_unix(work, target, release, &entry, &archive, out_lib, file)?;
    }
    Ok(built.files)
}

fn link_unix(
    work: &Path,
    target: &str,
    release: bool,
    entry: &Path,
    archive: &Path,
    out_lib: &Path,
    file: &str,
) -> Result<(), String> {
    let map = work.join("exports.map");
    write_changed(
        &map,
        &format!("{{\n  global: {EXPORT};\n  local: *;\n}};\n"),
    )?;
    let cc = find_unix_cc(target, &[]);
    let mut link = Command::new(&cc);
    link.args(["-shared", "-fPIC", if release { "-O2" } else { "-O0" }]);
    if target.contains("apple-darwin") {
        link.args([
            "-Wl,-dead_strip",
            &format!("-Wl,-exported_symbol,_{EXPORT}"),
        ])
        .arg(entry)
        .arg(archive)
        .arg("-o")
        .arg(out_lib);
    } else {
        link.args([
            "-Wl,--gc-sections",
            &format!("-Wl,--version-script={}", map.display()),
            "-Wl,--exclude-libs,ALL",
        ])
        .args(release.then_some("-Wl,--strip-all"))
        .arg(entry)
        .arg(archive)
        .args(["-lm", "-ldl", "-lpthread", "-o"])
        .arg(out_lib);
    }
    run(link, &format!("link {file}"))
}

fn link_windows_msvc(
    work: &Path,
    target: &str,
    release: bool,
    entry: &Path,
    archive: &Path,
    out_lib: &Path,
    file: &str,
) -> Result<(), String> {
    let cl_tool = find_msvc_tool(target, "cl.exe")?;
    let link_tool = find_msvc_tool(target, "link.exe")?;

    let entry_obj = crate::c::msvc_path(&work.join("entry.obj"));
    let entry_msvc = crate::c::msvc_path(entry);
    let archive_msvc = crate::c::msvc_path(archive);
    let out_msvc = crate::c::msvc_path(out_lib);
    let implib_msvc = crate::c::msvc_path(&work.join("exact_app_code.imp.lib"));
    let pdb_msvc = crate::c::msvc_path(&work.join("exact_app_code.pdb"));
    let mut fo = OsString::from("/Fo");
    fo.push(&entry_obj);
    let mut cl = cl_tool.to_command();
    cl.args(["/nologo", "/c", "/MT", "/Gy"])
        .arg(if release { "/O2" } else { "/Od" })
        .arg(&fo)
        .arg(&entry_msvc);
    run(cl, &format!("compile {file} entry"))?;

    let mut out_arg = OsString::from("/OUT:");
    out_arg.push(&out_msvc);
    let mut implib_arg = OsString::from("/IMPLIB:");
    implib_arg.push(&implib_msvc);
    let mut pdb_arg = OsString::from("/PDB:");
    pdb_arg.push(&pdb_msvc);

    let mut link = link_tool.to_command();
    link.args(["/nologo", "/DLL", &format!("/EXPORT:{EXPORT}")])
        .args(release.then_some("/OPT:REF"))
        .args(release.then_some("/OPT:ICF"))
        .arg(&out_arg)
        .arg(&implib_arg)
        .arg(&pdb_arg)
        .arg(&entry_obj)
        .arg(&archive_msvc)
        .args([
            "kernel32.lib",
            "advapi32.lib",
            "bcrypt.lib",
            "dbghelp.lib",
            "ntdll.lib",
            "synchronization.lib",
            "userenv.lib",
            "ws2_32.lib",
        ]);
    run(link, &format!("link {file}"))
}
