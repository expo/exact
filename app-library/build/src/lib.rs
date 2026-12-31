//! Shared package builder for compiled app code (`app.rs`, `app.c`, `app.swift`, `app.kt`) beside
//! `app.contract` (LLP 1279 D2, D5, D6).
mod c;
pub mod capabilities;
mod cargo_toml;
pub mod codegen;
pub mod desktop;
pub mod direct;
mod host_test;
mod kotlin;
pub mod rust_naming;
mod services;
mod swift;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod typed_tests;

pub use c::c_headers;
pub use capabilities::Host;
pub use codegen::{ContractPlans, StringEnumDecl, TaggedEnumDecl, TaggedVariantDecl};
pub use desktop::{
    DesktopAppCode, EXPORT as DESKTOP_EXPORT, build_shared, check_desktop, library_file, uses_any,
};
pub use host_test::{BuiltHostLibrary, build_host_library};
pub use kotlin::{KotlinDevCompiler, check_kotlin_tools, check_kotlin_wasm_tools};
pub use services::{ServicesNeed, check_service_grants, services_need};

use oxc_allocator::Allocator;
use oxc_parser::Parser as OxcParser;
use oxc_span::SourceType;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::UNIX_EPOCH,
};

pub const FILE: &str = "app.rs";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Rust,
    C,
    Swift,
    Kotlin,
}

struct ExportForm {
    prefix: &'static str,
    form: &'static str,
    example: &'static str,
    after_colon: bool,
    skip_leading: usize,
    quoted: bool,
}

impl Language {
    pub const ALL: [Self; 4] = [Self::Rust, Self::C, Self::Swift, Self::Kotlin];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::C => "c",
            Self::Swift => "swift",
            Self::Kotlin => "kotlin",
        }
    }

    pub const fn file_name(self) -> &'static str {
        match self {
            Self::Rust => "app.rs",
            Self::C => "app.c",
            Self::Swift => "app.swift",
            Self::Kotlin => "app.kt",
        }
    }

    const fn export_form(self) -> ExportForm {
        match self {
            Self::Rust => ExportForm {
                prefix: "exact_app::export!(",
                form: "exact_app::export!",
                example: "app.rs names its sources in a line that starts with exact_app::export!, such as exact_app::export!(Notes: notes, addNote);",
                after_colon: true,
                skip_leading: 0,
                quoted: false,
            },
            Self::C => ExportForm {
                prefix: "EXACT_EXPORT(",
                form: "EXACT_EXPORT",
                example: "app.c names its sources in a line that starts with EXACT_EXPORT(, such as EXACT_EXPORT(app_open, app_turn, app_release, app_close, \"notes\", \"addNote\");",
                after_colon: false,
                skip_leading: 4,
                quoted: true,
            },
            Self::Swift => ExportForm {
                prefix: "let exactApp = exactExport(",
                form: "exactExport",
                example: "app.swift names its sources in a line `let exactApp = exactExport(Notes.self, \"notes\", \"addNote\")`.",
                after_colon: false,
                skip_leading: 1,
                quoted: true,
            },
            Self::Kotlin => ExportForm {
                prefix: "val exactApp = exactExport(",
                form: "exactExport",
                example: "app.kt names its sources in a line `val exactApp = exactExport(::Notes, \"notes\", \"addNote\")`.",
                after_colon: false,
                skip_leading: 1,
                quoted: true,
            },
        }
    }

    /// Refuses a language on a host that does not support it with the sentence from
    /// `app-library/tables/capabilities.toml` (P15).
    pub fn check_host(self, host: Host) -> Result<(), String> {
        capabilities::check_capability("resource", self.id(), host)
    }

    /// The exported source names declared in the text of this language's app file. The export
    /// line must start in column 0 and appear exactly once.
    pub fn sources_in(self, text: &str) -> Result<Vec<String>, String> {
        if self == Self::Rust {
            return Ok(direct::parse_export_header(text)?.sources);
        }
        let form = self.export_form();
        let file = self.file_name();
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        if self == Self::Kotlin && text.lines().any(|line| line.starts_with("package ")) {
            return Err("app.kt cannot declare a package; remove the `package` line.".into());
        }

        let mut start = None;
        let mut offset = 0;
        for line in text.split_inclusive('\n') {
            if line.starts_with(form.prefix) {
                if start.is_some() {
                    return Err(format!(
                        "{file} has more than one {} line starting in column 1; keep only one (indent or remove any other, including in comments).",
                        form.form
                    ));
                }
                start = Some(offset + form.prefix.len());
            }
            offset += line.len();
        }
        let Some(body_start) = start else {
            return Err(form.example.into());
        };
        let Some(mut items) = scan_call_items(&text[body_start..], form.after_colon) else {
            return Err(form.example.into());
        };
        if items.len() == 1 && items[0].is_empty() {
            items.clear();
        } else if items.len() > 1 && items.last().is_some_and(String::is_empty) {
            items.pop();
        }
        if items.iter().any(String::is_empty) {
            return Err(format!(
                "{file} has an empty slot in {}. Remove the extra comma.",
                form.form
            ));
        }

        if !form.after_colon {
            if items.len() < form.skip_leading
                || (self == Language::C && items[..4].iter().any(|arg| !is_ident(arg)))
            {
                return Err(form.example.into());
            }
            items.drain(..form.skip_leading);
        }

        if items.is_empty() {
            return Err(format!(
                "{file} exports no source. Name one in {}, or remove {file}.",
                form.form
            ));
        }

        let mut sources: Vec<String> = Vec::with_capacity(items.len());
        for item in &items {
            let name = if form.quoted {
                let Some(inner) = item.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
                    return Err(format!(
                        "{file} must name each source in {} as a plain quoted string, not `{item}`.",
                        form.form
                    ));
                };
                if inner.is_empty() || inner.contains(['\\', '"']) {
                    return Err(format!(
                        "{file} has an invalid source name {item} in {}.",
                        form.form
                    ));
                }
                inner
            } else {
                if !is_ident(item) {
                    return Err(format!(
                        "{file} has an invalid source name `{item}` in {}.",
                        form.form
                    ));
                }
                item.as_str()
            };
            if sources.iter().any(|existing| existing == name) {
                return Err(format!(
                    "{file} names `{name}` twice in {}. Name each source once.",
                    form.form
                ));
            }
            sources.push(name.to_owned());
        }
        Ok(sources)
    }
}

/// Scans one export call up to its closing `)`, stripping `//` and `/* ... */` comments and
/// splitting top-level comma-separated items. When `after_colon` is set (Rust `export!(T: a, b)`),
/// returns items after the last top-level `:`.
fn scan_call_items(rest: &str, after_colon: bool) -> Option<Vec<String>> {
    let bytes = rest.as_bytes();
    let (mut items, mut cur, mut i, mut depth, mut in_str) =
        (Vec::new(), String::new(), 0, 1usize, false);
    let mut saw_colon = !after_colon;
    while i < bytes.len() {
        if !in_str && bytes[i] == b'/' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'/' {
                i = rest[i + 2..].find('\n').map_or(bytes.len(), |n| i + 2 + n);
                continue;
            }
            if bytes[i + 1] == b'*' {
                i = i + 2 + rest[i + 2..].find("*/")? + 2;
                cur.push(' ');
                continue;
            }
        }
        let ch = rest[i..].chars().next()?;
        i += ch.len_utf8();
        if in_str {
            cur.push(ch);
            if ch == '\\' && i < bytes.len() {
                let esc = rest[i..].chars().next()?;
                cur.push(esc);
                i += esc.len_utf8();
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth -= 1;
                if depth == 0 {
                    if ch != ')' || !saw_colon {
                        return None;
                    }
                    items.push(cur.trim().to_owned());
                    return Some(items);
                }
            }
            ':' if after_colon && depth == 1 && bytes.get(i) != Some(&b':') => {
                if cur.ends_with(':') {
                    cur.push(':');
                    continue;
                }
                items.clear();
                cur.clear();
                saw_colon = true;
                continue;
            }
            ',' if depth == 1 && saw_colon => {
                items.push(cur.trim().to_owned());
                cur.clear();
                continue;
            }
            _ => {}
        }
        cur.push(ch);
    }
    None
}

pub(crate) fn is_ident(arg: &str) -> bool {
    let mut chars = arg.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Finds the single compiled app code file in `app`, refusing two or more beside each other.
pub fn detect(app: &Path) -> Result<Option<(Language, PathBuf)>, String> {
    let found: Vec<_> = Language::ALL
        .into_iter()
        .map(|lang| (lang, app.join(lang.file_name())))
        .filter(|(_, path)| path.is_file())
        .collect();
    if found.len() <= 1 {
        return Ok(found.into_iter().next());
    }
    let names: Vec<_> = found.iter().map(|(lang, _)| lang.file_name()).collect();
    Err(if names.len() == 2 {
        format!(
            "An app can have only one compiled code file, not both {} and {}; keep one and remove the other.",
            names[0], names[1]
        )
    } else {
        format!(
            "An app can have only one compiled code file, found {}; keep one and remove the others.",
            names.join(", ")
        )
    })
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

/// The sources that an `app.rs` text names.
pub fn sources_in(text: &str) -> Result<Vec<String>, String> {
    Language::Rust.sources_in(text)
}

/// Value export names declared by `app.ts`, following relative `export * from '...'` re-exports
/// inside `app`.
pub fn ts_exported_names_in(app: &Path) -> Result<BTreeSet<String>, String> {
    let mut visited = BTreeSet::new();
    let mut exports = BTreeSet::new();
    collect_ts_exports(app, &app.join("app.ts"), &mut visited, &mut exports)?;
    Ok(exports)
}

/// Whether `app.ts` (or a relative local module it imports) imports `"exact:app"` or
/// `"exact:table"`. Syntax errors return `Ok(false)` so the TypeScript build reports them.
pub fn ts_imports_direct(app: &Path) -> Result<bool, String> {
    let entry = app.join("app.ts");
    if !entry.is_file() {
        return Ok(false);
    }
    let mut visited = BTreeSet::new();
    collect_ts_direct_imports(app, &entry, &mut visited)
}

/// Whether `app` has an `app.rs` exporting direct functions imported by `app.ts`.
pub fn uses_direct(app: &Path) -> bool {
    matches!(detect(app), Ok(Some((Language::Rust, _))))
        && ts_imports_direct(app).unwrap_or(false)
        && direct::inspect(app).is_ok_and(|surface| !surface.functions.is_empty())
}

pub(crate) fn refuse_non_rust_direct(lang: Language) -> String {
    capabilities::check_capability("direct", lang.id(), Host::Hostless)
        .expect_err("non-Rust direct capability is refused in capabilities.toml")
}

fn collect_ts_direct_imports(
    root: &Path,
    file: &Path,
    visited: &mut BTreeSet<PathBuf>,
) -> Result<bool, String> {
    let key = file.canonicalize().unwrap_or_else(|_| file.to_path_buf());
    if !visited.insert(key) {
        return Ok(false);
    }
    let source = fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let allocator = Allocator::default();
    let st = SourceType::from_path(file).unwrap_or_else(|_| SourceType::ts());
    let parsed = OxcParser::new(&allocator, &source, st).parse();
    if !parsed.diagnostics.is_empty() {
        return Ok(false);
    }
    let Some(dir) = file.parent() else {
        return Ok(false);
    };
    let root_canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    for spec in parsed.module_record.requested_modules.keys() {
        let spec = spec.as_str();
        if matches!(spec, "exact:app" | "exact:table") {
            return Ok(true);
        }
        if !(spec.starts_with("./") || spec.starts_with("../")) {
            continue;
        }
        if let Some(target) = resolve_local_ts(dir, spec) {
            let canon = target.canonicalize().unwrap_or_else(|_| target.clone());
            if canon.starts_with(&root_canon) && collect_ts_direct_imports(root, &target, visited)?
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn collect_ts_exports(
    root: &Path,
    file: &Path,
    visited: &mut BTreeSet<PathBuf>,
    exports: &mut BTreeSet<String>,
) -> Result<(), String> {
    let key = file.canonicalize().unwrap_or_else(|_| file.to_path_buf());
    if !visited.insert(key) {
        return Ok(());
    }
    let source = fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let allocator = Allocator::default();
    let st = SourceType::from_path(file).unwrap_or_else(|_| SourceType::ts());
    let parsed = OxcParser::new(&allocator, &source, st).parse();
    if let Some(error) = parsed.diagnostics.first() {
        return Err(format!("{} failed to parse: {error}", file.display()));
    }
    for entry in parsed
        .module_record
        .local_export_entries
        .iter()
        .chain(&parsed.module_record.indirect_export_entries)
    {
        if !entry.is_type {
            if let Some(span) = entry.export_name.span() {
                exports.insert(
                    span.source_text(&source)
                        .trim_matches(['"', '\''])
                        .to_owned(),
                );
            }
        }
    }
    let Some(dir) = file.parent() else {
        return Ok(());
    };
    let root_canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    for star in &parsed.module_record.star_export_entries {
        let Some(req) = &star.module_request else {
            continue;
        };
        let spec = req.name.as_str();
        if !(spec.starts_with("./") || spec.starts_with("../")) {
            continue;
        }
        if let Some(target) = resolve_local_ts(dir, spec) {
            let canon = target.canonicalize().unwrap_or_else(|_| target.clone());
            if canon.starts_with(&root_canon) {
                collect_ts_exports(root, &target, visited, exports)?;
            }
        }
    }
    Ok(())
}

fn resolve_local_ts(dir: &Path, spec: &str) -> Option<PathBuf> {
    let base = dir.join(spec);
    if base.is_file() {
        return Some(base);
    }
    for ext in ["ts", "tsx", "mts", "js", "mjs"] {
        let p = base.with_extension(ext);
        if p.is_file() {
            return Some(p);
        }
    }
    for idx in [
        "index.ts",
        "index.tsx",
        "index.mts",
        "index.js",
        "index.mjs",
    ] {
        let p = base.join(idx);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Shared source-ownership check for all hosts: refuses sibling `.swift`/`.kt` files, refuses
/// `exact:app` / `exact:table` imports beside non-Rust app code, and refuses any source in
/// `plan_sources` that both `app.<lang>` and `app.ts` export. Extra sources exported by
/// `app.<lang>` for another host, preview, or widget are allowed.
pub fn check_sources(
    app: &Path,
    lang: Language,
    plan_sources: &[String],
) -> Result<Vec<String>, String> {
    let file = lang.file_name();
    if matches!(lang, Language::Swift | Language::Kotlin) {
        let ext = if lang == Language::Swift {
            "swift"
        } else {
            "kt"
        };
        if let Ok(entries) = fs::read_dir(app) {
            let mut extras: Vec<String> = entries
                .flatten()
                .filter(|entry| entry.path().is_file())
                .filter_map(|entry| {
                    let name = entry.file_name().to_str()?.to_owned();
                    (name != file
                        && Path::new(&name).extension().and_then(|s| s.to_str()) == Some(ext))
                    .then_some(name)
                })
                .collect();
            extras.sort();
            if let Some(extra) = extras.first() {
                return Err(format!(
                    "Exact compiles only {file} and does not compile {extra}; move its code into {file} or remove {extra}."
                ));
            }
        }
    }
    if lang != Language::Rust && ts_imports_direct(app)? {
        return Err(refuse_non_rust_direct(lang));
    }
    let path = app.join(file);
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let exported = lang.sources_in(&text)?;
    if !plan_sources.is_empty() && app.join("app.ts").is_file() {
        let ts_exports = ts_exported_names_in(app)?;
        if let Some(name) = plan_sources
            .iter()
            .find(|name| exported.contains(name) && ts_exports.contains(name.as_str()))
        {
            return Err(format!(
                "{file} and app.ts both answer `{name}`. Remove it from one of them."
            ));
        }
    }
    Ok(exported)
}

/// The grants of an app, one on each line. Its library reads them as it opens, so a wrong one is
/// refused before.
pub fn grants(manifest: &serde_json::Value) -> Result<String, String> {
    let lines = manifest["grants"].as_array().into_iter().flatten();
    let lines: Vec<_> = lines.filter_map(|line| line.as_str()).collect();
    for line in &lines {
        if capability(line).starts_with("net.") {
            let words: Vec<_> = line.split_whitespace().collect();
            if words[1..] == [exact_grants::LOCAL_NETWORK, exact_grants::DEVELOPMENT] {
                return Err(format!(
                    "app.json: write `{} local-network` without `development`.",
                    words[0]
                ));
            }
            exact_grants::GrantSet::parse(line).map_err(|why| format!("app.json: {why}"))?;
        } else if capability(line) == "secret.keep" {
            let words: Vec<_> = line.split_whitespace().collect();
            if words.len() != 2 || words[1].is_empty() {
                return Err("app.json: write `secret.keep <key>` with one secret name.".into());
            }
        }
    }
    Ok(lines.join("\n"))
}

/// Where the requests of the code can use plain HTTP (LLP 1133.036 D5).
pub fn plain_http(manifest: &serde_json::Value) -> Result<exact_grants::PlainHttp, String> {
    let grants = grants(manifest)?;
    let fetch = grants
        .lines()
        .filter(|line| capability(line) == "net.fetch");
    let fetch = fetch.collect::<Vec<_>>().join("\n");
    Ok(exact_grants::GrantSet::parse(&fetch)?.plain_http())
}

/// Writes the C file that names the libraries of this app, its grants, and the source names the
/// build expects the compiled library to export.
pub fn write_entry(
    work: &Path,
    manifest: &serde_json::Value,
    expected_sources: &[String],
) -> Result<PathBuf, String> {
    let grants = grants(manifest)?;
    let sources_joined = expected_sources.join("\n");
    let grant_bytes: String = grants.bytes().map(|byte| format!("{byte},")).collect();
    let source_bytes: String = sources_joined
        .bytes()
        .map(|byte| format!("{byte},"))
        .collect();
    let text = format!(
        "#include <stddef.h>\n#include <stdint.h>\n\
         typedef const void *(*library)(const void *);\nconst void *exact_library_app(const void *);\n\
         static const library entries[] = {{exact_library_app}};\n\
         static const uint8_t grants[] = {{{grant_bytes}0}};\n\
         static const uint8_t sources[] = {{{source_bytes}0}};\n\
         static const struct {{ const library *entries; size_t count; const uint8_t *grants; size_t length; const uint8_t *sources; size_t sources_length; }}\n\
         libraries = {{entries, 1, grants, {}, sources, {}}};\n\
         const void *exact_app_libraries(void) {{ return &libraries; }}\n",
        grants.len(),
        sources_joined.len(),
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

/// Whether the app declares any `net.websocket` grant so the host links its native WebSocket client.
pub fn opens_sockets(manifest: &serde_json::Value) -> bool {
    manifest["grants"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|line| {
            line.as_str()
                .is_some_and(|line| capability(line) == "net.websocket")
        })
}

/// Whether the app declares any `secret.keep` grant so the host links its native secret store.
pub fn keeps_secrets(manifest: &serde_json::Value) -> bool {
    manifest["grants"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|line| {
            line.as_str()
                .is_some_and(|line| capability(line) == "secret.keep")
        })
}

/// Whether the app declares any `background_tasks` or `background.sync` grant.
pub fn has_background_tasks(manifest: &serde_json::Value) -> bool {
    manifest["background_tasks"]
        .as_array()
        .is_some_and(|rows| !rows.is_empty())
        || manifest["grants"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|line| {
                line.as_str()
                    .is_some_and(|line| capability(line) == "background.sync")
            })
}

/// Shared Apple target decomposition for C, Swift, and Apple host linking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppleTarget {
    pub sdk: &'static str,
    pub clang_system: &'static str,
    pub swift_system: &'static str,
    pub min_env: &'static str,
    pub default_min: &'static str,
    pub simulator: &'static str,
}

pub fn apple_target(target: &str) -> Result<AppleTarget, String> {
    match target {
        t if t.ends_with("-darwin") => Ok(AppleTarget {
            sdk: "macosx",
            clang_system: "macosx",
            swift_system: "macos",
            min_env: "MACOSX_DEPLOYMENT_TARGET",
            default_min: "14.0",
            simulator: "",
        }),
        t if t.ends_with("-ios-sim") => Ok(AppleTarget {
            sdk: "iphonesimulator",
            clang_system: "ios",
            swift_system: "ios",
            min_env: "IPHONEOS_DEPLOYMENT_TARGET",
            default_min: "16.0",
            simulator: "-simulator",
        }),
        t if t.ends_with("-ios") => Ok(AppleTarget {
            sdk: "iphoneos",
            clang_system: "ios",
            swift_system: "ios",
            min_env: "IPHONEOS_DEPLOYMENT_TARGET",
            default_min: "16.0",
            simulator: "",
        }),
        t if t.ends_with("-watchos-sim") => Ok(AppleTarget {
            sdk: "watchsimulator",
            clang_system: "watchos",
            swift_system: "watchos",
            min_env: "WATCHOS_DEPLOYMENT_TARGET",
            default_min: "26.0",
            simulator: "-simulator",
        }),
        t if t.ends_with("-watchos") => Ok(AppleTarget {
            sdk: "watchos",
            clang_system: "watchos",
            swift_system: "watchos",
            min_env: "WATCHOS_DEPLOYMENT_TARGET",
            default_min: "26.0",
            simulator: "",
        }),
        other => Err(format!("compiled app code does not target {other}")),
    }
}

pub fn apple_triple(target: &str, system: &str, minimum: &str, simulator: &str) -> String {
    let arch = target
        .split('-')
        .next()
        .unwrap_or_default()
        .replace("aarch64", "arm64");
    format!("{arch}-apple-{system}{minimum}{simulator}")
}

pub fn xcrun_sdk_path(sdk: &str) -> Result<PathBuf, String> {
    let output = Command::new("xcrun")
        .args(["--sdk", sdk, "--show-sdk-path"])
        .output()
        .map_err(|e| format!("xcrun --sdk {sdk} --show-sdk-path: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "xcrun --sdk {sdk} --show-sdk-path:\n{}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(PathBuf::from(
        String::from_utf8_lossy(&output.stdout).trim(),
    ))
}

/// Computes a 64-bit FNV-1a stamp over string keys, file metadata (`path`, canonical path, size,
/// mtime — without reading large binaries or spawning subprocesses), and source file bytes.
pub(crate) fn fingerprint(
    extra: &[&str],
    meta_files: &[&Path],
    content_files: &[PathBuf],
) -> Result<String, String> {
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x100000001b3);
    };
    for part in extra {
        mix(part.as_bytes());
    }
    for file in meta_files {
        mix(file.to_string_lossy().as_bytes());
        if let Ok(canon) = fs::canonicalize(file) {
            mix(canon.to_string_lossy().as_bytes());
        }
        let meta = fs::metadata(file).map_err(|e| format!("{}: {e}", file.display()))?;
        mix(&meta.len().to_le_bytes());
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0u128, |d| d.as_nanos());
        mix(&mtime.to_le_bytes());
    }
    for file in content_files {
        mix(file.to_string_lossy().as_bytes());
        let bytes = fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        mix(&bytes);
    }
    Ok(format!("{hash:016x}\n"))
}

/// Exclusive lock on a work folder (`.exact.lock`), serializing concurrent builds in one folder.
pub struct WorkLock(#[allow(dead_code)] fs::File);

pub fn lock_work(dir: &Path) -> Result<WorkLock, String> {
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(".exact.lock");
    let file = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    file.lock()
        .map_err(|e| format!("lock {}: {e}", path.display()))?;
    Ok(WorkLock(file))
}

pub(crate) fn env_value<'a>(env: &'a [(&'a str, &'a str)], key: &str) -> Option<&'a str> {
    env.iter().rev().find_map(|&(k, v)| (k == key).then_some(v))
}

pub(crate) fn is_system_path(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()) == Some("SDKSettings.json")
        || ["/Applications/", "/System/", "/usr/", "/Library/"]
            .iter()
            .any(|p| path.starts_with(p))
}

/// Runs `build` and writes `stamp_path` unless `ready` is true and `stamp_path` matches `stamp`.
pub(crate) fn cached(
    stamp_path: &Path,
    stamp: &str,
    ready: bool,
    build: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if ready && fs::read_to_string(stamp_path).ok().as_deref() == Some(stamp) {
        return Ok(());
    }
    let _ = fs::remove_file(stamp_path);
    build()?;
    fs::write(stamp_path, stamp.as_bytes()).map_err(|e| format!("{}: {e}", stamp_path.display()))
}

pub(crate) fn collect_ext(dir: &Path, ext: &str) -> Result<Vec<PathBuf>, String> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some(ext))
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(format!("no .{ext} sources in {}", dir.display()));
    }
    Ok(files)
}

pub(crate) fn write_depfile<'a>(
    library: &Path,
    files: impl IntoIterator<Item = &'a Path>,
) -> Result<(), String> {
    let esc = |p: &Path| p.to_string_lossy().replace(' ', "\\ ");
    let mut line = format!("{}:", esc(library));
    for path in files {
        line.push(' ');
        line.push_str(&esc(path));
    }
    line.push('\n');
    let dep = library.with_extension("d");
    fs::write(&dep, line.as_bytes()).map_err(|e| format!("{}: {e}", dep.display()))
}

/// The shared build folder that `exact check` and `exact test` reuse for compiled app code
/// (LLP 1279 D5, LLP 1279.000 D6).
pub fn check_work_dir(app: &Path) -> PathBuf {
    for apps in app.ancestors().filter(|p| p.ends_with("apps")) {
        let Some(root) = apps.parent() else { continue };
        if root.join("loop/tables/units.toml").is_file()
            && root.join("cli/tables/operations.toml").is_file()
        {
            if let Ok(rel) = app.strip_prefix(root) {
                return root.join("target/app-code-check").join(rel);
            }
        }
    }
    app.join(".exact/app-code-check")
}

/// The Rust/Clang target triple for the machine running `exact check` or `exact test`.
pub fn host_target() -> String {
    format!(
        "{}-{}",
        std::env::consts::ARCH,
        match std::env::consts::OS {
            "macos" => "apple-darwin",
            "linux" => "unknown-linux-gnu",
            "windows" => "pc-windows-msvc",
            _ => "unknown-unknown",
        }
    )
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
            Self::StaticLib if target.contains("windows-msvc") => "exact_app_code.lib",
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
    /// Whole-Contract and per-host plans for typed `app.rs` (`exact_types`). Required for `app.rs`.
    pub plans: Option<&'a ContractPlans>,
}

pub struct Built {
    pub library: PathBuf,
    /// Every file that it was compiled from.
    pub files: Vec<PathBuf>,
}

struct PreparedRust {
    manifest: PathBuf,
    work: PathBuf,
    app: PathBuf,
    package: PathBuf,
    author: cargo_toml::AuthorManifest,
    extra_files: Vec<PathBuf>,
}

impl Package<'_> {
    pub fn build(&self, release: bool) -> Result<Built, String> {
        let lock = lock_work(self.work)?;
        self.build_with_lock(release, &lock)
    }

    pub fn build_with_lock(&self, release: bool, _lock: &WorkLock) -> Result<Built, String> {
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

    /// Type-checks `app.rs` with `cargo check` (and validates `Cargo.toml`/`Cargo.lock`).
    /// Updates `Cargo.lock` in non-release checks and requires `--locked` in release checks.
    pub fn check(&self, release: bool) -> Result<(), String> {
        let lock = lock_work(self.work)?;
        self.check_with_lock(release, &lock)
    }

    pub fn check_with_lock(&self, release: bool, _lock: &WorkLock) -> Result<(), String> {
        let Some((Language::Rust, _)) = detect(self.app)? else {
            return Ok(());
        };
        let prep = self.prepare_rust(release)?;
        let cargo = self.cargo_command(&prep, "check", release);
        let res = run(cargo, "check app.rs");
        if res.is_ok() {
            prep.author
                .sync_lock_after(&prep.app, &prep.package, release)?;
        }
        res
    }

    fn prepare_rust(&self, release: bool) -> Result<PreparedRust, String> {
        // Cargo runs in another folder.
        let absolute = |path: &Path| {
            path.canonicalize()
                .map_err(|e| format!("{}: {e}", path.display()))
        };
        fs::create_dir_all(self.work.join("package")).map_err(|e| e.to_string())?;
        let (app, work) = (absolute(self.app)?, absolute(self.work)?);
        let package = work.join("package");
        let path_toml = |path: &Path| toml::Value::try_from(path).map_err(|e| e.to_string());
        let release_profile = if self.target.starts_with("wasm32") {
            "opt-level = \"z\"\nlto = true\ncodegen-units = 1\npanic = \"abort\"\nstrip = true"
        } else {
            "opt-level = 3\nlto = true\ncodegen-units = 1"
        };
        let sdk_path = self.root.join("app-library/sdk");
        let plans = self
            .plans
            .ok_or_else(|| "app.rs requires compiled Contract plans for exact_types.".to_owned())?;
        let rs_text = fs::read_to_string(app.join(FILE))
            .map_err(|e| format!("{}: {e}", app.join(FILE).display()))?;
        let decl = direct::parse_export_header(&rs_text)?;
        let direct_surface = direct::inspect_for_build(&app, &rs_text)?;

        // Generate `package/types` (`exact_types` crate).
        let types_dir = package.join("types");
        fs::create_dir_all(types_dir.join("src")).map_err(|e| e.to_string())?;
        let sdk_toml = path_toml(&sdk_path)?;
        write_changed(
            &types_dir.join("Cargo.toml"),
            &format!(
                "[package]\nname = \"exact-types\"\nversion = \"0.0.0\"\nedition = \"2021\"\npublish = false\n\n\
                 [dependencies]\nexact-app = {{ path = {sdk_toml} }}\n"
            ),
        )?;
        let types_src = codegen::render_types_crate(plans, &decl, &direct_surface)?;
        write_changed(&types_dir.join("src/lib.rs"), &types_src)?;

        // Validate and merge optional `<app>/Cargo.toml` and sync `<app>/Cargo.lock`.
        let author = cargo_toml::load(&app)?;
        author.sync_lock_before(&app, &package, release)?;
        let deps_section = author.render_dependencies(&sdk_path)?;

        let manifest_text = format!(
            "[package]\nname = \"exact-app-code\"\nversion = \"0.0.0\"\nedition = \"2021\"\npublish = false\n\n\
             [lib]\npath = {}\ncrate-type = [\"{}\"]\n\n\
             {deps_section}\n\
             [profile.dev]\ndebug = \"line-tables-only\"\n\n\
             [profile.release]\n{release_profile}\n\n[workspace]\n",
            path_toml(&app.join(FILE))?,
            self.crate_type.as_str(),
        );
        let manifest = package.join("Cargo.toml");
        write_changed(&manifest, &manifest_text)?;

        let extra_files = author.files.clone();
        Ok(PreparedRust {
            manifest,
            work,
            app,
            package,
            author,
            extra_files,
        })
    }

    fn cargo_command(&self, prep: &PreparedRust, subcommand: &str, release: bool) -> Command {
        let mut cargo = Command::new("cargo");
        // The checkout names the compiler.
        cargo
            .current_dir(self.root)
            .arg(subcommand)
            .args((!prep.author.present).then_some("--offline"))
            .args((prep.author.present && release).then_some("--locked"))
            .args(["--quiet", "--target", self.target])
            .args(release.then_some("--release"))
            .arg("--manifest-path")
            .arg(&prep.manifest)
            .arg("--target-dir")
            .arg(prep.work.join("cargo"))
            // Cargo then takes no flag or wrapper from the author's own configuration, such as one
            // that ends the app at a panic.
            .env("CARGO_ENCODED_RUSTFLAGS", "")
            .env("RUSTC_WRAPPER", "")
            .env("RUSTC_WORKSPACE_WRAPPER", "");
        for &(key, value) in self.env {
            cargo.env(key, value);
        }
        cargo
    }

    fn build_rust(&self, release: bool) -> Result<Built, String> {
        let prep = self.prepare_rust(release)?;
        let cargo = self.cargo_command(&prep, "build", release);
        run(cargo, "compile app.rs")?;
        prep.author
            .sync_lock_after(&prep.app, &prep.package, release)?;
        let mut extra = prep.extra_files;
        let author_lock = prep.app.join("Cargo.lock");
        if author_lock.is_file() && !extra.contains(&author_lock) {
            extra.push(author_lock);
        }
        let extra_list: String = extra
            .iter()
            .map(|p| format!("{}\n", p.to_string_lossy()))
            .collect();
        write_changed(&prep.package.join("extra-files.txt"), &extra_list)?;
        let mut built = self.built_in("cargo", release)?;
        for file in extra {
            if !built.files.contains(&file) {
                built.files.push(file);
            }
        }
        Ok(built)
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
        let mut files = depends(&text);
        if dir == "cargo" {
            if let Ok(extra) = fs::read_to_string(self.work.join("package/extra-files.txt")) {
                for line in extra.lines().filter(|l| !l.is_empty()) {
                    let path = PathBuf::from(line);
                    if !files.contains(&path) {
                        files.push(path);
                    }
                }
            }
        }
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
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let detail = match (stderr.trim().is_empty(), stdout.trim().is_empty()) {
        (false, _) => stderr.into_owned(),
        (true, false) => stdout.into_owned(),
        (true, true) => format!("exited with {}", out.status),
    };
    Err(format!("{what}:\n{detail}"))
}

/// Whether `app/logic/src/lib.rs` declares only `exact_logic_abi::export_draw!` (Canvas 2D
/// drawing without legacy `exact_logic_abi::export!` data queries), so it can coexist with
/// compiled app code (`app.rs`, `app.c`, `app.swift`, `app.kt`).
pub fn drawing_only_module(app: &Path) -> bool {
    let Ok(text) = fs::read_to_string(app.join("logic/src/lib.rs")) else {
        return false;
    };
    let Ok(file) = syn::parse_file(&text) else {
        return false;
    };
    if file.shebang.is_some() || !file.attrs.iter().all(|a| a.path().is_ident("doc")) {
        return false;
    }
    let mut draws = 0usize;
    for item in file.items {
        let syn::Item::Macro(m) = item else {
            return false;
        };
        if !m.attrs.is_empty()
            || m.ident.is_some()
            || m.mac.path.segments.len() != 2
            || m.mac.path.segments[0].ident != "exact_logic_abi"
            || m.mac.path.segments[1].ident != "export_draw"
        {
            return false;
        }
        draws += 1;
    }
    draws == 1
}
