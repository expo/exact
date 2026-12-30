//! C compilation for `app.c` across Apple, Android/host, and freestanding `wasm32` targets.
use crate::{apple_target, apple_triple, run, sibling_temp, unique_tag, Package};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

impl Package<'_> {
    pub(crate) fn build_c(&self, release: bool, source: &Path) -> Result<crate::Built, String> {
        let mode = if release { "release" } else { "debug" };
        let out_dir = self.work.join("c").join(self.target).join(mode);
        fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
        let library = out_dir.join(self.crate_type.artifact(self.target));
        let tmp_lib = sibling_temp(&library, "out");
        let depfile = library.with_extension("d");
        let tmp_dep = sibling_temp(&depfile, "d");
        let abi_include = self.root.join("app-library/abi/include");
        let c_include = self.root.join("app-library/c");
        let source = source
            .canonicalize()
            .map_err(|e| format!("{}: {e}", source.display()))?;

        if self.target.starts_with("wasm32") {
            let clang = find_wasm_clang(&out_dir)?;
            let mut cmd = Command::new(&clang);
            cmd.args(["--target=wasm32", "-nostdlib", "-std=c11"])
                .arg(if release { "-O2" } else { "-O0" })
                .arg("-I")
                .arg(&abi_include)
                .arg("-I")
                .arg(&c_include)
                .args(["-Wl,--no-entry", "-Wl,--gc-sections"])
                .args(release.then_some("-Wl,--strip-all"))
                .arg("-MMD")
                .arg("-MF")
                .arg(&tmp_dep)
                .arg(&source)
                .arg("-o")
                .arg(&tmp_lib);
            let res = run(cmd, "compile app.c");
            if let Err(err) = res {
                let _ = fs::remove_file(&tmp_lib);
                let _ = fs::remove_file(&tmp_dep);
                return Err(err);
            }
            fs::rename(&tmp_dep, &depfile).map_err(|e| format!("rename depfile: {e}"))?;
            fs::rename(&tmp_lib, &library).map_err(|e| format!("rename app.c wasm: {e}"))?;
            return self.built_in("c", release);
        }

        let obj = sibling_temp(&out_dir.join("app_c.o"), "o");
        if self.target.contains("-apple-") {
            let apple = apple_target(self.target)?;
            let minimum = self.env_value(apple.min_env).unwrap_or(apple.default_min);
            let triple = apple_triple(self.target, apple.clang_system, minimum, apple.simulator);
            let mut cc = Command::new("xcrun");
            cc.args(["--sdk", apple.sdk, "clang", "-target", &triple, "-std=c11"])
                .args(if release {
                    &["-O2"][..]
                } else {
                    &["-O0", "-gline-tables-only"][..]
                })
                .arg("-I")
                .arg(&abi_include)
                .arg("-I")
                .arg(&c_include)
                .arg("-MMD")
                .arg("-MF")
                .arg(&tmp_dep)
                .arg("-c")
                .arg(&source)
                .arg("-o")
                .arg(&obj);
            if let Err(err) = run(cc, "compile app.c") {
                let _ = fs::remove_file(&obj);
                let _ = fs::remove_file(&tmp_dep);
                return Err(err);
            }
            let mut ar = Command::new("xcrun");
            ar.args(["ar", "rcs"]).arg(&tmp_lib).arg(&obj);
            let archived = run(ar, "archive app.c");
            let _ = fs::remove_file(&obj);
            if let Err(err) = archived {
                let _ = fs::remove_file(&tmp_lib);
                let _ = fs::remove_file(&tmp_dep);
                return Err(err);
            }
            fs::rename(&tmp_dep, &depfile).map_err(|e| format!("rename depfile: {e}"))?;
            fs::rename(&tmp_lib, &library).map_err(|e| format!("rename app.c archive: {e}"))?;
            return self.built_in("c", release);
        }

        let lower = self.target.replace('-', "_");
        let cc_key = format!("CC_{lower}");
        let ar_key = format!("AR_{lower}");
        let cc_bin = self.env_value(&cc_key).unwrap_or("clang");
        let ar_bin = self.env_value(&ar_key).unwrap_or("ar");
        let mut cc = Command::new(cc_bin);
        cc.args([
            "-std=c11",
            "-fPIC",
            "-ffunction-sections",
            "-fdata-sections",
        ])
        .args(if release {
            &["-O2"][..]
        } else {
            &["-O0", "-gline-tables-only"][..]
        })
        .arg("-I")
        .arg(&abi_include)
        .arg("-I")
        .arg(&c_include)
        .arg("-MMD")
        .arg("-MF")
        .arg(&tmp_dep)
        .arg("-c")
        .arg(&source)
        .arg("-o")
        .arg(&obj);
        if let Err(err) = run(cc, "compile app.c") {
            let _ = fs::remove_file(&obj);
            let _ = fs::remove_file(&tmp_dep);
            return Err(err);
        }
        let mut ar = Command::new(ar_bin);
        ar.arg("rcs").arg(&tmp_lib).arg(&obj);
        let archived = run(ar, "archive app.c");
        let _ = fs::remove_file(&obj);
        if let Err(err) = archived {
            let _ = fs::remove_file(&tmp_lib);
            let _ = fs::remove_file(&tmp_dep);
            return Err(err);
        }
        fs::rename(&tmp_dep, &depfile).map_err(|e| format!("rename depfile: {e}"))?;
        fs::rename(&tmp_lib, &library).map_err(|e| format!("rename app.c archive: {e}"))?;
        self.built_in("c", release)
    }
}

/// Finds an installed `clang` that can emit freestanding `wasm32` WebAssembly without downloading.
pub(crate) fn find_wasm_clang(scratch: &Path) -> Result<PathBuf, String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(out) = Command::new("xcrun").args(["--find", "clang"]).output() {
        if out.status.success() {
            let p = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if !p.is_empty() {
                candidates.push(PathBuf::from(p));
            }
        }
    }
    candidates.push(PathBuf::from("/opt/homebrew/opt/llvm/bin/clang"));
    candidates.push(PathBuf::from("/usr/local/opt/llvm/bin/clang"));
    candidates.push(PathBuf::from("clang"));
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let ndk_root = home.join("Library/Android/sdk/ndk");
        if let Ok(entries) = fs::read_dir(&ndk_root) {
            let mut versions: Vec<_> = entries.flatten().map(|e| e.path()).collect();
            versions.sort();
            for ver in versions.into_iter().rev() {
                let host = match std::env::consts::OS {
                    "macos" => "darwin-x86_64",
                    "windows" => "windows-x86_64",
                    _ => "linux-x86_64",
                };
                candidates.push(ver.join(format!("toolchains/llvm/prebuilt/{host}/bin/clang")));
            }
        }
    }

    fs::create_dir_all(scratch).map_err(|e| format!("{}: {e}", scratch.display()))?;
    let tag = unique_tag();
    let probe_src = scratch.join(format!(".exact-wasm-probe-{tag}.c"));
    let probe_out = scratch.join(format!(".exact-wasm-probe-{tag}.wasm"));
    let _ = fs::write(&probe_src, "int exact_probe(void) { return 1; }\n");

    let mut found = None;
    for clang in candidates {
        if clang.components().count() > 1 && !clang.is_file() {
            continue;
        }
        let ok = Command::new(&clang)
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
        if ok {
            found = Some(clang);
            break;
        }
    }
    let _ = fs::remove_file(&probe_src);
    found.ok_or_else(|| {
        "Compiling app.c for the web requires a clang that targets wasm32; install LLVM or Xcode Command Line Tools, or move the sources to app.ts."
            .to_owned()
    })
}

/// Returns `app.c` and every existing local header reached through `#include "..."` directives
/// (including headers outside the app folder) so dev watchers observe them even after a failed
/// first compile that produced no `.d` depfile.
pub fn c_watch_files(app: &Path) -> Vec<PathBuf> {
    let entry = app.join("app.c");
    if !entry.is_file() {
        return Vec::new();
    }
    let mut visited = std::collections::BTreeSet::new();
    let mut queue = std::collections::VecDeque::new();
    let start = entry.canonicalize().unwrap_or(entry);
    visited.insert(start.clone());
    queue.push_back((start, 0usize));
    while let Some((file, depth)) = queue.pop_front() {
        if depth >= 32 {
            continue;
        }
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        let Some(dir) = file.parent() else {
            continue;
        };
        for line in text.lines() {
            let trimmed = line.trim_start();
            let Some(rest) = trimmed.strip_prefix('#') else {
                continue;
            };
            let Some(rest) = rest.trim_start().strip_prefix("include") else {
                continue;
            };
            let Some(quoted) = rest.trim_start().strip_prefix('"') else {
                continue;
            };
            let Some((rel, _)) = quoted.split_once('"') else {
                continue;
            };
            if rel.is_empty() {
                continue;
            }
            let candidate = dir.join(rel);
            if candidate.is_file() {
                let canon = candidate.canonicalize().unwrap_or(candidate);
                if visited.insert(canon.clone()) {
                    queue.push_back((canon, depth + 1));
                }
            }
        }
    }
    visited.into_iter().collect()
}
