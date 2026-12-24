//! Resolve app source ownership before compiling a desktop TypeScript module.
use super::*;
use native::Publication;

/// Include transitive imports and probes for package resolution in development.
pub fn watch_inputs(dir: &Path) -> BTreeSet<PathBuf> {
    if !dir.join("app.ts").is_file() {
        return BTreeSet::new();
    }
    watch_hoisted_inputs(dir, "app.ts")
}

/// Contract follows app-owned imports. Package exports need the native build's resolver.
pub fn check_android(dir: &Path) -> Result<(), String> {
    if dir.join("app.ts").is_file() {
        let mut roots = snapshot::PackageRoots::default();
        let staged = snapshot::stage(dir, "app.ts", None, Some(&mut roots), None)
            .map_err(|e| e.to_string())?;
        if staged.work.http {
            return Err(
                "Android cannot load `exact:http`. Use a Contract HTTP source instead.".into(),
            );
        }
    }
    Ok(())
}

/// Remove each native source once. An omitted or repeated owner would
/// leave the host and the generated declarations with different routes.
pub fn partition(mut sources: Vec<String>, native: &[String]) -> Result<Vec<String>, String> {
    for name in native {
        let Some(index) = sources.iter().position(|s| s == name) else {
            return Err(format!("contains an unknown or repeated source: {name}"));
        };
        sources.remove(index);
    }
    if !native.is_empty() && sources.is_empty() {
        return Err(
            "must leave at least one source for app.ts. Omit the list for a store-only app.".into(),
        );
    }
    Ok(sources)
}

fn build_mode(release: bool) -> BuildMode {
    if release {
        BuildMode::Release
    } else {
        BuildMode::Development {
            skip_typecheck: false,
        }
    }
}

/// Linux and hostless sessions use the portable product.
pub fn compile(
    dir: &Path,
    declarations: &str,
    sources: &[String],
    release: bool,
    env: &PublicEnv,
) -> Result<Vec<u8>, String> {
    app_bytecode_with_env(
        dir,
        declarations,
        sources,
        build_mode(release),
        env,
        Publication::Shared,
    )
}

/// The iOS and macOS carriers can enforce stateless confinement.
pub fn compile_app(
    dir: &Path,
    declarations: &str,
    sources: &[String],
    release: bool,
    env: &PublicEnv,
    actor: Option<&str>,
) -> Result<Vec<u8>, String> {
    let publication = if let Some(name) = actor {
        if !sources.iter().any(|s| s == name) {
            return Err(format!("dataActor requires app.ts to own `{name}`. Remove the native provider for this source."));
        }
        Publication::Actor
    } else {
        Publication::Stateless
    };
    app_bytecode_with_env(
        dir,
        declarations,
        sources,
        build_mode(release),
        env,
        publication,
    )
}
