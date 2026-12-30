//! C compilation for `app.c` across Apple, Android, Linux, Windows MSVC, and freestanding
//! `wasm32` targets.
use crate::{
    apple_target, apple_triple, depends, env_value, is_system_path, lock_work, run, write_depfile,
    Package,
};
use std::{
    collections::BTreeSet,
    ffi::OsString,
    fs,
    path::{Component, Path, PathBuf},
    process::Command,
};

pub(crate) fn find_unix_cc(target: &str, env: &[(&str, &str)]) -> String {
    let lower = target.replace('-', "_");
    if let Some(cc) = env_value(env, &format!("CC_{lower}")) {
        return cc.to_owned();
    }
    if target.contains("-linux-") && !target.contains("android") {
        for candidate in ["cc", "clang"] {
            if Command::new(candidate)
                .arg("--version")
                .output()
                .is_ok_and(|o| o.status.success())
            {
                return candidate.to_owned();
            }
        }
        return "cc".to_owned();
    }
    "clang".to_owned()
}

pub(crate) fn msvc_path(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{unc}"))
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

pub(crate) fn find_msvc_tool(target: &str, tool: &str) -> Result<cc::Tool, String> {
    cc::windows_registry::find_tool(target, tool).ok_or_else(|| {
        format!(
            "Could not find MSVC `{tool}` for `{target}`. Install Visual Studio C++ Build Tools (the same toolchain Cargo uses on Windows)."
        )
    })
}

fn c_compiler(
    target: &str,
    env: &[(&str, &str)],
    scratch: &Path,
) -> Result<(Command, Option<Command>), String> {
    if target.starts_with("wasm32") {
        let mut cc = Command::new(find_wasm_clang(scratch)?);
        cc.args(["--target=wasm32", "-nostdlib", "-std=c11"]);
        return Ok((cc, None));
    }
    if target.contains("-apple-") {
        let apple = apple_target(target)?;
        let min = env_value(env, apple.min_env).unwrap_or(apple.default_min);
        let triple = apple_triple(target, apple.clang_system, min, apple.simulator);
        let mut cc = Command::new("xcrun");
        cc.args(["--sdk", apple.sdk, "clang", "-target", &triple, "-std=c11"]);
        let mut ar = Command::new("xcrun");
        ar.arg("ar");
        return Ok((cc, Some(ar)));
    }
    let lower = target.replace('-', "_");
    let mut cc = Command::new(find_unix_cc(target, env));
    cc.args([
        "-std=c11",
        "-fPIC",
        "-ffunction-sections",
        "-fdata-sections",
    ]);
    let ar = Command::new(env_value(env, &format!("AR_{lower}")).unwrap_or("ar"));
    Ok((cc, Some(ar)))
}

fn msvc_include_roots(tool: &cc::Tool) -> Vec<PathBuf> {
    tool.get_envs()
        .find(|(k, _)| k.eq_ignore_ascii_case("INCLUDE"))
        .map(|(_, v)| std::env::split_paths(v).collect())
        .unwrap_or_default()
}

fn is_msvc_system_header(path: &Path, roots: &[PathBuf]) -> bool {
    if is_system_path(path) {
        return true;
    }
    let lower = path.to_string_lossy().to_ascii_lowercase();
    roots.iter().any(|root| {
        let root_lower = root.to_string_lossy().to_ascii_lowercase();
        !root_lower.is_empty() && lower.starts_with(&root_lower)
    })
}

fn parse_show_includes(output: &str, roots: &[PathBuf], base: &Path) -> Vec<PathBuf> {
    let mut watched = BTreeSet::new();
    for line in output.lines() {
        let Some(rest) = line.trim_start().strip_prefix("Note: including file:") else {
            continue;
        };
        let raw = PathBuf::from(rest.trim());
        let resolved = normalize_lexical(&if raw.is_absolute() {
            raw
        } else {
            base.join(raw)
        });
        if is_msvc_system_header(&resolved, roots) {
            continue;
        }
        watched.insert(resolved);
    }
    watched.into_iter().collect()
}

impl Package<'_> {
    pub(crate) fn build_c(&self, release: bool, source: &Path) -> Result<crate::Built, String> {
        let mode = if release { "release" } else { "debug" };
        let out_dir = self.work.join("c").join(self.target).join(mode);
        fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
        let library = out_dir.join(self.crate_type.artifact(self.target));
        let abi_include = self.root.join("app-library/abi/include");
        let c_include = self.root.join("app-library/c");
        let source = source
            .canonicalize()
            .map_err(|e| format!("{}: {e}", source.display()))?;
        let app_abs = self
            .app
            .canonicalize()
            .unwrap_or_else(|_| self.app.to_path_buf());

        if self.target.contains("windows-msvc") {
            let cl_tool = find_msvc_tool(self.target, "cl.exe")?;
            let include_roots = msvc_include_roots(&cl_tool);
            let obj = msvc_path(&out_dir.join("app_c.obj"));
            let lib_msvc = msvc_path(&library);
            let source_msvc = msvc_path(&source);
            let abi_msvc = msvc_path(&abi_include);
            let c_msvc = msvc_path(&c_include);
            let app_msvc = msvc_path(&app_abs);
            let mut fo = OsString::from("/Fo");
            fo.push(&obj);
            let mut cl = cl_tool.to_command();
            cl.args(["/nologo", "/std:c11", "/c", "/MT", "/Gy"])
                .arg(if release { "/O2" } else { "/Od" })
                .arg("/I")
                .arg(&abi_msvc)
                .arg("/I")
                .arg(&c_msvc)
                .arg("/showIncludes")
                .arg(&fo)
                .arg(&source_msvc);
            let out = cl.output().map_err(|e| format!("compile app.c: {e}"))?;
            let stdout = String::from_utf8_lossy(&out.stdout);
            if !out.status.success() {
                let stderr = String::from_utf8_lossy(&out.stderr);
                let raw = if !stderr.trim().is_empty() {
                    stderr.into_owned()
                } else {
                    stdout.into_owned()
                };
                let detail: String = raw
                    .lines()
                    .filter(|l| !l.trim_start().starts_with("Note: including file:"))
                    .collect::<Vec<_>>()
                    .join("\n");
                return Err(format!("compile app.c:\n{detail}"));
            }
            let _ = fs::remove_file(&library);
            if self.crate_type == crate::CrateType::Cdylib {
                let link_tool = find_msvc_tool(self.target, "link.exe")?;
                let implib_msvc = msvc_path(&out_dir.join("app_c.imp.lib"));
                let pdb_msvc = msvc_path(&out_dir.join("app_c.pdb"));
                let mut out_arg = OsString::from("/OUT:");
                out_arg.push(&lib_msvc);
                let mut implib_arg = OsString::from("/IMPLIB:");
                implib_arg.push(&implib_msvc);
                let mut pdb_arg = OsString::from("/PDB:");
                pdb_arg.push(&pdb_msvc);
                let mut link = link_tool.to_command();
                link.args(["/nologo", "/DLL", "/EXPORT:exact_library_app"])
                    .args(release.then_some("/OPT:REF"))
                    .args(release.then_some("/OPT:ICF"))
                    .arg(&out_arg)
                    .arg(&implib_arg)
                    .arg(&pdb_arg)
                    .arg(&obj)
                    .arg("kernel32.lib");
                run(link, "link app.c")?;
            } else {
                let lib_tool = find_msvc_tool(self.target, "lib.exe")?;
                let mut lib_out = OsString::from("/OUT:");
                lib_out.push(&lib_msvc);
                let mut ar = lib_tool.to_command();
                ar.arg("/nologo").arg(&lib_out).arg(&obj);
                run(ar, "archive app.c")?;
            }
            let mut files = parse_show_includes(&stdout, &include_roots, &app_msvc);
            if !files.contains(&source_msvc) {
                files.push(source_msvc);
            }
            write_depfile(&library, files.iter().map(PathBuf::as_path))?;
            return Ok(crate::Built { library, files });
        }

        let depfile = library.with_extension("d");
        let (mut cc, ar) = c_compiler(self.target, self.env, &out_dir)?;
        cc.arg("-I")
            .arg(&abi_include)
            .arg("-I")
            .arg(&c_include)
            .args(["-MMD", "-MF"])
            .arg(&depfile);

        if let Some(mut ar) = ar {
            let obj = out_dir.join("app_c.o");
            cc.args(if release {
                &["-O2"][..]
            } else {
                &["-O0", "-g1"][..]
            })
            .arg("-c")
            .arg(&source)
            .arg("-o")
            .arg(&obj);
            run(cc, "compile app.c")?;
            let _ = fs::remove_file(&library);
            if self.crate_type == crate::CrateType::Cdylib {
                let (mut link, _) = c_compiler(self.target, self.env, &out_dir)?;
                if self.target.contains("-apple-") {
                    link.args(["-dynamiclib", "-O1"])
                        .arg(&obj)
                        .args([
                            "-Wl,-adhoc_codesign",
                            "-Wl,-exported_symbol,_exact_library_app",
                            "-o",
                        ])
                        .arg(&library);
                } else {
                    link.arg("-shared").arg(&obj).arg("-o").arg(&library);
                }
                run(link, "link app.c")?;
            } else {
                ar.arg("rcs").arg(&library).arg(&obj);
                run(ar, "archive app.c")?;
            }
        } else {
            cc.arg(if release { "-O2" } else { "-O0" })
                .args(["-Wl,--no-entry", "-Wl,--gc-sections"])
                .args(release.then_some("-Wl,--strip-all"))
                .arg(&source)
                .arg("-o")
                .arg(&library);
            run(cc, "compile app.c")?;
        }
        let record =
            fs::read_to_string(&depfile).map_err(|e| format!("{}: {e}", depfile.display()))?;
        Ok(crate::Built {
            library,
            files: collect_c_deps(&record, &app_abs),
        })
    }
}

/// Finds an installed `clang` that can emit freestanding `wasm32` WebAssembly without downloading.
pub(crate) fn find_wasm_clang(scratch: &Path) -> Result<PathBuf, String> {
    let _lock = lock_work(scratch)?;
    let mut candidates = Vec::new();
    if let Ok(out) = Command::new("xcrun").args(["--find", "clang"]).output() {
        let p = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if out.status.success() && !p.is_empty() {
            candidates.push(PathBuf::from(p));
        }
    }
    candidates.extend([
        PathBuf::from("/opt/homebrew/opt/llvm/bin/clang"),
        PathBuf::from("/usr/local/opt/llvm/bin/clang"),
        PathBuf::from("clang"),
    ]);
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        if let Ok(entries) = fs::read_dir(home.join("Library/Android/sdk/ndk")) {
            let mut versions: Vec<_> = entries.flatten().map(|e| e.path()).collect();
            versions.sort();
            let host = match std::env::consts::OS {
                "macos" => "darwin-x86_64",
                "windows" => "windows-x86_64",
                _ => "linux-x86_64",
            };
            for ver in versions.into_iter().rev() {
                candidates.push(ver.join(format!("toolchains/llvm/prebuilt/{host}/bin/clang")));
            }
        }
    }

    let probe_src = scratch.join(".exact-wasm-probe.c");
    let probe_out = scratch.join(".exact-wasm-probe.wasm");
    let _ = fs::write(&probe_src, "int exact_probe(void) { return 1; }\n");

    let found = candidates.into_iter().find(|clang| {
        if clang.components().count() > 1 && !clang.is_file() {
            return false;
        }
        let ok = Command::new(clang)
            .args([
                "--target=wasm32",
                "-nostdlib",
                "-O2",
                "-Wl,--no-entry",
                "-o",
            ])
            .arg(&probe_out)
            .arg(&probe_src)
            .output()
            .is_ok_and(|out| out.status.success() && probe_out.is_file());
        let _ = fs::remove_file(&probe_out);
        ok
    });
    let _ = fs::remove_file(&probe_src);
    found.ok_or_else(|| {
        "Compiling app.c for the web requires a clang that targets wasm32; install LLVM or Xcode Command Line Tools, or move the sources to app.ts."
            .to_owned()
    })
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp);
                }
            }
            _ => out.push(comp),
        }
    }
    out
}

fn collect_c_deps(record: &str, base: &Path) -> Vec<PathBuf> {
    let mut watched = BTreeSet::new();
    for dep in depends(record) {
        let resolved = normalize_lexical(&if dep.is_absolute() {
            dep
        } else {
            base.join(dep)
        });
        if is_system_path(&resolved) {
            continue;
        }
        if fs::symlink_metadata(&resolved).is_ok_and(|m| m.file_type().is_symlink()) {
            if let Ok(target_path) = fs::canonicalize(&resolved) {
                watched.insert(target_path);
            }
        }
        watched.insert(resolved);
    }
    watched.into_iter().collect()
}

/// Asks clang (`-MM -MG` with the target's own flags) for `app.c` and every user header it
/// reaches, including missing headers and symlink paths, so dev watchers observe them even after a
/// failed first build.
pub fn c_headers(app: &Path, root: &Path, target: &str, env: &[(&str, &str)]) -> Vec<PathBuf> {
    let entry = app.join("app.c");
    if !entry.is_file() {
        return Vec::new();
    }
    let app_abs = app.canonicalize().unwrap_or_else(|_| app.to_path_buf());
    let entry_abs = app_abs.join("app.c");
    if target.contains("windows-msvc") {
        let entry_msvc = msvc_path(&entry_abs);
        let app_msvc = msvc_path(&app_abs);
        let Ok(cl_tool) = find_msvc_tool(target, "cl.exe") else {
            return vec![entry_msvc];
        };
        let roots = msvc_include_roots(&cl_tool);
        let Ok(out) = cl_tool
            .to_command()
            .args(["/nologo", "/std:c11", "/Zs", "/showIncludes"])
            .arg("/I")
            .arg(msvc_path(&root.join("app-library/abi/include")))
            .arg("/I")
            .arg(msvc_path(&root.join("app-library/c")))
            .arg(&entry_msvc)
            .output()
        else {
            return vec![entry_msvc];
        };
        let mut watched: BTreeSet<PathBuf> =
            parse_show_includes(&String::from_utf8_lossy(&out.stdout), &roots, &app_msvc)
                .into_iter()
                .chain(parse_show_includes(
                    &String::from_utf8_lossy(&out.stderr),
                    &roots,
                    &app_msvc,
                ))
                .collect();
        watched.insert(entry_msvc);
        return watched.into_iter().collect();
    }
    let scratch = std::env::temp_dir().join("exact-wasm-probe");
    let Ok((mut cc, _)) = c_compiler(target, env, &scratch) else {
        return vec![entry_abs];
    };
    let Ok(out) = cc
        .arg("-I")
        .arg(root.join("app-library/abi/include"))
        .arg("-I")
        .arg(root.join("app-library/c"))
        .args(["-MM", "-MG"])
        .arg(&entry_abs)
        .output()
    else {
        return vec![entry_abs];
    };
    let mut watched: BTreeSet<PathBuf> =
        collect_c_deps(&String::from_utf8_lossy(&out.stdout), &app_abs)
            .into_iter()
            .collect();
    watched.insert(entry_abs);
    watched.into_iter().collect()
}
