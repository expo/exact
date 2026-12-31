//! Swift compilation for `app.swift` on Apple targets, caching the `ExactApp` module so edits
//! recompile only `app.swift` and its entry shim.
use crate::{
    apple_target, apple_triple, cached, collect_ext, depends, env_value, fingerprint,
    is_system_path, run, write_changed, write_depfile, xcrun_sdk_path, Built, Package,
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

@_cdecl(\"exact_library_swift\")
public func exactLibrarySwift(
  _: UnsafePointer<exact_platform>?
) -> UnsafePointer<exact_library> {
  ExactAppEntry.table.pointer
}
";

fn swiftc_base(
    sdk_path: &Path,
    swift_target: &str,
    module_cache: &Path,
    c_include: &Path,
    release: bool,
) -> Command {
    let mut cmd = Command::new("xcrun");
    cmd.args(["swiftc", "-swift-version", "6", "-sdk"])
        .arg(sdk_path)
        .args(["-target", swift_target, "-module-cache-path"])
        .arg(module_cache)
        .args(["-parse-as-library", "-I"])
        .arg(c_include)
        .args(if release {
            &["-O", "-whole-module-optimization", "-gline-tables-only"][..]
        } else {
            &["-Onone", "-gline-tables-only"][..]
        });
    cmd
}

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

        let app_obj = out_dir.join("app_swift.o");
        let mut cmd = swiftc_base(&sdk_path, &swift_target, &module_cache, &c_include, release);
        cmd.args([
            "-emit-object",
            "-whole-module-optimization",
            "-module-name",
            "ExactAppUser",
            "-I",
        ])
        .arg(&sdk_out)
        .args(["-emit-dependencies", "-o"])
        .arg(&app_obj)
        .arg(&source)
        .arg(&entry_swift);
        run(cmd, "compile app.swift")?;

        let library = out_dir.join(self.crate_type.artifact(self.target));
        if self.crate_type == crate::CrateType::Cdylib {
            let apple = apple_target(self.target)?;
            let req = crate::capabilities::minimum_os("swift", crate::Host::Macos)
                .expect("swift minimum OS requirement in capabilities.toml");
            let min = env_value(self.env, apple.min_env).unwrap_or(req.version);
            let triple = apple_triple(self.target, apple.clang_system, min, apple.simulator);
            let mut link = Command::new("xcrun");
            link.args([
                "--sdk",
                apple.sdk,
                "clang",
                "-target",
                &triple,
                "-dynamiclib",
                "-O1",
            ])
            .arg(&app_obj)
            .arg(&sdk_lib)
            .arg("-L")
            .arg(sdk_path.join("usr/lib/swift"));
            if self.target.ends_with("-darwin") {
                link.args(["-L", "/usr/lib/swift", "-Wl,-rpath,/usr/lib/swift"]);
            }
            link.args([
                "-Wl,-adhoc_codesign",
                "-Wl,-dead_strip",
                "-Wl,-exported_symbol,_exact_library_swift",
                "-o",
            ])
            .arg(&library);
            run(link, "link app.swift")?;
        } else {
            let mut libtool = Command::new("xcrun");
            libtool
                .args(["libtool", "-static", "-o"])
                .arg(&library)
                .arg(&app_obj)
                .arg(&sdk_lib);
            run(libtool, "archive app.swift")?;
        }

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
                    && !is_system_path(&canon)
                {
                    watched.insert(canon);
                }
            }
        }
        let files: Vec<_> = watched.into_iter().collect();
        write_depfile(&library, files.iter().map(PathBuf::as_path))?;
        Ok(Built {
            library,
            files,
            link_flags: Vec::new(),
        })
    }
}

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
    cached(
        &sdk_out.join("stamp"),
        &stamp,
        module_path.is_file() && archive_path.is_file(),
        || {
            let mut cmd = swiftc_base(sdk_path, swift_target, module_cache, c_include, release);
            cmd.args([
                "-warnings-as-errors",
                "-emit-library",
                "-static",
                "-emit-module",
                "-module-name",
                "ExactApp",
                "-emit-module-path",
            ])
            .arg(&module_path)
            .arg("-o")
            .arg(&archive_path)
            .args(sdk_sources);
            run(cmd, "compile ExactApp")
        },
    )?;
    Ok(archive_path)
}

fn apple_swift_target(
    target: &str,
    env: &[(&str, &str)],
) -> Result<(&'static str, String), String> {
    let apple = apple_target(target).map_err(|_| format!("app.swift does not target {target}"))?;
    let host = match apple.sdk {
        "macosx" => crate::Host::Macos,
        "watchsimulator" | "watchos" => crate::Host::Watchos,
        _ => crate::Host::Ios,
    };
    let req = crate::capabilities::minimum_os("swift", host)
        .expect("swift minimum OS requirement in capabilities.toml");
    let min = env_value(env, apple.min_env).unwrap_or(req.version);
    if min
        .split('.')
        .next()
        .and_then(|p| p.parse::<u32>().ok())
        .is_none_or(|m| m < req.major)
    {
        return Err(req.refusal.into());
    }
    Ok((
        apple.sdk,
        apple_triple(target, apple.swift_system, min, apple.simulator),
    ))
}
