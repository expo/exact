//! C compilation for `app.c` across Apple, Android/host, and freestanding `wasm32` targets.
use crate::{apple_target, apple_triple, rename_or_remove, run, sibling_temp, unique_tag, Package};
use std::{
    collections::{BTreeSet, VecDeque},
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
                .args(["-I", &abi_include.to_string_lossy()])
                .args(["-I", &c_include.to_string_lossy()])
                .args(["-Wl,--no-entry", "-Wl,--gc-sections"])
                .args(release.then_some("-Wl,--strip-all"))
                .args(["-MMD", "-MF"])
                .arg(&tmp_dep)
                .arg(&source)
                .arg("-o")
                .arg(&tmp_lib);
            if let Err(err) = run(cmd, "compile app.c") {
                let _ = fs::remove_file(&tmp_lib);
                let _ = fs::remove_file(&tmp_dep);
                return Err(err);
            }
            rename_or_remove(&tmp_dep, &depfile)?;
            rename_or_remove(&tmp_lib, &library)?;
            return self.built_in("c", release);
        }

        let obj = sibling_temp(&out_dir.join("app_c.o"), "o");
        let (mut cc, mut ar) = if self.target.contains("-apple-") {
            let apple = apple_target(self.target)?;
            let min = self.env_value(apple.min_env).unwrap_or(apple.default_min);
            let triple = apple_triple(self.target, apple.clang_system, min, apple.simulator);
            let mut cc = Command::new("xcrun");
            cc.args(["--sdk", apple.sdk, "clang", "-target", &triple]);
            let mut ar = Command::new("xcrun");
            ar.arg("ar");
            (cc, ar)
        } else {
            let lower = self.target.replace('-', "_");
            let mut cc = Command::new(self.env_value(&format!("CC_{lower}")).unwrap_or("clang"));
            cc.args(["-fPIC", "-ffunction-sections", "-fdata-sections"]);
            let ar = Command::new(self.env_value(&format!("AR_{lower}")).unwrap_or("ar"));
            (cc, ar)
        };
        cc.arg("-std=c11")
            .args(if release {
                &["-O2"][..]
            } else {
                &["-O0", "-gline-tables-only"][..]
            })
            .arg("-I")
            .arg(&abi_include)
            .arg("-I")
            .arg(&c_include)
            .args(["-MMD", "-MF"])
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
        ar.arg("rcs").arg(&tmp_lib).arg(&obj);
        let archived = run(ar, "archive app.c");
        let _ = fs::remove_file(&obj);
        if let Err(err) = archived {
            let _ = fs::remove_file(&tmp_lib);
            let _ = fs::remove_file(&tmp_dep);
            return Err(err);
        }
        rename_or_remove(&tmp_dep, &depfile)?;
        rename_or_remove(&tmp_lib, &library)?;
        self.built_in("c", release)
    }
}

/// Finds an installed `clang` that can emit freestanding `wasm32` WebAssembly without downloading.
pub(crate) fn find_wasm_clang(scratch: &Path) -> Result<PathBuf, String> {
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

    fs::create_dir_all(scratch).map_err(|e| format!("{}: {e}", scratch.display()))?;
    let tag = unique_tag();
    let probe_src = scratch.join(format!(".exact-wasm-probe-{tag}.c"));
    let probe_out = scratch.join(format!(".exact-wasm-probe-{tag}.wasm"));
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

/// Returns `app.c` and every existing local header reached through `#include "..."` directives
/// (including headers outside the app folder) so dev watchers observe them even after a failed
/// first compile that produced no `.d` depfile.
pub fn c_watch_files(app: &Path) -> Vec<PathBuf> {
    let entry = app.join("app.c");
    if !entry.is_file() {
        return Vec::new();
    }
    let mut visited = BTreeSet::new();
    let mut queue = VecDeque::new();
    let start = entry.canonicalize().unwrap_or(entry);
    visited.insert(start.clone());
    queue.push_back((start, 0usize));
    while let Some((file, depth)) = queue.pop_front() {
        let (Ok(text), Some(dir)) = (fs::read_to_string(&file), file.parent()) else {
            continue;
        };
        if depth >= 32 {
            continue;
        }
        for line in text.lines() {
            let Some(rel) = line
                .trim_start()
                .strip_prefix('#')
                .and_then(|s| s.trim_start().strip_prefix("include"))
                .and_then(|s| s.trim_start().strip_prefix('"'))
                .and_then(|s| s.split_once('"'))
                .map(|(rel, _)| rel)
                .filter(|rel| !rel.is_empty())
            else {
                continue;
            };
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
