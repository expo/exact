//! Compiled app code (`app.rs`, `app.c`, `app.swift`) beside `app.contract`, as one library
//! (LLP 1279 D1, D2). A development build opens it as the app starts, so an edit compiles no host.
//! A release links it.
use super::*;
use exact_library_build::{
    apple_target, apple_triple, grants, lock_work, run, write_entry, xcrun_sdk_path, Built,
    CrateType, Package, WorkLock,
};
pub use exact_library_build::{
    capabilities, check_sources, delivery_digest, detect, detect_for, direct, drawing_only_module,
    file, sends, sources, Host, Language,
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
        "An app with {file} needs a standalone iOS build with the direct profile. Build from source without a host pack. {} Add `--release` for an unsigned release.", exact_apple_stamp::classify::STANDALONE_BUILD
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
    exact_library_build::c_headers(app, &root(), target, &[(apple.min_env, minimum)])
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
    detect(app)
        .ok()
        .flatten()
        .map_or("app.rs", |(lang, _)| lang.file_name())
}

pub const HEADER: &str =
    "bool exact_app_libraries_install(void *, const void *);\nconst void *exact_app_libraries(void);\n";

pub const ACCOUNT_HEADER: &str =
    "bool exact_account_origin_install_app_libraries(void *, const void *);\nconst void *exact_app_libraries(void);\n";

pub const ACCOUNT_HTTP_HEADER: &str =
    "bool exact_account_origin_install_library_http(void *, void *(*)(void *, void (*)(void *, uint64_t, bool, uint16_t, const uint8_t *, size_t, const uint8_t *, size_t), void (*)(void *)), void (*)(void *, uint64_t, const uint8_t *, size_t, const uint8_t *, size_t, uint8_t, uint64_t), void (*)(void *, uint64_t), void (*)(void *));\n";

/// Emits the C declarations and concrete `installAccountAppCode` Swift overload for an Apple
/// account-origin app that uses compiled app code.
pub fn account_links(development: bool, http: bool, header: &mut String, swift: &mut String) {
    header.push_str(ACCOUNT_HEADER);
    if http {
        header.push_str(http_links::LIBRARY_HTTP_HEADER);
        header.push_str(ACCOUNT_HTTP_HEADER);
    }
    swift.push_str(&account_swift(development, http));
}

pub fn account_swift(development: bool, http: bool) -> String {
    let http_install = if http {
        "  _ = exact_account_origin_install_library_http(\n    origin, openLibraryHTTP, startLibraryHTTP, cancelLibraryHTTP, closeLibraryHTTP)\n"
    } else {
        ""
    };
    if development {
        format!(
            r#"private let accountAppCode = Bundle.main.privateFrameworksPath.map {{ $0 + "/AppCode.dylib" }}
func installAccountAppCode(_ origin: UnsafeMutableRawPointer) {{
{http_install}  guard let accountAppCode, FileManager.default.fileExists(atPath: accountAppCode) else {{ return }}
  typealias Entry = @convention(c) () -> UnsafeRawPointer?
  guard let library = dlopen(accountAppCode, RTLD_NOW), let entry = dlsym(library, "exact_app_libraries")
  else {{
    fputs("exact: \(dlerror().map {{ String(cString: $0) }} ?? "AppCode.dylib has no entry")\n", stderr)
    return
  }}
  _ = exact_account_origin_install_app_libraries(origin, unsafeBitCast(entry, to: Entry.self)())
}}
"#
        )
    } else {
        format!(
            r#"func installAccountAppCode(_ origin: UnsafeMutableRawPointer) {{
{http_install}  _ = exact_account_origin_install_app_libraries(origin, exact_app_libraries())
}}
"#
        )
    }
}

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

pub const BACKGROUND_LIBRARY_HEADER: &str =
    "bool exact_library_background_call(const uint8_t *, size_t, const void *, const uint8_t *, size_t, const uint8_t *, size_t, void *, void (*)(void *, const uint8_t *, size_t));\n";

pub const BACKGROUND_LIBRARY_HTTP_HEADER: &str =
    "bool exact_library_background_call_http(const uint8_t *, size_t, const void *, const uint8_t *, size_t, const uint8_t *, size_t, \
void *(*)(void *, void (*)(void *, uint64_t, bool, uint16_t, const uint8_t *, size_t, const uint8_t *, size_t), void (*)(void *)), \
void (*)(void *, uint64_t, const uint8_t *, size_t, const uint8_t *, size_t, uint8_t, uint64_t), \
void (*)(void *, uint64_t), \
void (*)(void *), \
void *, void (*)(void *, const uint8_t *, size_t));\n";

/// A statically linked build calls the entry that is linked into it.
pub const LINKED: &str = r#"let hasAppCode = true
func installAppCode(_ worker: UnsafeMutableRawPointer) -> Bool {
  exact_app_libraries_install(worker, exact_app_libraries())
}
"#;

/// The one place that loads code into a process, and only as a development app starts. An app
/// without compiled app code has no such file.
pub const LOADED: &str = r#"private let appCode = Bundle.main.privateFrameworksPath.map { $0 + "/AppCode.dylib" }
let hasAppCode = appCode.map(FileManager.default.fileExists(atPath:)) ?? false
func installAppCode(_ worker: UnsafeMutableRawPointer) -> Bool {
  guard hasAppCode, let appCode else { return true }
  typealias Entry = @convention(c) () -> UnsafeRawPointer?
  guard let library = dlopen(appCode, RTLD_NOW), let entry = dlsym(library, "exact_app_libraries")
  else {
    fputs("exact: \(dlerror().map { String(cString: $0) } ?? "AppCode.dylib has no entry")\n", stderr)
    return false
  }
  return exact_app_libraries_install(worker, unsafeBitCast(entry, to: Entry.self)())
}
"#;

pub const NONE: &str = "let hasAppCode = false\n@inline(__always) func installAppCode(_: UnsafeMutableRawPointer) -> Bool { true }\n";

/// Checks compiled app code on iOS (host support, minimum OS, grants, source ownership, and
/// `dataActor` disjointness) and returns its exported source names.
pub fn check_ios(
    app: &Path,
    plan: &exact_plan::Plan,
    manifest: &contract::Manifest,
    _origin: bool,
    _canvas: bool,
) -> Result<Vec<String>, String> {
    let Some((lang, _)) = detect_for(app, Host::Ios)? else {
        return Ok(Vec::new());
    };
    let file = lang.file_name();
    if let Some(req) = capabilities::minimum_os(lang.id(), Host::Ios) {
        let below = manifest.json.pointer("/host/ios/minimumOS").is_none()
            || exact_apple_stamp::plist::minimum_os(manifest, Some(req.version)).is_err();
        reject_if!(below => req.refusal.into());
    }
    grants(&manifest.json)?;
    let exported = check_sources(app, lang, &exact_core_plan::app_sources(plan))?;
    if let Some(overlap) = manifest
        .data_actor()
        .iter()
        .find(|name| exported.iter().any(|s| s == *name))
    {
        return Err(format!(
            "dataActor names `{overlap}`, which is exported by {file}; remove `{overlap}` from dataActor.sources ({file} keeps its own state) or export `{overlap}` from app.ts."
        ));
    }
    Ok(exported)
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
        self.copy_bundle(&built.library, bundle)?;
        Ok(built.files)
    }

    /// The library of a development app. The linker signs it.
    pub fn compile_bundle(&self) -> Result<Built, String> {
        let lock = lock_work(&self.work)?;
        let lang = self.language()?;
        let expected = sources(self.app)?;
        let built = self.compile(false, &lock)?;
        let library = self.work.join("AppCode.dylib");
        let mut link = self.clang()?;
        link.args(["-dynamiclib", "-O1"])
            .arg(write_entry(&self.work, self.manifest, &expected)?)
            .arg(&built.library);
        if lang == Language::Swift {
            let sdk = xcrun_sdk_path(apple_target(self.target)?.sdk)?;
            link.arg("-L").arg(sdk.join("usr/lib/swift"));
            if self.target.ends_with("-darwin") {
                link.args(["-L", "/usr/lib/swift", "-Wl,-rpath,/usr/lib/swift"]);
            }
        }
        link.args([
            "-Wl,-adhoc_codesign",
            "-Wl,-dead_strip",
            "-Wl,-exported_symbol,_exact_app_libraries",
        ])
        .args(["-install_name", "@rpath/AppCode.dylib", "-o"])
        .arg(&library);
        run(link, &format!("link {}", lang.file_name()))?;
        Ok(Built { library, ..built })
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

    /// The objects for a link into the app. The compiled library hides every name except its entry.
    pub fn objects(&self, release: bool) -> Result<[PathBuf; 2], String> {
        let lock = lock_work(&self.work)?;
        let lang = self.language()?;
        let expected = sources(self.app)?;
        let archive = self.compile(release, &lock)?.library;
        let entry = self.work.join("entry.o");
        let mut compile = self.clang()?;
        compile
            .args(["-c", if release { "-Os" } else { "-O1" }])
            .arg(write_entry(&self.work, self.manifest, &expected)?);
        compile.arg("-o").arg(&entry);
        run(
            compile,
            &format!("compile the entry of {}", lang.file_name()),
        )?;
        let object = self.work.join("AppCode.o");
        let calls = ["_exact_library_app".to_owned()];
        native_views::library::isolate(
            &archive,
            self.target,
            self.minimum,
            &calls,
            lang == Language::Rust,
            &object,
        )?;
        Ok([entry, object])
    }

    fn language(&self) -> Result<Language, String> {
        let host = if self.target.ends_with("-darwin") {
            Host::Macos
        } else if self.target.ends_with("-watchos") || self.target.ends_with("-watchos-sim") {
            Host::Watchos
        } else {
            Host::Ios
        };
        detect_for(self.app, host)?
            .map(|(lang, _)| lang)
            .ok_or_else(|| format!("no compiled app code file in {}", self.app.display()))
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

    fn compile(&self, release: bool, lock: &WorkLock) -> Result<Built, String> {
        let plans = if self.app.join("app.rs").is_file() {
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
            package.build_with_lock(release, lock)
        })
    }

    /// The files that the last development library was compiled from.
    pub fn files(&self) -> Vec<PathBuf> {
        let built = self.package(None, |package| package.built(false));
        built.map_or_else(|_| Vec::new(), |built| built.files)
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
