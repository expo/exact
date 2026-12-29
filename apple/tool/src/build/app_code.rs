//! Compiled app code (`app.rs`, `app.c`, `app.swift`) beside `app.contract`, as one library
//! (LLP 1279 D1, D2). A development build opens it as the app starts, so an edit compiles no host.
//! A release links it.
use super::*;
pub use exact_library_build::{detect, detect_for, file, sends, sources, Host, Language};
use exact_library_build::{grants, run, write_entry, Built, CrateType, Package};
use std::{process::Command, result::Result};

/// Its place in a development app for the Mac.
pub const BUNDLED: &str = "Contents/Frameworks/AppCode.dylib";
/// Its place in a development app for the iOS Simulator.
pub const IOS_BUNDLED: &str = "Frameworks/AppCode.dylib";

pub const STANDALONE: &str =
    "An app with app.rs needs a standalone build. Run `exact build macos` without a host pack.";
pub const IOS_STANDALONE: &str = "An app with app.rs needs a standalone iOS build with the direct profile. Run `exact build ios --sdk simulator` or `exact build ios --sdk device --unsigned` from source without a host pack, and add `--release` for a release.";
pub const NO_COLLECTIONS: &str = "Use app.rs in a standalone app without collections.";
pub const NO_DELIVERY: &str =
    "An app with app.rs takes no signed updates yet. Remove delivery.json.";
pub const NO_QUERIES: &str = "Use either app.rs or rust.module.package, not both.";
pub const NO_DATA_ACTOR: &str = "Remove dataActor from app.json when using app.rs.";
pub const NO_CANVAS: &str = "Use app.rs without a Canvas drawer or Rust world.";
pub const NO_PRESS: &str = "Export the source that `press` in live_activities names from app.ts. app.rs cannot answer it yet.";
pub const NO_BACKGROUND_TASKS: &str = "Remove background_tasks from app.json when using app.rs.";

pub const HEADER: &str =
    "bool exact_app_libraries_install(void *, const void *);\nconst void *exact_app_libraries(void);\n";

/// A statically linked build calls the entry that is linked into it.
pub const LINKED: &str = r#"let hasAppCode = true
func installAppCode(_ worker: UnsafeMutableRawPointer) -> Bool {
  exact_app_libraries_install(worker, exact_app_libraries())
}
"#;

/// The one place that loads code into a process, and only as a development app starts. An app
/// without `app.rs` has no such file.
pub const LOADED: &str = r#"private let appCode = Bundle.main.privateFrameworksPath.map { $0 + "/AppCode.dylib" }
let hasAppCode = appCode.map(FileManager.default.fileExists(atPath:)) ?? false
func installAppCode(_ worker: UnsafeMutableRawPointer) -> Bool {
  guard hasAppCode, let appCode else { return true }
  typealias Entry = @convention(c) () -> UnsafeRawPointer?
  guard let library = dlopen(appCode, RTLD_NOW), let entry = dlsym(library, "exact_app_libraries")
  else {
    fputs("exact: \(dlerror().map { String(cString: $0) } ?? "app.rs has no entry")\n", stderr)
    return false
  }
  return exact_app_libraries_install(worker, unsafeBitCast(entry, to: Entry.self)())
}
"#;

pub const NONE: &str = "let hasAppCode = false\n@inline(__always) func installAppCode(_: UnsafeMutableRawPointer) -> Bool { true }\n";

/// Refuses iOS combinations that compiled app code cannot run yet, and returns its exported source
/// names.
pub fn check_ios(
    app: &Path,
    manifest: &contract::Manifest,
    origin: bool,
    canvas: bool,
) -> Result<Vec<String>, String> {
    if detect_for(app, Host::Ios)?.is_none() {
        return Ok(Vec::new());
    }
    reject_if!(origin => NO_COLLECTIONS.into());
    reject_if!(app.join("delivery.json").exists() => NO_DELIVERY.into());
    reject_if!(manifest.json.pointer("/rust/module/package").and_then(|v| v.as_str()).is_some() => NO_QUERIES.into());
    reject_if!(!manifest.data_actor().is_empty() => NO_DATA_ACTOR.into());
    reject_if!(canvas || manifest.draws_in_rust() => NO_CANVAS.into());
    reject_if!(manifest.json["background_tasks"]
        .as_array()
        .is_some_and(|rows| !rows.is_empty()) =>
        NO_BACKGROUND_TASKS.into());
    let press = |row: &serde_json::Value| row["press"].is_string();
    let activities = manifest.json["live_activities"].as_array();
    reject_if!(!app.join("app.ts").is_file() && !app.join("app.ibc").is_file()
        && activities.is_some_and(|rows| rows.iter().any(press)) => NO_PRESS.into());
    grants(&manifest.json)?;
    sources(app)
}

pub struct Build<'a> {
    pub app: &'a Path,
    pub manifest: &'a serde_json::Value,
    /// Keeps what Cargo and the C compiler wrote for the next build.
    pub work: PathBuf,
    pub target: &'a str,
    pub minimum: &'a str,
}

struct Platform {
    sdk: &'static str,
    system: &'static str,
    /// The variable that gives Cargo the oldest system.
    minimum: &'static str,
    bundled: &'static str,
}

impl<'a> Build<'a> {
    /// For the host that `exact dev ios` keeps.
    pub fn for_simulator(app: &'a Path, manifest: &'a serde_json::Value, work: PathBuf) -> Self {
        let (target, minimum) = (catalogue::target(true), "16.0");
        Self {
            app,
            manifest,
            work,
            target,
            minimum,
        }
    }

    /// Puts the library into a development app after that was signed, so that an edit of `app.rs`
    /// leaves the signed program as it is. Returns the files that the library was compiled from.
    pub fn bundle(&self, bundle: &Path) -> Result<Vec<PathBuf>, String> {
        let built = self.compile_bundle()?;
        self.copy_bundle(&built.library, bundle)?;
        Ok(built.files)
    }

    /// The library of a development app. The linker signs it.
    pub fn compile_bundle(&self) -> Result<Built, String> {
        let lang = self.language()?;
        let built = self.compile(false)?;
        let library = self.work.join("AppCode.dylib");
        let mut link = self.clang()?;
        link.args(["-dynamiclib", "-O1"])
            .arg(write_entry(&self.work, self.manifest)?)
            .arg(&built.library);
        if lang == Language::Swift {
            let sdk = self.sdk_path()?;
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
        let to = bundle.join(self.platform()?.bundled);
        let folder = to.parent().expect("a folder in the bundle");
        fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        fs::copy(library, &to).map_err(|e| format!("{}: {e}", to.display()))?;
        Ok(())
    }

    /// The objects for a link into the app. The compiled library hides every name except its entry.
    pub fn objects(&self, release: bool) -> Result<[PathBuf; 2], String> {
        let lang = self.language()?;
        let archive = self.compile(release)?.library;
        let entry = self.work.join("entry.o");
        let mut compile = self.clang()?;
        compile
            .args(["-c", if release { "-Os" } else { "-O1" }])
            .arg(write_entry(&self.work, self.manifest)?);
        compile.arg("-o").arg(&entry);
        run(
            compile,
            &format!("compile the entry of {}", lang.file_name()),
        )?;
        let object = self.work.join("AppCode.o");
        let calls = ["_exact_library_app".to_owned()];
        native_views::library::isolate_library(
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
        } else {
            Host::Ios
        };
        detect_for(self.app, host)?
            .map(|(lang, _)| lang)
            .ok_or_else(|| format!("no compiled app code file in {}", self.app.display()))
    }

    fn platform(&self) -> Result<Platform, String> {
        let (sdk, system, minimum, bundled) = match self.target {
            t if t.ends_with("-darwin") => {
                ("macosx", "macosx", "MACOSX_DEPLOYMENT_TARGET", BUNDLED)
            }
            t if t.ends_with("-ios-sim") => (
                "iphonesimulator",
                "ios",
                "IPHONEOS_DEPLOYMENT_TARGET",
                IOS_BUNDLED,
            ),
            t if t.ends_with("-ios") => {
                ("iphoneos", "ios", "IPHONEOS_DEPLOYMENT_TARGET", IOS_BUNDLED)
            }
            other => return Err(format!("app.rs does not target {other}")),
        };
        Ok(Platform {
            sdk,
            system,
            minimum,
            bundled,
        })
    }

    fn clang(&self) -> Result<Command, String> {
        let platform = self.platform()?;
        let arch = self.target.split('-').next().unwrap_or_default();
        let arch = arch.replace("aarch64", "arm64");
        let simulator = if self.target.ends_with("-sim") {
            "-simulator"
        } else {
            ""
        };
        let mut clang = crate::tool_command("xcrun");
        clang.args(["--sdk", platform.sdk, "clang", "-target"]);
        clang.arg(format!(
            "{arch}-apple-{}{}{simulator}",
            platform.system, self.minimum
        ));
        Ok(clang)
    }

    fn sdk_path(&self) -> Result<PathBuf, String> {
        let platform = self.platform()?;
        let output = crate::tool_command("xcrun")
            .args(["--sdk", platform.sdk, "--show-sdk-path"])
            .output()
            .map_err(|e| format!("xcrun --sdk {} --show-sdk-path: {e}", platform.sdk))?;
        if !output.status.success() {
            return Err(format!(
                "xcrun --sdk {} --show-sdk-path:\n{}",
                platform.sdk,
                String::from_utf8_lossy(&output.stderr)
            ));
        }
        Ok(PathBuf::from(
            String::from_utf8_lossy(&output.stdout).trim(),
        ))
    }

    fn compile(&self, release: bool) -> Result<Built, String> {
        self.package(|package| package.build(release))
    }

    #[cfg(test)]
    fn cargo(&self, release: bool) -> Result<Built, String> {
        self.compile(release)
    }

    /// The files that the last development library was compiled from.
    pub fn files(&self) -> Vec<PathBuf> {
        let built = self.package(|package| package.built(false));
        built.map_or_else(|_| Vec::new(), |built| built.files)
    }

    fn package<T>(&self, act: impl Fn(Package) -> Result<T, String>) -> Result<T, String> {
        act(Package {
            app: self.app,
            root: &root(),
            // Cargo does not compile again for another minimum.
            work: &self.work.join(self.minimum),
            target: self.target,
            crate_type: CrateType::StaticLib,
            env: &[(self.platform()?.minimum, self.minimum)],
        })
    }
}

#[cfg(test)]
#[path = "app_code_tests.rs"]
mod tests;
