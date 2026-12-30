//! C compilation for `app.c` across Apple, Android/host, and freestanding `wasm32` targets.
use crate::{
    apple_target, apple_triple, depends, env_value, is_system_path, lock_work, run, Package,
};
use std::{
    collections::BTreeSet,
    fs,
    path::{Component, Path, PathBuf},
    process::Command,
};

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
    let mut cc = Command::new(env_value(env, &format!("CC_{lower}")).unwrap_or("clang"));
    cc.args([
        "-std=c11",
        "-fPIC",
        "-ffunction-sections",
        "-fdata-sections",
    ]);
    let ar = Command::new(env_value(env, &format!("AR_{lower}")).unwrap_or("ar"));
    Ok((cc, Some(ar)))
}

impl Package<'_> {
    pub(crate) fn build_c(&self, release: bool, source: &Path) -> Result<crate::Built, String> {
        let mode = if release { "release" } else { "debug" };
        let out_dir = self.work.join("c").join(self.target).join(mode);
        fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
        let library = out_dir.join(self.crate_type.artifact(self.target));
        let depfile = library.with_extension("d");
        let abi_include = self.root.join("app-library/abi/include");
        let c_include = self.root.join("app-library/c");
        let source = source
            .canonicalize()
            .map_err(|e| format!("{}: {e}", source.display()))?;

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
                &["-O0", "-gline-tables-only"][..]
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
        let app_abs = self
            .app
            .canonicalize()
            .unwrap_or_else(|_| self.app.to_path_buf());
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
