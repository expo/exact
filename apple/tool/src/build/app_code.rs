//! `app.rs` beside `app.contract`, as one library (LLP 1279 D1, D2). A development build opens it
//! as the app starts, so an edit compiles no host. A release links it.
use super::*;
pub use exact_library_build::{file, sources, FILE};
use std::{process::Command, result::Result};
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

/// Whether the code can send a request, so that the host links a sender.
pub fn sends(manifest: &serde_json::Value) -> bool {
    grants(manifest)
        .lines()
        .any(|line| line.starts_with("net.fetch "))
}

fn grants(manifest: &serde_json::Value) -> String {
    let lines = manifest["grants"].as_array().into_iter().flatten();
    lines
        .filter_map(|line| line.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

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
            .arg(self.entry()?)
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
        compile.args(["-c", "-Os"]).arg(self.entry()?);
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
        let root = root();
        exact_library_build::Package {
            app: self.app,
            root: &root,
            work: &self.work,
            target: self.target,
            crate_type: exact_library_build::CrateType::StaticLib,
            env: &[("MACOSX_DEPLOYMENT_TARGET", self.minimum)],
        }
        .build(release)
    }

    /// Names the libraries of this app and its grants, which are fixed when the app is built.
    fn entry(&self) -> Result<PathBuf, String> {
        let grants = grants(self.manifest);
        let bytes: String = grants.bytes().map(|byte| format!("{byte},")).collect();
        let text = format!(
            "#include <stddef.h>\n#include <stdint.h>\n\
             typedef const void *(*library)(const void *);\nconst void *exact_library_app(const void *);\n\
             static const library entries[] = {{exact_library_app}};\n\
             static const uint8_t grants[] = {{{bytes}0}};\n\
             static const struct {{ const library *entries; size_t count; const uint8_t *grants; size_t length; }}\n\
             libraries = {{entries, 1, grants, {}}};\n\
             const void *exact_app_libraries(void) {{ return &libraries; }}\n",
            grants.len()
        );
        let file = self.work.join("entry.c");
        exact_library_build::write_changed(&file, &text)?;
        Ok(file)
    }
}

fn run(mut command: Command, what: &str) -> Result<(), String> {
    let out = command.output().map_err(|e| format!("{what}: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!("{what}:\n{}", String::from_utf8_lossy(&out.stderr)))
}

#[cfg(test)]
#[path = "app_code_tests.rs"]
mod tests;
