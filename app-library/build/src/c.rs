//! C compilation for `app.c` across Apple, Android/host, and freestanding `wasm32` targets.
use crate::{run, Package};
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
        let depfile = library.with_extension("d");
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
                .arg(&depfile)
                .arg(&source)
                .arg("-o")
                .arg(&library);
            run(cmd, "compile app.c")?;
            return self.built_in("c", release);
        }

        let obj = out_dir.join("app_c.o");
        if self.target.contains("-apple-") {
            let (sdk, triple) = apple_clang_target(self.target, self.env)?;
            let mut cc = Command::new("xcrun");
            cc.args(["--sdk", sdk, "clang", "-target", &triple, "-std=c11"])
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
                .arg(&depfile)
                .arg("-c")
                .arg(&source)
                .arg("-o")
                .arg(&obj);
            run(cc, "compile app.c")?;
            let _ = fs::remove_file(&library);
            let mut ar = Command::new("xcrun");
            ar.args(["ar", "rcs"]).arg(&library).arg(&obj);
            run(ar, "archive app.c")?;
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
        .arg(&depfile)
        .arg("-c")
        .arg(&source)
        .arg("-o")
        .arg(&obj);
        run(cc, "compile app.c")?;
        let _ = fs::remove_file(&library);
        let mut ar = Command::new(ar_bin);
        ar.arg("rcs").arg(&library).arg(&obj);
        run(ar, "archive app.c")?;
        self.built_in("c", release)
    }
}

fn apple_clang_target(
    target: &str,
    env: &[(&str, &str)],
) -> Result<(&'static str, String), String> {
    let arch = target.split('-').next().unwrap_or_default();
    let arch = arch.replace("aarch64", "arm64");
    let find_env = |key: &str| env.iter().rev().find_map(|&(k, v)| (k == key).then_some(v));
    let (sdk, system, minimum, sim) = match target {
        t if t.ends_with("-darwin") => (
            "macosx",
            "macosx",
            find_env("MACOSX_DEPLOYMENT_TARGET").unwrap_or("14.0"),
            "",
        ),
        t if t.ends_with("-ios-sim") => (
            "iphonesimulator",
            "ios",
            find_env("IPHONEOS_DEPLOYMENT_TARGET").unwrap_or("16.0"),
            "-simulator",
        ),
        t if t.ends_with("-ios") => (
            "iphoneos",
            "ios",
            find_env("IPHONEOS_DEPLOYMENT_TARGET").unwrap_or("16.0"),
            "",
        ),
        other => return Err(format!("app.c does not target {other}")),
    };
    Ok((sdk, format!("{arch}-apple-{system}{minimum}{sim}")))
}

/// Finds an installed `clang` that can emit freestanding `wasm32` WebAssembly without downloading.
pub fn find_wasm_clang(scratch: &Path) -> Result<PathBuf, String> {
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
    let probe_src = scratch.join(".exact-wasm-probe.c");
    let probe_out = scratch.join(".exact-wasm-probe.wasm");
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
