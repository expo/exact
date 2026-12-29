//! `app.rs` beside `app.contract`, as one library (LLP 1279 D1, D2). A development build opens it
//! as the app starts, so an edit compiles no host. A release links it.
use super::*;
pub use exact_library_build::{file, sends, sources};
use exact_library_build::{grants, run, write_entry, CargoBuild};
use std::{process::Command, result::Result};

#[cfg(test)]
use exact_library_build::FILE;

/// Its place in a development app.
pub const BUNDLED: &str = "Contents/Frameworks/AppCode.dylib";

pub const STANDALONE: &str =
    "An app with app.rs needs a standalone build. Run `exact build macos` without a host pack.";

pub const HEADER: &str =
    "bool exact_app_libraries_install(void *, const void *);\nconst void *exact_app_libraries(void);\n";

/// A release calls the entry that is linked into it.
pub const LINKED: &str = r#"let macHasAppCode = true
func installAppCode(_ worker: UnsafeMutableRawPointer) -> Bool {
  exact_app_libraries_install(worker, exact_app_libraries())
}
"#;

/// The one place that loads code into a process, and only as a development app starts. An app
/// without `app.rs` has no such file.
pub const LOADED: &str = r#"private let appCode = Bundle.main.privateFrameworksPath.map { $0 + "/AppCode.dylib" }
let macHasAppCode = appCode.map(FileManager.default.fileExists(atPath:)) ?? false
func installAppCode(_ worker: UnsafeMutableRawPointer) -> Bool {
  guard macHasAppCode, let appCode else { return true }
  typealias Entry = @convention(c) () -> UnsafeRawPointer?
  guard let library = dlopen(appCode, RTLD_NOW), let entry = dlsym(library, "exact_app_libraries")
  else {
    fputs("exact: \(dlerror().map { String(cString: $0) } ?? "app.rs has no entry")\n", stderr)
    return false
  }
  return exact_app_libraries_install(worker, unsafeBitCast(entry, to: Entry.self)())
}
"#;

pub const NONE: &str =
    "@inline(__always) func installAppCode(_: UnsafeMutableRawPointer) -> Bool { true }\n";

pub struct Build<'a> {
    pub app: &'a Path,
    pub manifest: &'a serde_json::Value,
    /// Keeps what Cargo and the C compiler wrote for the next build.
    pub work: PathBuf,
    pub target: &'a str,
    pub minimum: &'a str,
}

impl Build<'_> {
    /// Puts the library into a development app after that was signed, so that an edit of `app.rs`
    /// leaves the signed program as it is. The linker signs the library.
    pub fn bundle(&self, bundle: &Path) -> Result<(), String> {
        let archive = self.cargo(false)?;
        let library = bundle.join(BUNDLED);
        let folder = library.parent().expect("a folder in the bundle");
        fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let mut link = self.clang();
        link.args(["-dynamiclib", "-O1"])
            .arg(write_entry(&self.work, &grants(self.manifest))?)
            .arg(archive)
            .args([
                "-Wl,-dead_strip",
                "-Wl,-exported_symbol,_exact_app_libraries",
            ])
            .args(["-install_name", "@rpath/AppCode.dylib", "-o"])
            .arg(&library);
        run(link, "link app.rs")
    }

    /// The objects for the link of a release. The one from Rust hides every name except its entry.
    pub fn objects(&self) -> Result<[PathBuf; 2], String> {
        let archive = self.cargo(true)?;
        let entry = self.work.join("entry.o");
        let mut compile = self.clang();
        compile
            .args(["-c", "-Os"])
            .arg(write_entry(&self.work, &grants(self.manifest))?);
        compile.arg("-o").arg(&entry);
        run(compile, "compile the entry of app.rs")?;
        let object = self.work.join("AppCode.o");
        let calls = ["_exact_library_app".to_owned()];
        native_views::library::isolate(&archive, self.target, self.minimum, &calls, &object)?;
        Ok([entry, object])
    }

    fn clang(&self) -> Command {
        let arch = self.target.split('-').next().unwrap_or_default();
        let arch = arch.replace("aarch64", "arm64");
        let mut clang = Command::new("xcrun");
        clang.args(["--sdk", "macosx", "clang", "-target"]);
        clang.arg(format!("{arch}-apple-macosx{}", self.minimum));
        clang
    }

    fn cargo(&self, release: bool) -> Result<PathBuf, String> {
        CargoBuild {
            app: self.app,
            root: &root(),
            work: &self.work,
            target: self.target,
            release,
        }
        .build(|cargo| {
            cargo.env("MACOSX_DEPLOYMENT_TARGET", self.minimum);
        })
    }
}

#[cfg(test)]
#[path = "app_code_tests.rs"]
mod tests;
