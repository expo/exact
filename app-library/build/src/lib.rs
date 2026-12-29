//! Shared build helpers for `app.rs` beside `app.contract` (LLP 1279 D1, D2).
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
    let names = text
        .split_once("\nexact_app::export!(")
        .or_else(|| text.strip_prefix("exact_app::export!(").map(|r| ("", r)))
        .and_then(|(_, rest)| rest.split_once(':')?.1.split_once(");"))
        .ok_or("app.rs names its sources in one line that starts with exact_app::export!, such as exact_app::export!(Notes: notes, addNote);")?;
    let names = names.0.split(',').map(str::trim);
    Ok(names.filter(|n| !n.is_empty()).map(str::to_owned).collect())
}

/// All `grants` lines of `app.json`, joined with newlines.
pub fn grants(manifest: &serde_json::Value) -> String {
    let lines = manifest["grants"].as_array().into_iter().flatten();
    lines
        .filter_map(|line| line.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Whether the code can send a request, so that the host links a sender.
pub fn sends(manifest: &serde_json::Value) -> bool {
    grants(manifest)
        .lines()
        .any(|line| line.starts_with("net.fetch "))
}

/// Whether the `net.` grants of `app.json` allow plain HTTP to loopback or a local network
/// (LLP 1133.036 D5).
pub fn allows_plain_http(manifest: &serde_json::Value) -> Result<bool, String> {
    let net: Vec<_> = grants(manifest)
        .lines()
        .filter(|line| line.starts_with("net."))
        .map(str::to_owned)
        .collect();
    if net.is_empty() {
        return Ok(false);
    }
    let set = exact_grants::GrantSet::parse(&net.join("\n"))?;
    Ok(set.allows_plain_http())
}

/// C source naming the app's libraries and its grants, which are fixed when the app is built.
pub fn entry_source(grants: &str) -> String {
    let bytes: String = grants.bytes().map(|byte| format!("{byte},")).collect();
    format!(
        "#include <stddef.h>\n#include <stdint.h>\n\
         typedef const void *(*library)(const void *);\nconst void *exact_library_app(const void *);\n\
         static const library entries[] = {{exact_library_app}};\n\
         static const uint8_t grants[] = {{{bytes}0}};\n\
         static const struct {{ const library *entries; size_t count; const uint8_t *grants; size_t length; }}\n\
         libraries = {{entries, 1, grants, {}}};\n\
         const void *exact_app_libraries(void) {{ return &libraries; }}\n",
        grants.len()
    )
}

/// Writes `entry.c` into `work` when its contents changed.
pub fn write_entry(work: &Path, grants: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(work).map_err(|e| format!("{}: {e}", work.display()))?;
    let file = work.join("entry.c");
    write_changed(&file, &entry_source(grants))?;
    Ok(file)
}

/// Compiles `app.rs` as a static library in a Cargo package of its own, without compiling Exact.
pub struct CargoBuild<'a> {
    pub app: &'a Path,
    pub root: &'a Path,
    pub work: &'a Path,
    pub target: &'a str,
    pub release: bool,
}

impl CargoBuild<'_> {
    pub fn build(&self, configure: impl FnOnce(&mut Command)) -> Result<PathBuf, String> {
        let package = self.work.join("package");
        fs::create_dir_all(&package).map_err(|e| e.to_string())?;
        let quote = |path: &Path| {
            let text = path
                .to_str()
                .ok_or_else(|| format!("non-UTF-8 path: {}", path.display()))?;
            serde_json::to_string(text).map_err(|e| e.to_string())
        };
        let manifest = format!(
            "[package]\nname = \"exact-app-code\"\nversion = \"0.0.0\"\nedition = \"2021\"\npublish = false\n\n\
             [lib]\npath = {}\ncrate-type = [\"staticlib\"]\n\n\
             [dependencies]\nexact-app = {{ path = {} }}\n\n\
             [profile.dev]\ndebug = \"line-tables-only\"\n\n\
             [profile.release]\nopt-level = 3\nlto = true\ncodegen-units = 1\n\n[workspace]\n",
            quote(&self.app.join(FILE))?,
            quote(&self.root.join("app-library/sdk"))?,
        );
        let file = package.join("Cargo.toml");
        write_changed(&file, &manifest)?;
        let target = self.work.join("cargo");
        let mut cargo = Command::new("cargo");
        // The checkout names the compiler.
        cargo
            .current_dir(self.root)
            .args(["build", "--offline", "--quiet", "--target", self.target])
            .args(self.release.then_some("--release"))
            .arg("--manifest-path")
            .arg(&file)
            .arg("--target-dir")
            .arg(&target);
        configure(&mut cargo);
        run(cargo, "compile app.rs")?;
        let profile = if self.release { "release" } else { "debug" };
        Ok(target
            .join(self.target)
            .join(profile)
            .join("libexact_app_code.a"))
    }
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

    #[test]
    fn plain_http_detects_loopback_and_local_network_only() {
        let local = serde_json::json!({"grants": ["net.fetch http://127.0.0.1:4799"]});
        assert!(sends(&local) && allows_plain_http(&local).unwrap());
        let lan = serde_json::json!({"grants": ["net.fetch local-network"]});
        assert!(sends(&lan) && allows_plain_http(&lan).unwrap());
        let https = serde_json::json!({"grants": ["net.fetch https://notes.example"]});
        assert!(sends(&https) && !allows_plain_http(&https).unwrap());
        let remote_http = serde_json::json!({"grants": ["net.fetch http://notes.example"]});
        assert!(sends(&remote_http) && !allows_plain_http(&remote_http).unwrap());
    }
}
