//! Swift compilation for `app.swift` on Apple targets, caching the `ExactApp` module so edits
//! recompile only `app.swift` and its entry shim.
use crate::{
    apple_target, apple_triple, collect_ext, depends, fingerprint, rename_dir_contents, run,
    run_atomic_file, sibling_temp, unique_tag, write_atomic, write_changed, write_depfile,
    xcrun_sdk_path, Built, Package,
};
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
        let sdk_sources = collect_ext(&swift_root.join("Sources/ExactApp"), "swift")?;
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

        let app_obj = sibling_temp(&out_dir.join("app_swift.o"), "o");
        let mut cmd = Command::new("xcrun");
        cmd.args(["swiftc", "-swift-version", "6", "-sdk"])
            .arg(&sdk_path)
            .args(["-target", &swift_target, "-module-cache-path"])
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
            .args(["-module-name", "ExactAppUser", "-I"])
            .arg(&c_include)
            .arg("-I")
            .arg(&sdk_out)
            .args(["-emit-dependencies", "-o"])
            .arg(&app_obj)
            .arg(&source)
            .arg(&entry_swift);
        if let Err(err) = run(cmd, "compile app.swift") {
            let _ = fs::remove_file(&app_obj);
            return Err(err);
        }

        let library = out_dir.join(self.crate_type.artifact(self.target));
        let tmp_lib = sibling_temp(&library, "a");
        let mut libtool = Command::new("xcrun");
        libtool
            .args(["libtool", "-static", "-o"])
            .arg(&tmp_lib)
            .arg(&app_obj)
            .arg(&sdk_lib);
        let archived = run_atomic_file(libtool, "archive app.swift", &tmp_lib, &library);
        let _ = fs::remove_file(&app_obj);
        archived?;

        // Keep only non-system, non-generated sources in the depfile for dev watchers.
        let work_canon = self
            .work
            .canonicalize()
            .unwrap_or_else(|_| self.work.into());
        let sdk_canon = sdk_path.canonicalize().unwrap_or_else(|_| sdk_path.clone());
        let mut watched = BTreeSet::from([source]);
        if let Ok(raw_dep) = fs::read_to_string(out_dir.join("ExactAppUser.d")) {
            for dep in depends(&raw_dep) {
                let canon = dep.canonicalize().unwrap_or(dep);
                if !canon.starts_with(&sdk_canon)
                    && !canon.starts_with(&work_canon)
                    && !["/Applications/", "/System/", "/usr/", "/Library/"]
                        .iter()
                        .any(|p| canon.starts_with(p))
                {
                    watched.insert(canon);
                }
            }
        }
        write_depfile(&library, watched.iter().map(PathBuf::as_path))?;
        self.built_in("swift", release)
    }
}

/// Locates `swiftc` beside `sdk_path` without spawning a subprocess.
fn swiftc_for_sdk(sdk_path: &Path) -> Option<PathBuf> {
    sdk_path
        .ancestors()
        .flat_map(|dir| {
            [
                dir.join("Toolchains/XcodeDefault.xctoolchain/usr/bin/swiftc"),
                dir.join("usr/bin/swiftc"),
            ]
        })
        .chain(std::iter::once(PathBuf::from("/usr/bin/swiftc")))
        .find(|p| p.is_file())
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
    inputs.extend_from_slice(sdk_sources);

    let meta_owned: Vec<PathBuf> = [
        Some(sdk_path.join("SDKSettings.plist")),
        swiftc_for_sdk(sdk_path),
    ]
    .into_iter()
    .flatten()
    .filter(|p| p.is_file())
    .collect();
    let meta_refs: Vec<&Path> = meta_owned.iter().map(PathBuf::as_path).collect();
    let sdk_str = sdk_path.to_string_lossy();
    let mode = if release { "release" } else { "debug" };
    let stamp = fingerprint(&[swift_target, &sdk_str, mode], &meta_refs, &inputs)?;
    if module_path.is_file()
        && archive_path.is_file()
        && fs::read_to_string(&stamp_path).ok().as_deref() == Some(stamp.as_str())
    {
        return Ok(archive_path);
    }

    let tmp_dir = sdk_out.join(format!(".exact-sdk-{}", unique_tag()));
    fs::create_dir_all(&tmp_dir).map_err(|e| format!("{}: {e}", tmp_dir.display()))?;
    let mut cmd = Command::new("xcrun");
    cmd.args([
        "swiftc",
        "-swift-version",
        "6",
        "-warnings-as-errors",
        "-sdk",
    ])
    .arg(sdk_path)
    .args(["-target", swift_target, "-module-cache-path"])
    .arg(module_cache)
    .args([
        "-parse-as-library",
        "-emit-library",
        "-static",
        "-emit-module",
        "-module-name",
        "ExactApp",
        "-I",
    ])
    .arg(c_include)
    .arg("-emit-module-path")
    .arg(tmp_dir.join("ExactApp.swiftmodule"))
    .arg("-o")
    .arg(tmp_dir.join("libExactApp.a"))
    .args(if release {
        &["-O", "-whole-module-optimization"][..]
    } else {
        &["-Onone", "-gline-tables-only"][..]
    })
    .args(sdk_sources);
    if let Err(err) = run(cmd, "compile ExactApp") {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(err);
    }
    rename_dir_contents(&tmp_dir, sdk_out)?;
    write_atomic(&stamp_path, stamp.as_bytes())?;
    Ok(archive_path)
}

fn apple_swift_target(
    target: &str,
    env: &[(&str, &str)],
) -> Result<(&'static str, String), String> {
    let apple = apple_target(target).map_err(|_| format!("app.swift does not target {target}"))?;
    let (default_min, min_major, refusal) = if apple.sdk == "macosx" {
        (
            "15.0",
            15u32,
            "app.swift requires macOS 15.0 or later; set host.macos.minimumOS to \"15.0\" or later in app.json.",
        )
    } else {
        (
            "18.0",
            18u32,
            "app.swift requires iOS 18.0 or later; set host.ios.minimumOS to \"18.0\" or later in app.json.",
        )
    };
    let min = env
        .iter()
        .rev()
        .find_map(|&(k, v)| (k == apple.min_env).then_some(v))
        .unwrap_or(default_min);
    if min
        .split('.')
        .next()
        .and_then(|p| p.parse::<u32>().ok())
        .is_none_or(|m| m < min_major)
    {
        return Err(refusal.into());
    }
    Ok((
        apple.sdk,
        apple_triple(target, apple.swift_system, min, apple.simulator),
    ))
}
