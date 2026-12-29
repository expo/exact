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

/// The same from the text of an `app.rs`.
pub fn sources_in(text: &str) -> Result<Vec<String>, String> {
    const EXPORT: &str = "exact_app::export!(";
    let mut starts = text.match_indices(EXPORT).map(|(at, _)| at);
    let names = starts
        .find(|at| {
            let line = text[..*at].rfind('\n').map_or(0, |end| end + 1);
            text[line..*at].trim().is_empty()
        })
        .and_then(|at| {
            let lines = text[at + EXPORT.len()..].lines();
            let code = lines.map(|line| line.split("//").next().unwrap_or_default());
            let code = code.collect::<Vec<_>>().join("\n");
            let (_, names) = code.split_once(");")?.0.rsplit_once(':')?;
            Some(names.to_owned())
        })
        .ok_or("app.rs names its sources in a line that starts with exact_app::export!, such as exact_app::export!(Notes: notes, addNote);")?;
    let mut sources: Vec<String> = Vec::new();
    for name in names
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        if sources.iter().any(|source| source == name) {
            return Err(format!(
                "app.rs names `{name}` twice in exact_app::export!. Name each source once."
            ));
        }
        sources.push(name.to_owned());
    }
    if sources.is_empty() {
        return Err(
            "app.rs exports no source. Name one in exact_app::export!, or remove app.rs.".into(),
        );
    }
    Ok(sources)
}

/// The grants of an app, one on each line. Its library reads them as it opens, so a wrong one is
/// refused before.
pub fn grants(manifest: &serde_json::Value) -> Result<String, String> {
    let lines = manifest["grants"].as_array().into_iter().flatten();
    let lines: Vec<_> = lines.filter_map(|line| line.as_str()).collect();
    for line in lines
        .iter()
        .filter(|line| capability(line).starts_with("net."))
    {
        let words: Vec<_> = line.split_whitespace().collect();
        if words[1..] == [exact_grants::LOCAL_NETWORK, exact_grants::DEVELOPMENT] {
            return Err(format!(
                "app.json: write `{} local-network` without `development`.",
                words[0]
            ));
        }
        exact_grants::GrantSet::parse(line).map_err(|why| format!("app.json: {why}"))?;
    }
    Ok(lines.join("\n"))
}

/// Whether the requests of the code can use plain HTTP to this machine or the local network
/// (LLP 1133.036 D5).
pub fn sends_plain_http(manifest: &serde_json::Value) -> Result<bool, String> {
    let grants = grants(manifest)?;
    let fetch = grants
        .lines()
        .filter(|line| capability(line) == "net.fetch");
    let fetch = fetch.collect::<Vec<_>>().join("\n");
    Ok(exact_grants::GrantSet::parse(&fetch)?.allows_plain_http())
}

/// Writes the C file that names the libraries of this app and its grants, which are fixed when the
/// app is built.
pub fn write_entry(work: &Path, manifest: &serde_json::Value) -> Result<PathBuf, String> {
    let grants = grants(manifest)?;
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
    fs::create_dir_all(work).map_err(|e| format!("{}: {e}", work.display()))?;
    let file = work.join("entry.c");
    write_changed(&file, &text)?;
    Ok(file)
}

fn capability(grant: &str) -> &str {
    grant.split_whitespace().next().unwrap_or_default()
}

/// Whether the code can send a request, so that the host links a sender.
pub fn sends(manifest: &serde_json::Value) -> bool {
    let mut lines = manifest["grants"].as_array().into_iter().flatten();
    lines.any(|line| {
        line.as_str()
            .is_some_and(|line| capability(line) == "net.fetch")
    })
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

pub struct Built {
    pub library: PathBuf,
    /// Every file that it was compiled from.
    pub files: Vec<PathBuf>,
}

impl Package<'_> {
    pub fn build(&self, release: bool) -> Result<Built, String> {
        // Cargo runs in another folder.
        let absolute = |path: &Path| {
            path.canonicalize()
                .map_err(|e| format!("{}: {e}", path.display()))
        };
        fs::create_dir_all(self.work.join("package")).map_err(|e| e.to_string())?;
        let (app, work) = (absolute(self.app)?, absolute(self.work)?);
        let package = work.join("package");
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
            path(&app.join(FILE))?,
            self.crate_type.as_str(),
            path(&self.root.join("app-library/sdk"))?,
        );
        let file = package.join("Cargo.toml");
        write_changed(&file, &manifest)?;
        let mut cargo = Command::new("cargo");
        // The checkout names the compiler.
        cargo
            .current_dir(self.root)
            .args(["build", "--offline", "--quiet", "--target", self.target])
            .args(release.then_some("--release"))
            .arg("--manifest-path")
            .arg(&file)
            .arg("--target-dir")
            .arg(work.join("cargo"))
            // Cargo then takes no flag or wrapper from the author's own configuration, such as one
            // that ends the app at a panic.
            .env("CARGO_ENCODED_RUSTFLAGS", "")
            .env("RUSTC_WRAPPER", "")
            .env("RUSTC_WORKSPACE_WRAPPER", "");
        for &(key, value) in self.env {
            cargo.env(key, value);
        }
        run(cargo, "compile app.rs")?;
        self.built(release)
    }

    /// What the last build made.
    pub fn built(&self, release: bool) -> Result<Built, String> {
        let library = self
            .work
            .join("cargo")
            .join(self.target)
            .join(if release { "release" } else { "debug" })
            .join(self.crate_type.artifact(self.target));
        let record = library.with_extension("d");
        let text = fs::read_to_string(&record).map_err(|e| format!("{}: {e}", record.display()))?;
        let files = depends(&text);
        Ok(Built { library, files })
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

pub fn write_changed(file: &Path, text: &str) -> Result<(), String> {
    if fs::read(file).ok().as_deref() == Some(text.as_bytes()) {
        return Ok(());
    }
    fs::write(file, text).map_err(|e| format!("{}: {e}", file.display()))
}

pub fn run(mut command: Command, what: &str) -> Result<(), String> {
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
    fn the_export_line_names_the_sources_of_app_rs() {
        assert_eq!(sources_in(APP).unwrap(), ["notes", "addNote"]);
        let wrapped = APP.replace("notes, addNote", "\n    notes,\n    addNote,\n");
        assert_eq!(sources_in(&wrapped).unwrap(), ["notes", "addNote"]);
        let noted = APP.replace(
            "notes, addNote",
            "\n    notes, // first, of two\n    addNote,\n",
        );
        assert_eq!(sources_in(&noted).unwrap(), ["notes", "addNote"]);
        let indented = APP.replace("\nexact_app::export!", "\n    exact_app::export!");
        assert_eq!(sources_in(&indented).unwrap(), ["notes", "addNote"]);
        let first = "exact_app::export!(crate::Notes: notes);";
        assert_eq!(sources_in(first).unwrap(), ["notes"]);
        let twice = sources_in(&APP.replace("addNote", "notes")).unwrap_err();
        assert!(twice.contains("`notes` twice"), "{twice}");
        let commented = APP.replace("\nexact_app::export!", "\n// exact_app::export!");
        let refusal = sources_in(&commented).unwrap_err();
        assert!(refusal.contains("exact_app::export!(Notes: notes, addNote);"));
        let empty = tempfile::tempdir().unwrap();
        assert!(sources(empty.path()).unwrap().is_empty());
    }

    #[test]
    fn a_grant_tells_whether_the_code_sends_and_whether_in_plain_text() {
        let app = |grant: &str| serde_json::json!({"grants": ["fs.read app:/data", grant]});
        for (grant, sends_any, plain) in [
            ("net.fetch http://127.0.0.1:4799", true, true),
            ("  net.fetch\tlocal-network", true, true),
            ("net.fetch https://notes.example", true, false),
            ("net.fetch http://notes.example", true, false),
            ("net.websocket local-network", false, false),
        ] {
            assert_eq!(sends(&app(grant)), sends_any, "{grant}");
            assert_eq!(sends_plain_http(&app(grant)), Ok(plain), "{grant}");
        }
        for wrong in ["net.fetch local-network development", "net.fetch nowhere"] {
            assert!(grants(&app(wrong)).unwrap_err().starts_with("app.json: "));
        }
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
        assert!(fs::read(&wasm.library).unwrap().starts_with(b"\0asm"));
        let app_rs = app.path().canonicalize().unwrap().join(FILE);
        let files = wasm.files.iter().map(|file| file.canonicalize().unwrap());
        assert!(files.into_iter().any(|file| file == app_rs));

        fs::write(app.path().join(FILE), APP.replace("Value::Unit", "missing")).unwrap();
        let error = pkg.build(false).err().unwrap();
        assert!(
            error.starts_with("compile app.rs:\nerror[E0425]"),
            "{error}"
        );
        assert!(error.contains("app.rs:14:"), "{error}");
    }
}
