//! `app.rs` beside `app.contract`, as one library (LLP 1279 D1, D2). A development build opens it
//! as the app starts, so an edit compiles no host. A release links it.
use super::*;
use sha2::{Digest, Sha256};
use std::{process::Command, result::Result};

const FILE: &str = "app.rs";
/// Its place in a macOS development app.
pub const BUNDLED: &str = "Contents/Frameworks/AppCode.dylib";
/// Its place in an iOS Simulator development app.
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

/// Refuses iOS combinations that `app.rs` cannot run yet, and returns its exported source names.
pub fn check_ios(
    app: &Path,
    manifest: &contract::Manifest,
    origin: bool,
    canvas: bool,
) -> Result<Vec<String>, String> {
    if file(app).is_none() {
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
    sources(app)
}

/// The file of the app's compiled code, if it has one.
pub fn file(app: &Path) -> Option<PathBuf> {
    let file = app.join(FILE);
    file.is_file().then_some(file)
}

/// The sources that `exact_app::export!` in `app.rs` names. The others are `app.ts`'s.
pub fn sources(app: &Path) -> Result<Vec<String>, String> {
    let_or_return!(Some(file) = file(app) => Ok(Vec::new()));
    let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let names = text
        .split_once("\nexact_app::export!(")
        .and_then(|(_, rest)| rest.split_once(':')?.1.split_once(");"))
        .ok_or("app.rs names its sources in one line that starts with exact_app::export!, such as exact_app::export!(Notes: notes, addNote);")?;
    let names = names.0.split(',').map(str::trim);
    Ok(names.filter(|n| !n.is_empty()).map(str::to_owned).collect())
}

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
    /// Compiles and caches the dynamic library for a development app in `self.work`.
    pub fn compile_bundle(&self) -> Result<PathBuf, String> {
        let archive = self.cargo(false)?;
        let entry = self.entry()?;
        let cached = self.work.join("AppCode.dylib");
        let key_file = self.work.join("AppCode.key");
        let key = bundle_key(self.target, self.minimum, &entry, &archive)?;
        if !cached.is_file() || fs::read_to_string(&key_file).ok().as_deref() != Some(&key) {
            let mut link = self.clang()?;
            link.args(["-dynamiclib", "-O1"])
                .arg(&entry)
                .arg(&archive)
                .args([
                    "-Wl,-dead_strip",
                    "-Wl,-exported_symbol,_exact_app_libraries",
                ])
                .args(["-install_name", "@rpath/AppCode.dylib", "-o"])
                .arg(&cached);
            run(link, "link app.rs")?;
            fs::write(&key_file, &key).map_err(|e| format!("{}: {e}", key_file.display()))?;
        }
        Ok(cached)
    }

    /// Copies a compiled dynamic library into its place inside `bundle`.
    pub fn copy_bundle(&self, compiled: &Path, bundle: &Path) -> Result<(), String> {
        let (_, _, _, bundled) = self.platform()?;
        let library = bundle.join(bundled);
        let folder = library.parent().expect("a folder in the bundle");
        fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        fs::copy(compiled, &library).map_err(|e| format!("{}: {e}", library.display()))?;
        Ok(())
    }

    /// Puts the library into a development app after that was signed, so that an edit of `app.rs`
    /// leaves the signed program as it is. The linker signs the library.
    pub fn bundle(&self, bundle: &Path) -> Result<(), String> {
        let compiled = self.compile_bundle()?;
        self.copy_bundle(&compiled, bundle)
    }

    /// The objects for linking `app.rs` statically into a release. The one from Rust hides every
    /// name except its entry.
    pub fn objects(&self) -> Result<[PathBuf; 2], String> {
        self.objects_for(true)
    }

    /// The objects for linking `app.rs` statically into a development or release executable.
    pub fn objects_for(&self, release: bool) -> Result<[PathBuf; 2], String> {
        let archive = self.cargo(release)?;
        let entry = self.work.join("entry.o");
        let mut compile = self.clang()?;
        compile
            .args(["-c", if release { "-Os" } else { "-O1" }])
            .arg(self.entry()?);
        compile.arg("-o").arg(&entry);
        run(compile, "compile the entry of app.rs")?;
        let object = self.work.join("AppCode.o");
        let calls = ["_exact_library_app".to_owned()];
        native_views::library::isolate(&archive, self.target, self.minimum, &calls, &object)?;
        Ok([entry, object])
    }

    fn platform(&self) -> Result<(&'static str, String, &'static str, &'static str), String> {
        let arch = self.target.split('-').next().unwrap_or_default();
        let arch = arch.replace("aarch64", "arm64");
        match self.target {
            t if t.ends_with("-darwin") => Ok((
                "macosx",
                format!("{arch}-apple-macosx{}", self.minimum),
                "MACOSX_DEPLOYMENT_TARGET",
                BUNDLED,
            )),
            t if t.ends_with("-ios-sim") => Ok((
                "iphonesimulator",
                format!("{arch}-apple-ios{}-simulator", self.minimum),
                "IPHONEOS_DEPLOYMENT_TARGET",
                IOS_BUNDLED,
            )),
            t if t.ends_with("-ios") => Ok((
                "iphoneos",
                format!("{arch}-apple-ios{}", self.minimum),
                "IPHONEOS_DEPLOYMENT_TARGET",
                IOS_BUNDLED,
            )),
            other => Err(format!("app.rs does not target {other}")),
        }
    }

    fn clang(&self) -> Result<Command, String> {
        let (sdk, target, _, _) = self.platform()?;
        let mut clang = Command::new("xcrun");
        clang.args(["--sdk", sdk, "clang", "-target", &target]);
        Ok(clang)
    }

    fn cargo(&self, release: bool) -> Result<PathBuf, String> {
        let (_, _, deploy_env, _) = self.platform()?;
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
        let target = self.work.join("cargo");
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
            .env(deploy_env, self.minimum);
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

fn bundle_key(target: &str, minimum: &str, entry: &Path, archive: &Path) -> Result<String, String> {
    let mut hash = Sha256::new();
    for bytes in [
        target.as_bytes(),
        b"\0",
        minimum.as_bytes(),
        b"\0",
        &fs::read(entry).map_err(|e| format!("{}: {e}", entry.display()))?,
        b"\0",
        &fs::read(archive).map_err(|e| format!("{}: {e}", archive.display()))?,
    ] {
        hash.update(bytes);
    }
    Ok(format!("{:x}", hash.finalize()))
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
