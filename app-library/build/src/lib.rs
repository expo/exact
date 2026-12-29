//! Shared package builder for compiled app code (`app.rs`, `app.c`, `app.swift`, `app.kt`) beside
//! `app.contract` (LLP 1279 D2, D5, D6).
mod c;
mod kotlin;
mod swift;
#[cfg(test)]
mod tests;

pub use c::find_wasm_clang;
pub use kotlin::{
    check_kotlin_tools, check_kotlin_wasm_tools, kotlin_entry_class, KotlinDevCompiler,
};

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

pub const FILE: &str = "app.rs";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    Macos,
    Ios,
    Android,
    Web,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Rust,
    C,
    Swift,
    Kotlin,
}

impl Language {
    pub const ALL: [Self; 4] = [Self::Rust, Self::C, Self::Swift, Self::Kotlin];

    pub const fn file_name(self) -> &'static str {
        match self {
            Self::Rust => "app.rs",
            Self::C => "app.c",
            Self::Swift => "app.swift",
            Self::Kotlin => "app.kt",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::C => "C",
            Self::Swift => "Swift",
            Self::Kotlin => "Kotlin",
        }
    }

    /// Refuses a language on a host that does not support it with one actionable sentence.
    pub fn check_host(self, host: Host) -> Result<(), String> {
        match (self, host) {
            (Self::Kotlin, Host::Macos) => Err(
                "macOS cannot build app.kt yet; remove app.kt or use app.swift, app.rs, app.c or app.ts on macOS."
                    .into(),
            ),
            (Self::Kotlin, Host::Ios) => Err(
                "iOS cannot build app.kt yet; remove app.kt or use app.swift, app.rs, app.c or app.ts on iOS."
                    .into(),
            ),
            (Self::Swift, Host::Android) => Err(
                "Android cannot build app.swift yet; remove app.swift or use app.kt, app.rs, app.c or app.ts on Android."
                    .into(),
            ),
            (Self::Swift, Host::Web) => Err(
                "The web cannot build app.swift yet; remove app.swift or use app.kt, app.rs, app.c or app.ts on the web."
                    .into(),
            ),
            _ => Ok(()),
        }
    }

    /// The exported source names declared in the text of this language's app file.
    pub fn sources_in(self, text: &str) -> Result<Vec<String>, String> {
        match self {
            Self::Rust => rust_sources_in(text),
            Self::C => c_sources_in(text),
            Self::Swift => swift_sources_in(text),
            Self::Kotlin => kotlin_sources_in(text),
        }
    }
}

/// Finds the single compiled app code file in `app`, refusing two or more beside each other.
pub fn detect(app: &Path) -> Result<Option<(Language, PathBuf)>, String> {
    let mut found = Vec::new();
    for lang in Language::ALL {
        let path = app.join(lang.file_name());
        if path.is_file() {
            found.push((lang, path));
        }
    }
    match found.len() {
        0 => Ok(None),
        1 => Ok(found.into_iter().next()),
        2 => Err(format!(
            "An app can have only one compiled code file, not both {} and {}; keep one and remove the other.",
            found[0].0.file_name(),
            found[1].0.file_name()
        )),
        _ => {
            let names: Vec<_> = found.iter().map(|(lang, _)| lang.file_name()).collect();
            Err(format!(
                "An app can have only one compiled code file, found {}; keep one and remove the others.",
                names.join(", ")
            ))
        }
    }
}

/// Finds the single compiled app code file in `app` and checks that `host` supports it.
pub fn detect_for(app: &Path, host: Host) -> Result<Option<(Language, PathBuf)>, String> {
    let Some((lang, path)) = detect(app)? else {
        return Ok(None);
    };
    lang.check_host(host)?;
    Ok(Some((lang, path)))
}

/// Any compiled code file present beside `app.contract`. When two exist, callers still enter
/// validation through [`detect`] or [`sources`] and report the refusal.
pub fn file(app: &Path) -> Option<PathBuf> {
    Language::ALL
        .into_iter()
        .map(|lang| app.join(lang.file_name()))
        .find(|path| path.is_file())
}

/// The sources that the app's compiled file names. The others are `app.ts`'s.
pub fn sources(app: &Path) -> Result<Vec<String>, String> {
    let Some((lang, file)) = detect(app)? else {
        return Ok(Vec::new());
    };
    let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    lang.sources_in(&text)
}

/// The sources named in an `app.rs`.
pub fn sources_in(text: &str) -> Result<Vec<String>, String> {
    rust_sources_in(text)
}

fn rust_sources_in(text: &str) -> Result<Vec<String>, String> {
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

fn c_sources_in(text: &str) -> Result<Vec<String>, String> {
    const EXAMPLE: &str = "app.c names its sources in a line that starts with EXACT_EXPORT(, such as EXACT_EXPORT(app_open, app_turn, app_release, app_close, \"notes\", \"addNote\");";
    let body = extract_call_args(text, "EXACT_EXPORT(", |_| true).ok_or(EXAMPLE)?;
    let args = split_args(&body)?;
    if args.len() < 4 || args[..4].iter().any(|arg| !is_ident(arg)) {
        return Err(EXAMPLE.into());
    }
    parse_quoted_sources(Language::C, "EXACT_EXPORT", &args[4..])
}

fn swift_sources_in(text: &str) -> Result<Vec<String>, String> {
    const EXAMPLE: &str = "app.swift names its sources in a line `let exactApp = exactExport(Notes.self, \"notes\", \"addNote\")`.";
    let body = extract_call_args(text, "exactExport(", |prefix| {
        let prefix = prefix.trim();
        prefix
            .strip_prefix("let")
            .and_then(|rest| rest.trim_start().strip_prefix("exactApp"))
            .and_then(|rest| rest.trim().strip_suffix('='))
            .is_some_and(|rest| rest.trim().is_empty())
    })
    .ok_or(EXAMPLE)?;
    let args = split_args(&body)?;
    if args.is_empty() || args[0].is_empty() {
        return Err(EXAMPLE.into());
    }
    parse_quoted_sources(Language::Swift, "exactExport", &args[1..])
}

fn kotlin_sources_in(text: &str) -> Result<Vec<String>, String> {
    const EXAMPLE: &str = "app.kt names its sources in a line `val exactApp = exactExport(::Notes, \"notes\", \"addNote\")`.";
    let body = extract_call_args(text, "exactExport(", |prefix| {
        let prefix = prefix.trim();
        prefix
            .strip_prefix("val")
            .and_then(|rest| rest.trim_start().strip_prefix("exactApp"))
            .and_then(|rest| rest.trim().strip_suffix('='))
            .is_some_and(|rest| rest.trim().is_empty())
    })
    .ok_or(EXAMPLE)?;
    let args = split_args(&body)?;
    if args.is_empty() || args[0].is_empty() {
        return Err(EXAMPLE.into());
    }
    parse_quoted_sources(Language::Kotlin, "exactExport", &args[1..])
}

/// Strips `//` and `/* ... */` comments outside string literals, preserving newlines so line-start
/// matching stays accurate.
fn strip_comments(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut in_string = false;
    let mut in_char = false;
    while i < bytes.len() {
        if in_string {
            let ch = text[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            if ch == '\\' && i < bytes.len() {
                let esc = text[i..].chars().next().unwrap();
                out.push(esc);
                i += esc.len_utf8();
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if in_char {
            let ch = text[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            if ch == '\\' && i < bytes.len() {
                let esc = text[i..].chars().next().unwrap();
                out.push(esc);
                i += esc.len_utf8();
            } else if ch == '\'' {
                in_char = false;
            }
            continue;
        }
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    out.push('\n');
                }
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            out.push(' ');
            continue;
        }
        let ch = text[i..].chars().next().unwrap();
        if ch == '"' {
            in_string = true;
        } else if ch == '\'' {
            in_char = true;
        }
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Extracts the text inside `open_token ... )` on a line whose prefix before `open_token`
/// satisfies `allow_prefix`.
fn extract_call_args(
    text: &str,
    open_token: &str,
    allow_prefix: impl Fn(&str) -> bool,
) -> Option<String> {
    let clean = strip_comments(text);
    for (at, _) in clean.match_indices(open_token) {
        let line_start = clean[..at].rfind('\n').map_or(0, |end| end + 1);
        let prefix = &clean[line_start..at];
        if open_token == "EXACT_EXPORT(" && !prefix.trim().is_empty() {
            continue;
        }
        if !allow_prefix(prefix) {
            continue;
        }
        let rest = &clean[at + open_token.len()..];
        let mut depth = 1usize;
        let mut in_str = false;
        let mut esc = false;
        for (idx, ch) in rest.char_indices() {
            if in_str {
                if esc {
                    esc = false;
                } else if ch == '\\' {
                    esc = true;
                } else if ch == '"' {
                    in_str = false;
                }
                continue;
            }
            match ch {
                '"' => in_str = true,
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(rest[..idx].to_owned());
                    }
                }
                _ => {}
            }
        }
    }
    None
}

fn split_args(body: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    let mut in_str = false;
    let mut esc = false;
    for ch in body.chars() {
        if in_str {
            current.push(ch);
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_str = true;
                current.push(ch);
            }
            '(' | '[' | '{' => {
                depth += 1;
                current.push(ch);
            }
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                current.push(ch);
            }
            ',' if depth == 0 => {
                args.push(current.trim().to_owned());
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    let tail = current.trim();
    if !tail.is_empty() {
        args.push(tail.to_owned());
    }
    Ok(args)
}

fn is_ident(arg: &str) -> bool {
    let mut chars = arg.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn parse_quoted_sources(lang: Language, form: &str, raw: &[String]) -> Result<Vec<String>, String> {
    let file = lang.file_name();
    let mut sources = Vec::new();
    for item in raw {
        if item.is_empty() {
            continue;
        }
        let Some(inner) = item.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
            return Err(format!(
                "{file} must name each source in {form} as a plain quoted string, not `{item}`."
            ));
        };
        if inner.is_empty() || inner.contains(['\\', '"']) {
            return Err(format!(
                "{file} has an invalid source name {item} in {form}."
            ));
        }
        if sources.iter().any(|existing| existing == inner) {
            return Err(format!(
                "{file} names `{inner}` twice in {form}. Name each source once."
            ));
        }
        sources.push(inner.to_owned());
    }
    if sources.is_empty() {
        return Err(format!(
            "{file} exports no source. Name one in {form}, or remove {file}."
        ));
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
    /// Exact checkout (or installed toolchain root) containing `app-library/`.
    pub root: &'a Path,
    /// Keeps compiler outputs for the next build.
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
        let Some((lang, source)) = detect(self.app)? else {
            return Err(format!(
                "no compiled app code file in {}",
                self.app.display()
            ));
        };
        match lang {
            Language::Rust => self.build_rust(release),
            Language::C => self.build_c(release, &source),
            Language::Swift => self.build_swift(release, &source),
            Language::Kotlin => self.build_kotlin(release, &source),
        }
    }

    fn build_rust(&self, release: bool) -> Result<Built, String> {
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
        self.built_in("cargo", release)
    }

    pub(crate) fn env_value(&self, key: &str) -> Option<&str> {
        self.env
            .iter()
            .rev()
            .find_map(|&(k, v)| (k == key).then_some(v))
    }

    /// What the last build made.
    pub fn built(&self, release: bool) -> Result<Built, String> {
        if let Ok(Some((lang, _))) = detect(self.app) {
            let dir = match lang {
                Language::Rust => "cargo",
                Language::C => "c",
                Language::Swift => "swift",
                Language::Kotlin => "kotlin",
            };
            return self.built_in(dir, release);
        }
        for dir in ["cargo", "c", "swift", "kotlin"] {
            if let Ok(built) = self.built_in(dir, release) {
                return Ok(built);
            }
        }
        self.built_in("cargo", release)
    }

    pub(crate) fn built_in(&self, dir: &str, release: bool) -> Result<Built, String> {
        let library = self
            .work
            .join(dir)
            .join(self.target)
            .join(if release { "release" } else { "debug" })
            .join(self.crate_type.artifact(self.target));
        let record = library.with_extension("d");
        let text = fs::read_to_string(&record).map_err(|e| format!("{}: {e}", record.display()))?;
        let files = depends(&text);
        Ok(Built { library, files })
    }
}

/// The files in a Makefile dependency record (Cargo `.d`, clang `-MMD`, or swiftc `-emit-dependencies`),
/// with `\ ` for a space and `\` line continuations.
pub(crate) fn depends(record: &str) -> Vec<PathBuf> {
    let joined = record.replace("\\\r\n", " ").replace("\\\n", " ");
    let files = joined.split_once(": ").map_or("", |(_, files)| files);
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
