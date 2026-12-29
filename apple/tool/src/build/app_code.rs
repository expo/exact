//! `app.rs` beside `app.contract`, as one library (LLP 1279 D1, D2). A development build opens it
//! as the app starts, so an edit compiles no host. A release links it.
use super::*;
use std::{process::Command, result::Result};

const FILE: &str = "app.rs";
/// Its place in a development app.
pub const BUNDLED: &str = "Contents/Frameworks/AppCode.dylib";

pub const STANDALONE: &str =
    "An app with app.rs needs a standalone build. Run `exact build macos` without a host pack.";

pub const HEADER: &str =
    "bool exact_app_libraries_install(void *, const void *);\nconst void *exact_app_libraries(void);\n";

/// A release calls the entry that is linked into it.
pub const LINKED: &str = r#"func installAppCode(_ worker: UnsafeMutableRawPointer) -> Bool {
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

/// The file of the app's compiled code, if it has one.
pub fn file(app: &Path) -> Option<PathBuf> {
    let file = app.join(FILE);
    file.is_file().then_some(file)
}

/// The sources that `exact_app::export!` in `app.rs` names. The others are `app.ts`'s.
pub fn sources(app: &Path) -> Result<Vec<String>, String> {
    let_or_return!(Some(file) = file(app) => Ok(Vec::new()));
    let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let names = format!("\n{text}")
        .split_once("\nexact_app::export!(")
        .and_then(|(_, rest)| rest.split_once(");")?.0.rsplit_once(':'))
        .map(|(_, names)| names.to_owned())
        .ok_or("app.rs names its sources in a line that starts with exact_app::export!, such as exact_app::export!(Notes: notes, addNote);")?;
    let names = names.split(',').map(str::trim);
    Ok(names.filter(|n| !n.is_empty()).map(str::to_owned).collect())
}

/// Whether the code can send a request, so that the host links a sender.
pub fn sends(manifest: &serde_json::Value) -> bool {
    grants(manifest)
        .lines()
        .any(|line| line.split_whitespace().next() == Some("net.fetch"))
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
    /// leaves the signed program as it is. The linker signs the library. Returns the files that the
    /// library was compiled from.
    pub fn bundle(&self, bundle: &Path) -> Result<Vec<PathBuf>, String> {
        let archive = self.cargo(false)?;
        let library = bundle.join(BUNDLED);
        let folder = library.parent().expect("a folder in the bundle");
        fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let mut link = self.clang();
        link.args(["-dynamiclib", "-O1"])
            .arg(self.entry()?)
            .arg(&archive)
            .args([
                "-Wl,-adhoc_codesign",
                "-Wl,-dead_strip",
                "-Wl,-exported_symbol,_exact_app_libraries",
            ])
            .args(["-install_name", "@rpath/AppCode.dylib", "-o"])
            .arg(&library);
        run(link, "link app.rs")?;
        let record = archive.with_extension("d");
        let text = fs::read_to_string(&record).map_err(|e| format!("{}: {e}", record.display()))?;
        Ok(depends(&text))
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
        let package = self.work.join("package");
        fs::create_dir_all(&package).map_err(|e| e.to_string())?;
        let path = |path: &Path| toml::Value::try_from(path).map_err(|e| e.to_string());
        let manifest = format!(
            "[package]\nname = \"exact-app-code\"\nversion = \"0.0.0\"\nedition = \"2021\"\npublish = false\n\n\
             [lib]\npath = {}\ncrate-type = [\"staticlib\"]\n\n\
             [dependencies]\nexact-app = {{ path = {} }}\n\n\
             [profile.dev]\ndebug = \"line-tables-only\"\n\n\
             [profile.release]\nopt-level = 3\nlto = true\ncodegen-units = 1\n\n[workspace]\n",
            path(&self.app.join(FILE))?,
            path(&root().join("app-library/sdk"))?,
        );
        let file = package.join("Cargo.toml");
        write_changed(&file, &manifest)?;
        // Cargo does not compile again for another minimum.
        let target = self.work.join(format!("cargo-{}", self.minimum));
        let mut cargo = Command::new("cargo");
        // The checkout names the compiler.
        cargo
            .current_dir(root())
            .args(["build", "--offline", "--quiet", "--target", self.target])
            .args(release.then_some("--release"))
            .arg("--manifest-path")
            .arg(&file)
            .arg("--target-dir")
            .arg(&target)
            // Cargo then takes no flag or wrapper from the author's own configuration, such as one
            // that ends the app at a panic.
            .env("CARGO_ENCODED_RUSTFLAGS", "")
            .env("RUSTC_WRAPPER", "")
            .env("RUSTC_WORKSPACE_WRAPPER", "")
            .env("MACOSX_DEPLOYMENT_TARGET", self.minimum);
        run(cargo, "compile app.rs")?;
        let profile = if release { "release" } else { "debug" };
        Ok(target
            .join(self.target)
            .join(profile)
            .join("libexact_app_code.a"))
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
        write_changed(&file, &text)?;
        Ok(file)
    }
}

/// The files in a record that Cargo writes in the form of a Makefile, with `\ ` for a space.
fn depends(record: &str) -> Vec<PathBuf> {
    let files = record.split_once(": ").map_or("", |(_, files)| files);
    let files = files.lines().next().unwrap_or_default();
    let files = files.replace("\\ ", "\0");
    let files = files.split_whitespace();
    files.map(|file| file.replace('\0', " ").into()).collect()
}

fn write_changed(file: &Path, text: &str) -> Result<(), String> {
    if fs::read(file).ok().as_deref() == Some(text.as_bytes()) {
        return Ok(());
    }
    fs::write(file, text).map_err(|e| format!("{}: {e}", file.display()))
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
