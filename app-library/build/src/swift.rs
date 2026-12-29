//! Swift compilation for `app.swift` on Apple targets, caching the `ExactApp` module so edits
//! recompile only `app.swift` and its entry shim.
use crate::{depends, run, write_changed, Built, Package};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const ENTRY_SWIFT: &str = "\
import CExactLibrary
import ExactApp

private enum ExactAppEntry {
  static let table: LibraryTable = makeLibrary(
    exports: exactApp.exports,
    functions: [],
    open: { host in ExactApp.open(host: host, makeApp: exactApp.makeApp) }
  )
}

@_cdecl(\"exact_library_app\")
public func exactLibraryApp(
  _: UnsafePointer<exact_platform>?
) -> UnsafePointer<exact_library> {
  ExactAppEntry.table.pointer
}
";

impl Package<'_> {
    pub(crate) fn build_swift(&self, release: bool, source: &Path) -> Result<Built, String> {
        let (sdk, swift_target) = apple_swift_target(self.target, self.env)?;
        let sdk_path = xcrun_sdk_path(sdk)?;
        let mode = if release { "release" } else { "debug" };
        let module_cache = self.work.join("swift-module-cache");
        let sdk_out = self.work.join("swift-sdk").join(&swift_target).join(mode);
        let out_dir = self.work.join("swift").join(self.target).join(mode);
        for dir in [&module_cache, &sdk_out, &out_dir] {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }

        let swift_root = self.root.join("app-library/swift");
        let c_include = swift_root.join("Sources/CExactLibrary");
        let sdk_sources = swift_sources(&swift_root.join("Sources/ExactApp"))?;
        let abi_header = self.root.join("app-library/abi/include/exact_library.h");
        let sdk_lib = ensure_exact_app_sdk(
            &sdk_out,
            &sdk_path,
            &swift_target,
            &module_cache,
            &c_include,
            &abi_header,
            &sdk_sources,
            release,
        )?;

        let source = source
            .canonicalize()
            .map_err(|e| format!("{}: {e}", source.display()))?;
        let entry_swift = out_dir.join("ExactEntry.swift");
        write_changed(&entry_swift, ENTRY_SWIFT)?;

        let app_obj = out_dir.join("app_swift.o");
        let mut cmd = Command::new("xcrun");
        cmd.args(["swiftc", "-swift-version", "6"])
            .arg("-sdk")
            .arg(&sdk_path)
            .args(["-target", &swift_target])
            .arg("-module-cache-path")
            .arg(&module_cache)
            .args([
                "-parse-as-library",
                "-emit-object",
                "-whole-module-optimization",
            ])
            .args(if release {
                &["-O"][..]
            } else {
                &["-Onone", "-gline-tables-only"][..]
            })
            .args(["-module-name", "ExactAppUser"])
            .arg("-I")
            .arg(&c_include)
            .arg("-I")
            .arg(&sdk_out)
            .arg("-emit-dependencies")
            .arg("-o")
            .arg(&app_obj)
            .arg(&source)
            .arg(&entry_swift);
        run(cmd, "compile app.swift")?;

        let library = out_dir.join(self.crate_type.artifact(self.target));
        let _ = fs::remove_file(&library);
        let mut libtool = Command::new("xcrun");
        libtool
            .args(["libtool", "-static", "-o"])
            .arg(&library)
            .arg(&app_obj)
            .arg(&sdk_lib);
        run(libtool, "archive app.swift")?;

        // Filter Xcode SDK files and generated work artifacts out of swiftc's depfile so dev
        // watchers track only the app's Swift source(s) and non-system inputs.
        let work_canon = self
            .work
            .canonicalize()
            .unwrap_or_else(|_| self.work.into());
        let sdk_canon = sdk_path.canonicalize().unwrap_or_else(|_| sdk_path.clone());
        let mut watched = BTreeSet::new();
        watched.insert(source);
        if let Ok(raw_dep) = fs::read_to_string(out_dir.join("ExactAppUser.d")) {
            for dep in depends(&raw_dep) {
                let canon = dep.canonicalize().unwrap_or(dep);
                if canon.starts_with(&sdk_canon)
                    || canon.starts_with(&work_canon)
                    || canon.starts_with("/Applications/")
                    || canon.starts_with("/System/")
                    || canon.starts_with("/usr/")
                    || canon.starts_with("/Library/")
                {
                    continue;
                }
                watched.insert(canon);
            }
        }
        let mut dep_line = format!("{}:", escape_dep(&library));
        for path in &watched {
            dep_line.push(' ');
            dep_line.push_str(&escape_dep(path));
        }
        dep_line.push('\n');
        fs::write(library.with_extension("d"), dep_line)
            .map_err(|e| format!("write swift depfile: {e}"))?;

        self.built_in("swift", release)
    }
}

#[allow(clippy::too_many_arguments)]
fn ensure_exact_app_sdk(
    sdk_out: &Path,
    sdk_path: &Path,
    swift_target: &str,
    module_cache: &Path,
    c_include: &Path,
    abi_header: &Path,
    sdk_sources: &[PathBuf],
    release: bool,
) -> Result<PathBuf, String> {
    let module_path = sdk_out.join("ExactApp.swiftmodule");
    let archive_path = sdk_out.join("libExactApp.a");
    let stamp_path = sdk_out.join("stamp");

    let mut inputs = vec![
        abi_header.to_path_buf(),
        c_include.join("module.modulemap"),
        c_include.join("shim.h"),
    ];
    inputs.extend(sdk_sources.iter().cloned());
    let stamp = fingerprint(swift_target, sdk_path, release, &inputs)?;
    if module_path.is_file()
        && archive_path.is_file()
        && fs::read_to_string(&stamp_path).ok().as_deref() == Some(stamp.as_str())
    {
        return Ok(archive_path);
    }

    let mut cmd = Command::new("xcrun");
    cmd.args(["swiftc", "-swift-version", "6", "-warnings-as-errors"])
        .arg("-sdk")
        .arg(sdk_path)
        .args(["-target", swift_target])
        .arg("-module-cache-path")
        .arg(module_cache)
        .args([
            "-parse-as-library",
            "-emit-library",
            "-static",
            "-emit-module",
        ])
        .args(["-module-name", "ExactApp"])
        .arg("-I")
        .arg(c_include)
        .arg("-emit-module-path")
        .arg(&module_path)
        .arg("-o")
        .arg(&archive_path)
        .args(if release {
            &["-O", "-whole-module-optimization"][..]
        } else {
            &["-Onone", "-gline-tables-only"][..]
        })
        .args(sdk_sources);
    run(cmd, "compile ExactApp")?;
    fs::write(&stamp_path, stamp).map_err(|e| format!("{}: {e}", stamp_path.display()))?;
    Ok(archive_path)
}

fn swift_sources(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.extension().and_then(|s| s.to_str()) == Some("swift"))
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(format!("no Swift sources in {}", dir.display()));
    }
    Ok(files)
}

fn fingerprint(
    swift_target: &str,
    sdk_path: &Path,
    release: bool,
    files: &[PathBuf],
) -> Result<String, String> {
    // Simple FNV-1a 64-bit over target + SDK path + every input file's bytes so ExactApp rebuilds
    // only when its sources, ABI header, or target change.
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x100000001b3);
    };
    mix(swift_target.as_bytes());
    mix(sdk_path.to_string_lossy().as_bytes());
    mix(if release { b"release" } else { b"debug" });
    for file in files {
        mix(file.to_string_lossy().as_bytes());
        let bytes = fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        mix(&bytes);
    }
    Ok(format!("{hash:016x}\n"))
}

fn apple_swift_target(
    target: &str,
    env: &[(&str, &str)],
) -> Result<(&'static str, String), String> {
    let arch = target.split('-').next().unwrap_or_default();
    let arch = arch.replace("aarch64", "arm64");
    let find_env = |key: &str| env.iter().rev().find_map(|&(k, v)| (k == key).then_some(v));
    let (sdk, system, minimum, sim) = match target {
        t if t.ends_with("-darwin") => (
            "macosx",
            "macos",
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
        other => return Err(format!("app.swift does not target {other}")),
    };
    Ok((sdk, format!("{arch}-apple-{system}{minimum}{sim}")))
}

fn xcrun_sdk_path(sdk: &str) -> Result<PathBuf, String> {
    let output = Command::new("xcrun")
        .args(["--sdk", sdk, "--show-sdk-path"])
        .output()
        .map_err(|e| format!("xcrun --sdk {sdk} --show-sdk-path: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "xcrun --sdk {sdk} --show-sdk-path:\n{}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(PathBuf::from(
        String::from_utf8_lossy(&output.stdout).trim(),
    ))
}

fn escape_dep(path: &Path) -> String {
    path.to_string_lossy().replace(' ', "\\ ")
}
