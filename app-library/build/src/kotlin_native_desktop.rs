//! Linux and Windows desktop C-shim compilation and shared-library linking helpers for
//! Kotlin/Native 2.5.0 (`linux_arm64`, `linux_x64`, `mingw_x64`) (LLP 1279 D6).

use crate::{
    c::find_unix_cc,
    codegen_kotlin_native, env_value, kotlin, kotlin_maven,
    kotlin_native::{
        ensure_exact_app_native_klib, ensure_generated_native_klib, find_kotlin_native_tools,
        kn_target_for, prepare_native_cinterop_and_klibs, render_kotlin_native_generated,
        KotlinNativeTools,
    },
    run, write_changed, Language, Package,
};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Locates Kotlin/Native's bundled MinGW `gcc.exe` (or `clang.exe`) inside `KONAN_DATA_DIR`.
pub(crate) fn find_kn_mingw_gcc(tools: &KotlinNativeTools) -> Result<PathBuf, String> {
    let deps = tools.konan_data_dir.join("dependencies");
    if let Ok(entries) = fs::read_dir(&deps) {
        let mut dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_dir()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("msys2-mingw-w64-x86_64"))
            })
            .collect();
        dirs.sort();
        for dir in dirs.into_iter().rev() {
            for rel in [
                "bin/gcc.exe",
                "bin/x86_64-w64-mingw32-gcc.exe",
                "bin/clang.exe",
            ] {
                let p = dir.join(rel);
                if p.is_file() {
                    return Ok(p);
                }
            }
        }
    }
    Err(format!(
        "Kotlin/Native MinGW toolchain not found under {}; run konanc once to fetch msys2-mingw-w64-x86_64.",
        deps.display()
    ))
}

/// Locates a C compiler for compiling the Kotlin/Native C11 shim and linking on Linux/Windows.
pub(crate) fn desktop_kn_cc(
    target: &str,
    tools: &KotlinNativeTools,
    env_pairs: &[(&str, &str)],
) -> Result<Command, String> {
    if target.contains("windows") {
        let gcc = find_kn_mingw_gcc(tools)?;
        let mut cmd = Command::new(&gcc);
        if let Some(bin) = gcc.parent() {
            let cur_path = std::env::var_os("PATH").unwrap_or_default();
            let mut merged = std::ffi::OsString::from(bin);
            merged.push(";");
            merged.push(cur_path);
            cmd.env("PATH", merged);
        }
        return Ok(cmd);
    }
    let lower = target.replace('-', "_");
    if let Some(cc) = env_value(env_pairs, &format!("CC_{lower}")) {
        return Ok(Command::new(cc));
    }
    if target.contains("linux") && !cfg!(target_os = "linux") {
        let arch = if target.starts_with("aarch64") {
            "aarch64"
        } else {
            "x86_64"
        };
        let deps = tools.konan_data_dir.join("dependencies");
        if let Ok(entries) = fs::read_dir(&deps) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let s = name.to_string_lossy();
                if s.starts_with(&format!("{arch}-unknown-linux-gnu-gcc")) {
                    let cand = entry.path().join(format!(
                        "{arch}-unknown-linux-gnu/bin/{arch}-unknown-linux-gnu-gcc"
                    ));
                    if cand.is_file() {
                        return Ok(Command::new(cand));
                    }
                    let cand2 = entry
                        .path()
                        .join(format!("bin/{arch}-unknown-linux-gnu-gcc"));
                    if cand2.is_file() {
                        return Ok(Command::new(cand2));
                    }
                }
            }
        }
    }
    Ok(Command::new(find_unix_cc(target, env_pairs)))
}

/// Links a standalone Kotlin/Native shared library (`Cdylib`) on Linux or Windows.
#[allow(clippy::too_many_arguments)]
pub(crate) fn link_desktop_kn_cdylib(
    target: &str,
    tools: &KotlinNativeTools,
    env_pairs: &[(&str, &str)],
    out_dir: &Path,
    release: bool,
    entry_o: &Path,
    kn_archive: &Path,
    extra_objects: &[PathBuf],
    extra_link_flags: &[String],
    export_symbol: &str,
    out_lib: &Path,
) -> Result<(), String> {
    let mut link = desktop_kn_cc(target, tools, env_pairs)?;
    if target.contains("windows") {
        let def = out_dir.join(format!("{export_symbol}.def"));
        write_changed(&def, &format!("EXPORTS\n  {export_symbol}\n"))?;
        link.args([
            "-shared",
            if release { "-O2" } else { "-O1" },
            "-static-libgcc",
            "-static-libstdc++",
            "-Wl,--gc-sections",
        ])
        .args(release.then_some("-Wl,-s"))
        .arg(&def)
        .arg(entry_o)
        .arg(kn_archive)
        .args(extra_objects)
        .args(extra_link_flags)
        .args([
            "-Wl,-Bstatic",
            "-lstdc++",
            "-lwinpthread",
            "-Wl,-Bdynamic",
            "-lbcrypt",
            "-lws2_32",
            "-ladvapi32",
            "-luserenv",
            "-lpsapi",
            "-lole32",
            "-lkernel32",
            "-o",
        ])
        .arg(out_lib);
        run(link, "link app.kt (Kotlin/Native Windows DLL)")
    } else {
        let map = out_dir.join(format!("{export_symbol}.map"));
        write_changed(
            &map,
            &format!("{{\n  global: {export_symbol};\n  local: *;\n}};\n"),
        )?;
        link.args([
            "-shared",
            "-fPIC",
            if release { "-O2" } else { "-O1" },
            "-Wl,--gc-sections",
            &format!("-Wl,--version-script={}", map.display()),
            "-Wl,--exclude-libs,ALL",
        ])
        .args(release.then_some("-Wl,--strip-all"))
        .arg(entry_o)
        .arg(kn_archive)
        .args(extra_objects)
        .args(extra_link_flags)
        .args(["-lstdc++", "-lpthread", "-ldl", "-lm", "-o"])
        .arg(out_lib);
        run(link, "link app.kt (Kotlin/Native Linux SO)")
    }
}

impl Package<'_> {
    /// Builds `exact_app_code.dll` on Windows when `app.kt` (Kotlin/Native `mingw_x64`) is
    /// present, linking the `exact_app_libraries` entry shim with Kotlin/Native's bundled MinGW
    /// toolchain so the resulting PE DLL exports standard x64 C ABI `exact_app_libraries` with
    /// zero MSVC/MinGW CRT conflict.
    pub(crate) fn build_kotlin_windows_dll(
        &self,
        release: bool,
        entry_c: &Path,
        other_archives: &[PathBuf],
        other_link_flags: &[String],
        out_lib: &Path,
    ) -> Result<Vec<PathBuf>, String> {
        let plans = self
            .plans
            .ok_or_else(|| "app.kt requires compiled Contract plans for exact.types.".to_owned())?;
        let tools = find_kotlin_native_tools(self.env)?;
        let kn_target = kn_target_for(self.target)?;
        let mode = if release { "release" } else { "debug" };
        let use_caches = !release;
        let out_dir = self.work.join("kotlin-native").join(self.target).join(mode);
        fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;

        let source = self.app.join(Language::Kotlin.file_name());
        let cfg = kotlin_maven::load_kotlin_config(self.app, self.target)?;
        let all_sources = kotlin::collect_kotlin_sources(self.app, &source, &cfg)?;
        let (sdk_klib, sdk_cache, sdk_stamp) =
            ensure_exact_app_native_klib(self.root, self.work, &tools, kn_target, use_caches)?;
        let (types_src, entry_kt_src, app_ir) =
            render_kotlin_native_generated(self.app, plans, self.target)?;
        let (types_klib, types_cache) = ensure_generated_native_klib(
            &out_dir.join("types"),
            "exact-types",
            "ExactTypes.kt",
            &types_src,
            &sdk_klib,
            sdk_cache.as_deref(),
            &sdk_stamp,
            &tools,
            kn_target,
            use_caches,
        )?;
        let pkg_built =
            if let Some(pkg_src) = kotlin::render_used_kotlin_packages(self.app, Some(plans))? {
                Some(ensure_generated_native_klib(
                    &out_dir.join("packages"),
                    "exact-packages",
                    "ExactPackages.kt",
                    &pkg_src,
                    &sdk_klib,
                    sdk_cache.as_deref(),
                    &sdk_stamp,
                    &tools,
                    kn_target,
                    use_caches,
                )?)
            } else {
                None
            };
        let deps = prepare_native_cinterop_and_klibs(
            self.app,
            self.work,
            self.target,
            kn_target,
            &cfg,
            &tools,
            self.env,
            use_caches,
            release,
        )?;

        let entry_kt = crate::c::msvc_path(&out_dir.join("ExactNativeEntry.kt"));
        write_changed(&entry_kt, &entry_kt_src)?;
        let kt_entry_c_src = codegen_kotlin_native::render_kotlin_native_entry_c(&app_ir);
        let kt_entry_c = out_dir.join("exact_kotlin_native_entry.c");
        write_changed(&kt_entry_c, &kt_entry_c_src)?;

        let kn_base = out_dir.join("exact_kn");
        let kn_archive = out_dir.join("libexact_kn.a");
        let mut cmd = Command::new(&tools.konanc);
        tools.configure_cmd(&mut cmd);
        cmd.args(["-target", kn_target, "-p", "static"]);
        if release {
            cmd.arg("-opt");
        } else {
            cmd.arg("-g");
            if let Some(stdlib_cache) = tools.prebuilt_cache_dir(kn_target, false) {
                cmd.arg(format!("-Xcache-directory={}", stdlib_cache.display()));
            }
            if let Some(ref sc) = sdk_cache {
                cmd.arg(format!("-Xcache-directory={}", sc.display()));
            }
            if let Some(ref tc) = types_cache {
                cmd.arg(format!("-Xcache-directory={}", tc.display()));
            }
            if let Some((_, Some(ref pc))) = pkg_built {
                cmd.arg(format!("-Xcache-directory={}", pc.display()));
            }
            for cd in &deps.cache_dirs {
                cmd.arg(format!("-Xcache-directory={}", cd.display()));
            }
        }
        cmd.arg("-l").arg(&sdk_klib).arg("-l").arg(&types_klib);
        if let Some((ref pk, _)) = pkg_built {
            cmd.arg("-l").arg(pk);
        }
        for k in &deps.klibs {
            cmd.arg("-l").arg(k);
        }
        cmd.args(&cfg.flags)
            .arg("-o")
            .arg(&kn_base)
            .args(&all_sources)
            .arg(&entry_kt);
        run(cmd, "compile app.kt (Kotlin/Native Windows)")?;

        let kt_entry_o = out_dir.join("exact_kotlin_native_entry.o");
        let mut cc = desktop_kn_cc(self.target, &tools, self.env)?;
        cc.args(["-std=c11", if release { "-Os" } else { "-O1" }])
            .arg("-I")
            .arg(self.root.join("app-library/abi/include"))
            .arg("-I")
            .arg(self.root.join("app-library/kotlin/shim"))
            .arg("-c")
            .arg(&kt_entry_c)
            .arg("-o")
            .arg(&kt_entry_o);
        run(cc, "compile Kotlin/Native Windows ABI shim")?;

        let desktop_entry_o = out_dir.join("desktop_entry.o");
        let mut cc2 = desktop_kn_cc(self.target, &tools, self.env)?;
        cc2.args(["-std=c11", if release { "-Os" } else { "-O1" }])
            .arg("-c")
            .arg(entry_c)
            .arg("-o")
            .arg(&desktop_entry_o);
        run(cc2, "compile Windows desktop entry")?;

        let mut extra_objs = vec![desktop_entry_o];
        extra_objs.extend(deps.extra_objects);
        extra_objs.extend_from_slice(other_archives);

        let mut extra_flags = deps.link_flags;
        extra_flags.extend_from_slice(other_link_flags);

        link_desktop_kn_cdylib(
            self.target,
            &tools,
            self.env,
            &out_dir,
            release,
            &kt_entry_o,
            &kn_archive,
            &extra_objs,
            &extra_flags,
            crate::desktop::EXPORT,
            out_lib,
        )?;

        let mut watch_set = BTreeSet::new();
        for s in all_sources {
            watch_set.insert(s);
        }
        for w in cfg.watch {
            watch_set.insert(w);
        }
        for w in deps.watch_files {
            watch_set.insert(w);
        }
        for cf in &plans.contract_files {
            watch_set.insert(cf.canonicalize().unwrap_or_else(|_| cf.clone()));
        }
        Ok(watch_set.into_iter().collect())
    }
}
