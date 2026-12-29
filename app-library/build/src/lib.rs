//! Shared Cargo package builder for `app.rs` beside `app.contract` (LLP 1279 D2, D5).
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

pub const FILE: &str = "app.rs";

/// The file of the app's compiled code, if it has one.
pub fn file(app: &Path) -> Option<PathBuf> {
    let file = app.join(FILE);
    file.is_file().then_some(file)
}

/// The sources that `exact_app::export!` in `app.rs` names. The others are `app.ts`'s.
pub fn sources(app: &Path) -> Result<Vec<String>, String> {
    let Some(file) = file(app) else {
        return Ok(Vec::new());
    };
    let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    sources_in(&text)
}

/// Parse the source names from an `app.rs` text.
pub fn sources_in(text: &str) -> Result<Vec<String>, String> {
    let rest = text.strip_prefix("exact_app::export!(").or_else(|| {
        text.split_once("\nexact_app::export!(")
            .map(|(_, rest)| rest)
    });
    let names = rest
        .and_then(|rest| rest.split_once(':')?.1.split_once(");"))
        .ok_or("app.rs names its sources in one line that starts with exact_app::export!, such as exact_app::export!(Notes: notes, addNote);")?;
    let names = names.0.split(',').map(str::trim);
    Ok(names.filter(|n| !n.is_empty()).map(str::to_owned).collect())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrateType {
    StaticLib,
    Cdylib,
}

impl CrateType {
    fn as_str(self) -> &'static str {
        match self {
            Self::StaticLib => "staticlib",
            Self::Cdylib => "cdylib",
        }
    }

    fn artifact(self, target: &str) -> &'static str {
        match self {
            Self::StaticLib => "libexact_app_code.a",
            Self::Cdylib if target.starts_with("wasm32") => "exact_app_code.wasm",
            Self::Cdylib if target.contains("apple") => "libexact_app_code.dylib",
            Self::Cdylib if target.contains("windows") => "exact_app_code.dll",
            Self::Cdylib => "libexact_app_code.so",
        }
    }
}

pub struct Package<'a> {
    pub app: &'a Path,
    /// Exact checkout (or installed toolchain root) containing `app-library/sdk`.
    pub root: &'a Path,
    /// Keeps what Cargo wrote for the next build.
    pub work: &'a Path,
    pub target: &'a str,
    pub crate_type: CrateType,
    pub env: &'a [(&'a str, &'a str)],
}

impl Package<'_> {
    pub fn build(&self, release: bool) -> Result<PathBuf, String> {
        let package = self.work.join("package");
        fs::create_dir_all(&package).map_err(|e| e.to_string())?;
        let path = |path: &Path| toml::Value::try_from(path).map_err(|e| e.to_string());
        let release_profile = if self.target.starts_with("wasm32") {
            "opt-level = \"z\"\nlto = true\ncodegen-units = 1\npanic = \"abort\"\nstrip = true"
        } else {
            "opt-level = 3\nlto = true\ncodegen-units = 1"
        };
        let manifest = format!(
            "[package]\nname = \"exact-app-code\"\nversion = \"0.0.0\"\nedition = \"2021\"\npublish = false\n\n\
             [lib]\npath = {}\ncrate-type = [\"{}\"]\n\n\
             [dependencies]\nexact-app = {{ path = {} }}\n\n\
             [profile.dev]\ndebug = \"line-tables-only\"\n\n\
             [profile.release]\n{release_profile}\n\n[workspace]\n",
            path(&self.app.join(FILE))?,
            self.crate_type.as_str(),
            path(&self.root.join("app-library/sdk"))?,
        );
        let file = package.join("Cargo.toml");
        write_changed(&file, &manifest)?;
        let target = self.work.join("cargo");
        let mut cargo = Command::new("cargo");
        // The checkout names the compiler.
        cargo
            .current_dir(self.root)
            .args(["build", "--offline", "--quiet", "--target", self.target])
            .args(release.then_some("--release"))
            .arg("--manifest-path")
            .arg(&file)
            .arg("--target-dir")
            .arg(&target);
        for &(key, value) in self.env {
            cargo.env(key, value);
        }
        run(cargo, "compile app.rs")?;
        let profile = if release { "release" } else { "debug" };
        Ok(target
            .join(self.target)
            .join(profile)
            .join(self.crate_type.artifact(self.target)))
    }
}

pub fn write_changed(file: &Path, text: &str) -> Result<(), String> {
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
mod tests {
    use super::*;

    const APP: &str = r#"use exact_app::{Answering, App, Table, Value};
use std::rc::Rc;

struct Notes;

exact_app::export!(Notes: notes, addNote);

impl App for Notes {
    fn open(_: bool) -> Self {
        Notes
    }

    fn call(self: Rc<Self>, _: &str, _: Vec<Value>, _: Vec<Table>) -> Answering {
        Box::pin(async { Ok(Value::Unit) })
    }
}
"#;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .canonicalize()
            .unwrap()
    }

    #[test]
    fn sources_parses_export_line_and_rejects_comments() {
        assert_eq!(sources_in(APP).unwrap(), ["notes", "addNote"]);
        assert_eq!(
            sources_in("exact_app::export!(Notes: notes);").unwrap(),
            ["notes"]
        );
        let wrapped = APP.replace("notes, addNote", "\n    notes,\n    addNote,\n");
        assert_eq!(sources_in(&wrapped).unwrap(), ["notes", "addNote"]);
        let commented = APP.replace("\nexact_app::export!", "\n// exact_app::export!");
        let refusal = sources_in(&commented).unwrap_err();
        assert!(refusal.contains("exact_app::export!(Notes: notes, addNote);"));
        let empty = tempfile::tempdir().unwrap();
        assert!(sources(empty.path()).unwrap().is_empty());
    }

    #[test]
    fn compiles_app_rs_to_wasm32_cdylib_and_reports_errors() {
        let app = tempfile::tempdir().unwrap();
        fs::write(app.path().join(FILE), APP).unwrap();
        let work = tempfile::tempdir().unwrap();
        let root = root();
        let pkg = Package {
            app: app.path(),
            root: &root,
            work: work.path(),
            target: "wasm32-unknown-unknown",
            crate_type: CrateType::Cdylib,
            env: &[],
        };
        let wasm = pkg.build(false).unwrap();
        let bytes = fs::read(&wasm).unwrap();
        assert!(bytes.starts_with(b"\0asm"), "expected wasm header");

        fs::write(app.path().join(FILE), APP.replace("Value::Unit", "missing")).unwrap();
        let error = pkg.build(false).unwrap_err();
        assert!(
            error.starts_with("compile app.rs:\nerror[E0425]"),
            "{error}"
        );
        assert!(error.contains("app.rs:14:"), "{error}");
    }
}
