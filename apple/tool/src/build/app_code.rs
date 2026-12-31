//! Compiled app code (`app.rs`, `app.c`, `app.swift`) beside `app.contract`, as one library
//! (LLP 1279 D1, D2). A development build opens it as the app starts, so an edit compiles no host.
//! A release links it.
use super::*;
use exact_library_build::{
    apple_target, apple_triple, grants, lock_work, run, write_entry, xcrun_sdk_path, Built,
    CrateType, Package, WorkLock,
};
pub use exact_library_build::{
    capabilities, check_all_sources, check_service_grants, detect_all, detect_all_for, direct,
    drawing_only_module, file, sends, services_need, sources, Host, Language,
};
use std::{process::Command, result::Result};

/// Its place in a development app for the Mac.
pub const BUNDLED: &str = "Contents/Frameworks/AppCode.dylib";
/// Its place in a development app for the iOS Simulator.
pub const IOS_BUNDLED: &str = "Frameworks/AppCode.dylib";

pub fn standalone(file: &str) -> String {
    format!(
        "An app with {file} needs a standalone build. Run `exact build macos` without a host pack."
    )
}

pub fn ios_standalone(file: &str) -> String {
    format!(
        "An app with {file} needs a standalone iOS build with the direct profile. Build from source without a host pack. {} Add `--release` for an unsigned release.",
        exact_apple_stamp::classify::STANDALONE_BUILD
    )
}

pub fn no_collections(file: &str) -> String {
    format!("Use {file} in a standalone app without collections.")
}

pub fn no_delivery(file: &str) -> String {
    format!("An app with {file} takes no signed updates yet. Remove delivery.json.")
}

pub fn no_queries(file: &str) -> String {
    format!("Use either {file} or rust.module.package, not both.")
}

pub fn no_data_actor(file: &str) -> String {
    format!("Remove dataActor from app.json when using {file}.")
}

pub fn no_canvas(file: &str) -> String {
    format!("Use {file} without a GPU canvas, Rust world or Canvas drawer.")
}

pub fn no_press(file: &str) -> String {
    format!(
        "Export the source that `press` in live_activities names from app.ts. {file} cannot answer it yet."
    )
}

pub fn uses_any(app: &Path, plan: &exact_plan::Plan) -> bool {
    let Ok(own) = sources(app) else {
        return false;
    };
    if exact_core_plan::app_source_names(plan).any(|name| own.iter().any(|source| source == name)) {
        return true;
    }
    exact_core_plan::has_app_sources(plan) && exact_library_build::uses_direct(app)
}

pub fn c_headers(app: &Path, target: &str, minimum: &str) -> Vec<PathBuf> {
    let Ok(apple) = apple_target(target) else {
        return Vec::new();
    };
    let root = root();
    let env = [(apple.min_env, minimum)];
    let mut out = exact_library_build::c_headers(app, &root, target, &env);
    out.extend(exact_library_build::cpp_headers(app, &root, target, &env));
    out
}

pub fn c_headers_ios(app: &Path) -> Vec<PathBuf> {
    let min = contract::Manifest::read(app)
        .ok()
        .and_then(|m| {
            m.json
                .pointer("/host/ios/minimumOS")
                .and_then(|v| v.as_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "16.0".to_owned());
    c_headers(app, catalogue::target(true), &min)
}

pub fn file_name_in(app: &Path) -> &'static str {
    detect_all(app)
        .ok()
        .and_then(|v| v.into_iter().next())
        .map_or("app.rs", |(lang, _)| lang.file_name())
}

pub const HEADER: &str = "bool exact_app_libraries_install(void *, const void *);\nconst void *exact_app_libraries(void);\n";

pub const WIDGET_LIBRARY_HEADER: &str =
    "const void *exact_app_libraries(void);\n\
bool exact_widget_library_refresh(const uint8_t *, size_t, const void *, double, void *, void (*)(void *, const uint8_t *, size_t));\n";

pub const WIDGET_LIBRARY_HTTP_HEADER: &str =
    "bool exact_widget_library_refresh_http(const uint8_t *, size_t, const void *, double, \
void *(*)(void *, void (*)(void *, uint64_t, bool, uint16_t, const uint8_t *, size_t, const uint8_t *, size_t), void (*)(void *)), \
void (*)(void *, uint64_t, const uint8_t *, size_t, const uint8_t *, size_t, uint8_t, uint64_t), \
void (*)(void *, uint64_t), \
void (*)(void *), \
void *, void (*)(void *, const uint8_t *, size_t));\n";

/// A statically linked build calls the entry that is linked into it.
pub const LINKED: &str = r#"let hasAppCode = true
func loadAppCodeLibraries() -> UnsafeRawPointer? { exact_app_libraries() }
func installAppCode(_ worker: UnsafeMutableRawPointer) -> Bool {
  exact_app_libraries_install(worker, loadAppCodeLibraries())
}
"#;

/// The one place that loads code into a process, and only as a development app starts. An app
/// without compiled app code has no such file.
pub const LOADED: &str = r#"private let appCode = Bundle.main.privateFrameworksPath.map { $0 + "/AppCode.dylib" }
let hasAppCode = appCode.map(FileManager.default.fileExists(atPath:)) ?? false
func loadAppCodeLibraries() -> UnsafeRawPointer? {
  guard hasAppCode, let appCode else { return nil }
  typealias Entry = @convention(c) () -> UnsafeRawPointer?
  guard let library = dlopen(appCode, RTLD_NOW), let entry = dlsym(library, "exact_app_libraries")
  else {
    fputs("exact: \(dlerror().map { String(cString: $0) } ?? "AppCode.dylib has no entry")\n", stderr)
    return nil
  }
  return unsafeBitCast(entry, to: Entry.self)()
}
func installAppCode(_ worker: UnsafeMutableRawPointer) -> Bool {
  guard hasAppCode else { return true }
  guard let libs = loadAppCodeLibraries() else { return false }
  return exact_app_libraries_install(worker, libs)
}
"#;

pub const NONE: &str = "let hasAppCode = false\n@inline(__always) func loadAppCodeLibraries() -> UnsafeRawPointer? { nil }\n@inline(__always) func installAppCode(_: UnsafeMutableRawPointer) -> Bool { true }\n";

/// Refuses iOS combinations that compiled app code cannot run yet, and returns its exported source
/// names.
pub fn check_ios(
    app: &Path,
    plan: &exact_plan::Plan,
    manifest: &contract::Manifest,
    origin: bool,
    canvas: bool,
) -> Result<Vec<String>, String> {
    let langs = detect_all_for(app, Host::Ios)?;
    if langs.is_empty() {
        return Ok(Vec::new());
    }
    let file = langs[0].0.file_name();
    for (lang, _) in &langs {
        if let Some(req) = capabilities::minimum_os(lang.id(), Host::Ios) {
            let below = exact_apple_stamp::plist::minimum_os(manifest, Some(req.version)).is_err();
            reject_if!(below => req.refusal.into());
        }
    }
    reject_if!(origin => no_collections(file));
    reject_if!(contract::delivery_file(app).exists() => no_delivery(file));
    let drawing_only = drawing_only_module(app);
    reject_if!(
        !drawing_only
            && manifest
                .json
                .pointer("/rust/module/package")
                .and_then(|v| v.as_str())
                .is_some()
            => no_queries(file)
    );
    reject_if!(!manifest.data_actor().is_empty() => no_data_actor(file));
    reject_if!(draws_with_gpu(manifest, plan) || (canvas && !drawing_only) => no_canvas(file));
    let press = |row: &serde_json::Value| row["press"].is_string();
    let activities = manifest.json["live_activities"].as_array();
    reject_if!(!app.join("app.ts").is_file() && !app.join("app.ibc").is_file()
        && activities.is_some_and(|rows| rows.iter().any(press)) => no_press(file));
    grants(&manifest.json)?;
    check_service_grants(app, &manifest.json, Some(Host::Ios))?;
    Ok(check_all_sources(app, &exact_core_plan::app_sources(plan))?
        .into_iter()
        .flat_map(|(_, srcs)| srcs)
        .collect())
}

pub struct Build<'a> {
    pub app: &'a Path,
    pub manifest: &'a serde_json::Value,
    /// Keeps what Cargo and the C compiler wrote for the next build.
    pub work: PathBuf,
    pub target: &'a str,
    pub minimum: &'a str,
    /// Pre-compiled host plan, avoiding a duplicate Contract compile on edits.
    pub plan: Option<&'a exact_plan::Plan>,
}

/// Objects, linker flags, and SwiftPM runtime assets produced by statically linking compiled
/// app code into an Apple `.app` bundle.
pub struct Linked {
    pub objects: Vec<PathBuf>,
    pub link_flags: Vec<String>,
    pub resource_bundles: Vec<PathBuf>,
    pub frameworks: Vec<PathBuf>,
}

/// Converts clang-style linker flags (e.g. `-ObjC`, `-weak_framework Name`) into flags accepted
/// by `swiftc` when linking an Apple app executable.
fn to_swiftc_link_flags(flags: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(flags.len());
    let mut iter = flags.iter();
    while let Some(flag) = iter.next() {
        if flag == "-ObjC" {
            out.push("-Xlinker".into());
            out.push("-ObjC".into());
        } else if flag == "-weak_framework" {
            if let Some(fw) = iter.next() {
                out.push("-Xlinker".into());
                out.push("-weak_framework".into());
                out.push("-Xlinker".into());
                out.push(fw.clone());
            }
        } else if let Some(rest) = flag.strip_prefix("-Wl,") {
            for part in rest.split(',') {
                out.push("-Xlinker".into());
                out.push(part.to_owned());
            }
        } else {
            out.push(flag.clone());
        }
    }
    out
}

impl<'a> Build<'a> {
    /// For the host that `exact dev ios` keeps.
    pub fn for_simulator(app: &'a Path, manifest: &'a serde_json::Value, work: PathBuf) -> Self {
        let minimum = manifest
            .pointer("/host/ios/minimumOS")
            .and_then(|v| v.as_str())
            .unwrap_or("16.0");
        Self {
            app,
            manifest,
            work,
            target: catalogue::target(true),
            minimum,
            plan: None,
        }
    }

    /// Puts the library into a development app after that was signed, so that an edit leaves the
    /// signed program as it is. Returns the files that the library was compiled from.
    pub fn bundle(&self, bundle: &Path) -> Result<Vec<PathBuf>, String> {
        let built = self.compile_bundle()?;
        self.copy_built(&built, bundle)?;
        Ok(built.files)
    }

    /// The library of a development app. The linker signs it.
    pub fn compile_bundle(&self) -> Result<Built, String> {
        let lock = lock_work(&self.work)?;
        let langs = self.languages()?;
        let expected = sources(self.app)?;
        let built_all = self.compile_all(&langs, false, &lock)?;
        let symbols: Vec<&str> = langs.iter().map(|l| l.entry_symbol()).collect();
        let entry = write_entry(&self.work, self.manifest, &symbols, &expected)?;
        let library = self.work.join("AppCode.dylib");
        let mut link = self.clang()?;
        link.args(["-dynamiclib", "-O1"]).arg(&entry);
        let mut files = Vec::new();
        let mut link_flags = Vec::new();
        let mut resource_bundles = Vec::new();
        let mut frameworks = Vec::new();
        let multi = built_all.len() > 1;
        for (lang, built) in built_all {
            files.extend(built.files);
            link_flags.extend(built.link_flags);
            resource_bundles.extend(built.resource_bundles);
            frameworks.extend(built.frameworks);
            if multi {
                let obj = self.work.join(format!("AppCode_{}.o", lang.id()));
                let keep = [format!("_{}", lang.entry_symbol())];
                native_views::library::isolate(
                    &built.library,
                    self.target,
                    self.minimum,
                    &keep,
                    lang == Language::Rust,
                    &obj,
                )?;
                link.arg(&obj);
            } else {
                link.arg(&built.library);
            }
        }
        if langs.contains(&Language::Swift) {
            let sdk = xcrun_sdk_path(apple_target(self.target)?.sdk)?;
            link.arg("-L").arg(sdk.join("usr/lib/swift"));
            if self.target.ends_with("-darwin") {
                link.args(["-L", "/usr/lib/swift", "-Wl,-rpath,/usr/lib/swift"]);
            }
        }
        if !frameworks.is_empty() {
            link.arg("-Wl,-rpath,@loader_path");
        }
        link.args(&link_flags)
            .args([
                "-Wl,-adhoc_codesign",
                "-Wl,-dead_strip",
                "-Wl,-exported_symbol,_exact_app_libraries",
            ])
            .args(["-install_name", "@rpath/AppCode.dylib", "-o"])
            .arg(&library);
        let label: Vec<_> = langs.iter().map(|l| l.file_name()).collect();
        run(link, &format!("link {}", label.join(", ")))?;
        Ok(Built {
            library,
            files,
            link_flags,
            resource_bundles,
            frameworks,
        })
    }

    pub fn copy_bundle(&self, library: &Path, bundle: &Path) -> Result<(), String> {
        let bundled = if apple_target(self.target)?.sdk == "macosx" {
            BUNDLED
        } else {
            IOS_BUNDLED
        };
        let to = bundle.join(bundled);
        let folder = to.parent().expect("a folder in the bundle");
        fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        fs::copy(library, &to).map_err(|e| format!("{}: {e}", to.display()))?;
        Ok(())
    }

    /// Copies a compiled development library together with any SwiftPM resource `.bundle`s and
    /// dynamic `.xcframework` slices into `bundle`, ad-hoc signing any newly embedded frameworks.
    pub fn copy_built(&self, built: &Built, bundle: &Path) -> Result<(), String> {
        self.copy_bundle(&built.library, bundle)?;
        if built.resource_bundles.is_empty() && built.frameworks.is_empty() {
            return Ok(());
        }
        let apple = apple_target(self.target)?;
        let triple = apple_triple(
            self.target,
            apple.swift_system,
            self.minimum,
            apple.simulator,
        );
        let mut ignored_args = Vec::new();
        self.stage_assets(
            &built.resource_bundles,
            &built.frameworks,
            bundle,
            &triple,
            &mut ignored_args,
        )?;
        let sign_base = if apple.sdk == "macosx" {
            bundle.join("Contents")
        } else {
            bundle.to_path_buf()
        };
        native_views::sign_frameworks(&sign_base, "-", false)?;
        Ok(())
    }

    /// Copies SwiftPM resource `.bundle`s and embeds dynamic `.xcframework` slices into `bundle`,
    /// appending the required `-Xlinker -rpath` flag when dynamic frameworks are present.
    pub fn stage_assets(
        &self,
        resource_bundles: &[PathBuf],
        frameworks: &[PathBuf],
        bundle: &Path,
        triple: &str,
        swiftc_args: &mut Vec<String>,
    ) -> Result<(), String> {
        if resource_bundles.is_empty() && frameworks.is_empty() {
            return Ok(());
        }
        let mac = triple.contains("-apple-macos");
        let resources_dir = if mac {
            bundle.join("Contents/Resources")
        } else {
            bundle.to_path_buf()
        };
        fs::create_dir_all(&resources_dir)
            .map_err(|e| format!("{}: {e}", resources_dir.display()))?;

        let mut all_bundles: Vec<PathBuf> = resource_bundles.to_vec();
        if !frameworks.is_empty() {
            let mut fw_map = BTreeMap::new();
            for fw in frameworks {
                let stem = fw
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .ok_or_else(|| format!("non-UTF-8 framework {}", fw.display()))?;
                fw_map.insert(stem.to_ascii_lowercase(), fw.clone());
            }
            let fw_root = if mac {
                bundle.join("Contents/Frameworks")
            } else {
                bundle.join("Frameworks")
            };
            for fw in fw_map.values() {
                if let Some(name) = fw.file_name() {
                    let existing = fw_root.join(name);
                    if existing.is_dir() && !existing.is_symlink() {
                        fs::remove_dir_all(&existing)
                            .map_err(|e| format!("{}: {e}", existing.display()))?;
                    }
                }
            }
            let mut embed_args = Vec::new();
            let static_res_dirs =
                native_views::embed_frameworks(&fw_map, &resources_dir, triple, &mut embed_args)?;
            for dir in static_res_dirs {
                if let Ok(entries) = fs::read_dir(&dir) {
                    for entry in entries.flatten() {
                        let p = entry.path();
                        if p.is_dir() && p.extension().is_some_and(|e| e == "bundle") {
                            all_bundles.push(p);
                        }
                    }
                }
            }
            if !embed_args.is_empty()
                && !swiftc_args
                    .windows(embed_args.len())
                    .any(|w| w == embed_args.as_slice())
            {
                swiftc_args.extend(embed_args);
            }
        }

        for src in all_bundles {
            let name = src
                .file_name()
                .ok_or_else(|| format!("resource bundle {} has no name", src.display()))?;
            let dst = resources_dir.join(name);
            if dst.is_symlink() {
                return Err(format!(
                    "resource bundle destination {} is a symlink",
                    dst.display()
                ));
            }
            if dst.is_dir() {
                fs::remove_dir_all(&dst).map_err(|e| format!("{}: {e}", dst.display()))?;
            }
            resident::copy_dir(&src, &dst, false).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// The objects, `swiftc` linker flags, resource `.bundle`s, and `.xcframework` slices for a
    /// static link into an Apple app. Each compiled library hides every name except its
    /// per-language entry symbol.
    pub fn objects_with_assets(&self, release: bool) -> Result<Linked, String> {
        let lock = lock_work(&self.work)?;
        let langs = self.languages()?;
        let expected = sources(self.app)?;
        let built_all = self.compile_all(&langs, release, &lock)?;
        let symbols: Vec<&str> = langs.iter().map(|l| l.entry_symbol()).collect();
        let entry = self.work.join("entry.o");
        let mut compile = self.clang()?;
        compile
            .args(["-c", if release { "-Os" } else { "-O1" }])
            .arg(write_entry(&self.work, self.manifest, &symbols, &expected)?);
        compile.arg("-o").arg(&entry);
        let label: Vec<_> = langs.iter().map(|l| l.file_name()).collect();
        run(
            compile,
            &format!("compile the entry of {}", label.join(", ")),
        )?;
        let mut out_objs = Vec::with_capacity(built_all.len() + 1);
        out_objs.push(entry);
        let mut raw_link_flags = Vec::new();
        let mut resource_bundles = Vec::new();
        let mut frameworks = Vec::new();
        for (lang, built) in built_all {
            let object = if langs.len() == 1 {
                self.work.join("AppCode.o")
            } else {
                self.work.join(format!("AppCode_{}.o", lang.id()))
            };
            let calls = [format!("_{}", lang.entry_symbol())];
            native_views::library::isolate(
                &built.library,
                self.target,
                self.minimum,
                &calls,
                lang == Language::Rust,
                &object,
            )?;
            out_objs.push(object);
            raw_link_flags.extend(built.link_flags);
            resource_bundles.extend(built.resource_bundles);
            frameworks.extend(built.frameworks);
        }
        Ok(Linked {
            objects: out_objs,
            link_flags: to_swiftc_link_flags(&raw_link_flags),
            resource_bundles,
            frameworks,
        })
    }

    pub fn objects_with_flags(&self, release: bool) -> Result<(Vec<PathBuf>, Vec<String>), String> {
        let linked = self.objects_with_assets(release)?;
        Ok((linked.objects, linked.link_flags))
    }

    pub fn objects(&self, release: bool) -> Result<Vec<PathBuf>, String> {
        Ok(self.objects_with_flags(release)?.0)
    }

    fn languages(&self) -> Result<Vec<Language>, String> {
        let host = if self.target.ends_with("-darwin") {
            Host::Macos
        } else if self.target.ends_with("-watchos") || self.target.ends_with("-watchos-sim") {
            Host::Watchos
        } else {
            Host::Ios
        };
        let found = detect_all_for(self.app, host)?;
        if found.is_empty() {
            return Err(format!(
                "no compiled app code file in {}",
                self.app.display()
            ));
        }
        Ok(found.into_iter().map(|(lang, _)| lang).collect())
    }

    fn clang(&self) -> Result<Command, String> {
        let apple = apple_target(self.target)?;
        let triple = apple_triple(
            self.target,
            apple.clang_system,
            self.minimum,
            apple.simulator,
        );
        let mut clang = crate::tool_command("xcrun");
        clang.args(["--sdk", apple.sdk, "clang", "-target", &triple]);
        Ok(clang)
    }

    fn compile_all(
        &self,
        langs: &[Language],
        release: bool,
        lock: &WorkLock,
    ) -> Result<Vec<(Language, Built)>, String> {
        let plans = if langs.iter().any(|l| l.needs_plans()) {
            let host = if self.target.ends_with("-darwin") {
                "macos"
            } else if self.target.ends_with("-watchos") || self.target.ends_with("-watchos-sim") {
                "watchos"
            } else {
                "ios"
            };
            Some(contract::app_code_plans(self.app, self.plan, Some(host))?)
        } else {
            None
        };
        self.package(plans.as_ref(), |package| {
            let mut out = Vec::with_capacity(langs.len());
            for &lang in langs {
                out.push((lang, package.build_lang_with_lock(lang, release, lock)?));
            }
            Ok(out)
        })
    }

    /// The files that the last development libraries were compiled from.
    pub fn files(&self) -> Vec<PathBuf> {
        self.package(None, |package| Ok(package.built_files(false)))
            .unwrap_or_default()
    }

    fn package<T>(
        &self,
        plans: Option<&exact_library_build::ContractPlans>,
        act: impl Fn(Package) -> Result<T, String>,
    ) -> Result<T, String> {
        act(Package {
            app: self.app,
            root: &root(),
            // Cargo does not compile again for another minimum.
            work: &self.work.join(self.minimum),
            target: self.target,
            crate_type: CrateType::StaticLib,
            env: &[(apple_target(self.target)?.min_env, self.minimum)],
            plans,
        })
    }
}

#[cfg(test)]
#[path = "app_code_tests.rs"]
mod tests;
