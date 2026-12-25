//! Resolve a live module without invoking Cargo or evaluating project code.
use super::*;
use exact_engine_carrier::{app_lock, built_queries, named_source, Supply};
use exact_module_schema::local::rust;
use sha2::{Digest, Sha256};
use syn::{punctuated::Punctuated, Expr, Item, Token};

#[derive(PartialEq, Eq)]
pub(super) struct Selection {
    pub sdk: PathBuf,
    pub data: PathBuf,
    pub package: String,
    /// The path of the data source in its crate.
    pub constructor: String,
    /// Whether the export makes the source with `Default`.
    pub stateful: bool,
    pub drawing: bool,
    pub supply: Supply,
}

fn path(root: &Path, name: &str) -> Result<PathBuf, String> {
    let path = root.join(name);
    let real = path
        .canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if real != path {
        return Err(format!("use a local module file for {name}"));
    }
    Ok(real)
}

fn manifest(root: &Path) -> Result<toml::Table, String> {
    let file = path(root, "Cargo.toml")?;
    let cargo = fs::read_to_string(&file)
        .map_err(|e| e.to_string())?
        .parse::<toml::Table>()
        .map_err(|e| format!("{}: {e}", file.display()))?;
    if package(&cargo).is_none() {
        return Err(format!("{} names no package", file.display()));
    }
    Ok(cargo)
}

fn package(cargo: &toml::Table) -> Option<&str> {
    cargo.get("package")?.get("name")?.as_str()
}

/// The name that other crates use for the library of `cargo`.
fn library(cargo: &toml::Table) -> String {
    let named = cargo.get("lib").and_then(|lib| lib.get("name")?.as_str());
    let name = named.or(package(cargo)).unwrap_or_default();
    name.replace('-', "_")
}

fn dependencies(cargo: &toml::Table) -> Option<&toml::Table> {
    cargo.get("dependencies")?.as_table()
}

/// Whether the package at `root` is one library with a default entry and no build script.
fn plain(root: &Path, cargo: &toml::Table) -> bool {
    cargo
        .keys()
        .all(|k| matches!(k.as_str(), "package" | "lib" | "dependencies" | "lints"))
        && cargo["package"].get("build").is_none()
        && !root.join("build.rs").exists()
        && cargo.get("lib").is_none_or(|lib| {
            lib.get("path").is_none()
                && lib.get("proc-macro").is_none()
                && package(cargo).is_some_and(|name| library(cargo) == name.replace('-', "_"))
        })
}

/// The SDK that supplies the crate `name` at `place` in it to the crate in `dir`.
fn sdk(dir: &Path, name: &str, place: &str) -> Result<PathBuf, String> {
    let named = rust::dependency(dir, name)?;
    let named = named.ok_or_else(|| {
        let manifest = dir.join("Cargo.toml");
        format!(
            "declare {name} as a path dependency in {}",
            manifest.display()
        )
    })?;
    // Checking an app needs no SDK, so the folder can be absent.
    let mut folder = PathBuf::new();
    for step in named.components() {
        match step {
            std::path::Component::ParentDir => drop(folder.pop()),
            step => folder.push(step),
        }
    }
    let steps = Path::new(place).components().count();
    let sdk = folder
        .ends_with(place)
        .then(|| folder.ancestors().nth(steps));
    let sdk = sdk.flatten().ok_or_else(|| {
        format!(
            "{name} must be the folder {place} of a Rust SDK, not {}",
            named.display()
        )
    })?;
    Ok(sdk.to_owned())
}

struct Export {
    source: String,
    stateful: bool,
    drawing: bool,
}

/// The steps of a plain path, such as `app_data::feeds::Feeds`.
fn steps(path: &syn::Path) -> Option<Vec<String>> {
    if path.leading_colon.is_some() || path.segments.iter().any(|s| !s.arguments.is_none()) {
        return None;
    }
    let steps = path.segments.iter().map(|s| s.ident.to_string());
    let steps: Vec<_> = steps.collect();
    steps
        .iter()
        .all(|step| step.is_ascii() && !step.starts_with("r#"))
        .then_some(steps)
}

/// Whether `value` makes the source at `ty` with `Default`, or is its unit struct.
fn stateful(value: &Expr, ty: &[String]) -> Option<bool> {
    match value {
        Expr::Path(value) if value.qself.is_none() => (steps(&value.path)? == ty).then_some(false),
        Expr::Call(call) if call.args.is_empty() => {
            let Expr::Path(function) = &*call.func else {
                return None;
            };
            let made = steps(&function.path)?;
            let (last, made) = made.split_last()?;
            let whole = function.qself.is_none() && (made == ty || made == ["Default"]);
            (last == "default" && whole).then_some(true)
        }
        _ => None,
    }
}

fn export(text: &str, library: &str) -> Result<Export, String> {
    let file = syn::parse_file(text).map_err(|e| format!("logic/src/lib.rs: {e}"))?;
    let refusal = || {
        format!("logic/src/lib.rs must hold one exact_logic_abi::export!({library}::Source, {library}::Source), or ({library}::Source, {library}::Source::default()) for a source with state, and nothing conditional")
    };
    if file.shebang.is_some() || !file.attrs.iter().all(|a| a.path().is_ident("doc")) {
        return Err(refusal());
    }
    let (mut query, mut drawing) = (None, None);
    for item in file.items {
        let Item::Macro(m) = item else {
            return Err(refusal());
        };
        let mac = m.mac;
        if !m.attrs.is_empty()
            || m.ident.is_some()
            || mac.path.segments.len() != 2
            || mac.path.segments[0].ident != "exact_logic_abi"
        {
            return Err(refusal());
        }
        let args = mac
            .parse_body_with(Punctuated::<Expr, Token![,]>::parse_terminated)
            .map_err(|_| refusal())?;
        let ty = match args.first() {
            Some(Expr::Path(ty)) if ty.qself.is_none() => steps(&ty.path),
            _ => None,
        };
        let ty = ty
            .filter(|ty| ty.len() > 1 && ty[0] == library)
            .ok_or_else(refusal)?;
        match mac.path.segments[1].ident.to_string().as_str() {
            "export" if args.len() == 2 && query.is_none() => {
                let stateful = stateful(&args[1], &ty).ok_or_else(refusal)?;
                query = Some((ty[1..].join("::"), stateful));
            }
            "export_draw" if args.len() == 1 && drawing.is_none() => {
                drawing = Some(ty[1..].join("::"))
            }
            _ => return Err(refusal()),
        }
    }
    query
        .filter(|(source, _)| drawing.as_ref().is_none_or(|drawing| drawing == source))
        .map(|(source, stateful)| Export {
            source,
            stateful,
            drawing: drawing.is_some(),
        })
        .ok_or_else(refusal)
}

/// Whether a Cargo configuration of the app applies to `data`, up to the folder of the app or of
/// its workspace.
fn configured(root: &Path, data: &Path, sdk: &Path) -> Result<bool, String> {
    let workspace = rust::lock_folder(data)?;
    let top = if root.starts_with(&workspace) {
        &workspace
    } else {
        root
    };
    let settings = rust::settings(data, top)?;
    Ok(settings
        .iter()
        .filter(|file| !file.starts_with(sdk))
        .any(|file| !rust::TOOLCHAINS.iter().any(|name| file.ends_with(name))))
}

pub(super) fn selection(root: &Path, name: &str) -> Result<Selection, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    if root.join("rust").exists() {
        return Err("choose either a live Rust module or a snapshot".into());
    }
    let logic = path(&root, "logic")?;
    let data = path(&root, "data")?;
    let entry = manifest(&logic)?;
    let cargo = manifest(&data)?;
    let entry_file = path(&logic, "src/lib.rs")?;
    if !plain(&logic, &entry)
        || package(&entry) != Some(name)
        || dependencies(&entry).is_none_or(|d| d.len() != 2)
        || entry
            .get("lib")
            .and_then(|v| v.get("crate-type"))
            .and_then(|v| v.as_array())
            .is_none_or(|t| t.len() != 1 || t[0].as_str() != Some("cdylib"))
    {
        return Err(format!(
            "logic/Cargo.toml must be the cdylib {name}, with the data crate and exact-logic-abi as its only dependencies"
        ));
    }
    let package = package(&cargo).unwrap_or_default().to_owned();
    let named = rust::dependency(&logic, &package)?;
    if named.and_then(|path| path.canonicalize().ok()).as_ref() != Some(&data) {
        return Err(format!(
            "logic/Cargo.toml must take {package} from the folder data"
        ));
    }
    let abi = sdk(&logic, "exact-logic-abi", "logic/abi")?;
    let sdk = sdk(&data, "exact-data-seam", "data/seam")?;
    if abi != sdk {
        return Err("declare logic/abi and data/seam from one Rust SDK".into());
    }
    let text = fs::read_to_string(entry_file).map_err(|e| e.to_string())?;
    let export = export(&text, &library(&cargo))?;
    let declared = named_source(&toml::to_string(&cargo).map_err(|e| e.to_string())?)?;
    if declared.as_ref().is_some_and(|s| *s != export.source) {
        return Err(format!(
            "logic/src/lib.rs exports {}, and data-source in data/Cargo.toml is another type",
            export.source
        ));
    }
    let only = |table: &toml::Table| {
        let seam = table.get("exact-data-seam").and_then(|v| v.as_table());
        table.len() == 1 && seam.is_some_and(|seam| seam.len() == 1 && seam.contains_key("path"))
    };
    let alone = plain(&data, &cargo)
        && dependencies(&cargo).is_some_and(only)
        && !configured(&root, &data, &sdk)?;
    if alone {
        path(&data, "src/lib.rs")?;
    }
    Ok(Selection {
        sdk,
        data,
        package,
        constructor: export.source,
        stateful: export.stateful,
        drawing: export.drawing,
        supply: if alone {
            Supply::Sdk
        } else {
            Supply::SdkAndApp
        },
    })
}

/// The app's lock that decides the worker, if it is not the SDK's alone.
fn lock(root: &Path, input: &Selection) -> Result<Option<api::live::Lock>, String> {
    if input.supply == Supply::Sdk {
        return Ok(None);
    }
    let sdk = input.sdk.canonicalize().unwrap_or(input.sdk.clone());
    let Some(file) = app_lock(&input.data, &sdk)?.filter(|file| file.exists()) else {
        return Ok(None);
    };
    let bytes = fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let above = root.ancestors().enumerate();
    let name = above
        .filter_map(|(up, folder)| Some((up, file.strip_prefix(folder).ok()?)))
        .map(|(up, rest)| format!("{}{}", "../".repeat(up), rest.display()))
        .next();
    Ok(Some(api::live::Lock {
        file: name.unwrap_or_else(|| file.display().to_string()),
        sha256: exact_delivery::encode_hex(Sha256::digest(bytes).into()),
    }))
}

/// Name the app's lock in the receipt of its worker.
pub(super) fn pin(root: &Path, app: &mut api::App) -> Result<(), String> {
    if let Some(receipt) = api::live::receipt(app) {
        let lock = lock(root, &selection(root, &receipt.package)?)?;
        api::live::pin(app, lock);
    }
    Ok(())
}

/// Refuse a worker whose lock changed after the receipt named it.
pub(super) fn check_lock(root: &Path, app: &api::App) -> Result<(), String> {
    let Some(receipt) = api::live::receipt(app) else {
        return Ok(());
    };
    if lock(root, &selection(root, &receipt.package)?)? != receipt.lock {
        return Err("Cargo.lock changed during the build. Build again.".into());
    }
    Ok(())
}

pub(super) fn build(root: &Path, app: &api::App) -> Result<Option<PathBuf>, String> {
    let Some(receipt) = api::live::receipt(app) else {
        return Ok(None);
    };
    let input = selection(root, &receipt.package)?;
    let cache = input.data.parent().unwrap().join(".exact/linux-queries");
    let exe = built_queries(
        &input.data,
        &input.package,
        &input.constructor,
        &input.sdk,
        &cache,
        input.supply,
    )?;
    check_lock(root, app)?;
    Ok(Some(exe))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeded_an_export_gives_the_path_of_a_source_and_how_to_make_it() {
        let read = |text: &str| {
            let export = export(text, "app_data").ok()?;
            Some((export.source, export.stateful, export.drawing))
        };
        let made =
            |ty: &str, value: &str| read(&format!("exact_logic_abi::export!({ty}, {value});"));
        let feeds = "app_data::feeds::Feeds";
        let unit = Some(("feeds::Feeds".to_owned(), false, false));
        let state = Some(("feeds::Feeds".to_owned(), true, false));
        assert_eq!(made(feeds, feeds), unit);
        assert_eq!(made(feeds, "app_data::feeds::Feeds::default()"), state);
        assert_eq!(made(feeds, "Default::default()"), state);
        for other in [
            "app_data::Feeds",
            "app_data::Feeds::default()",
            "app_data::feeds::Feeds::new()",
            "app_data::feeds::Feeds::default(1)",
            "{ app_data::feeds::Feeds::default() }",
        ] {
            assert_eq!(made(feeds, other), None, "{other}");
        }
        assert_eq!(made("app_data", "app_data"), None);
        assert_eq!(made("other::Feeds", "other::Feeds"), None);
        let both = |drawn: &str| {
            read(&format!(
                "exact_logic_abi::export!({feeds}, Default::default()); exact_logic_abi::export_draw!({drawn});"
            ))
        };
        assert_eq!(both(feeds), Some(("feeds::Feeds".into(), true, true)));
        assert_eq!(both("app_data::Other"), None);
    }

    /// An app in a workspace, whose SDK is absent.
    fn app(file: impl Fn(&str, &str)) {
        file(
            "Cargo.toml",
            "[workspace]\nmembers = [\"app/data\"]\n[workspace.dependencies]\nexact-data-seam = { path = \"sdk/data/seam\" }\ncurve = \"1\"\n",
        );
        file(
            "app/logic/Cargo.toml",
            "[package]\nname = \"app-logic\"\n[lib]\ncrate-type = [\"cdylib\"]\n[dependencies]\napp-data = { path = \"../data\" }\nexact-logic-abi = { path = \"../../sdk/logic/abi\" }\n",
        );
        file(
            "app/logic/src/lib.rs",
            "exact_logic_abi::export!(app_data::Feeds, app_data::Feeds);",
        );
        file("app/data/src/lib.rs", "");
        file("app/data/Cargo.toml", PLAIN);
    }

    const PLAIN: &str = "[package]\nname = \"app-data\"\n[dependencies]\nexact-data-seam = { path = \"../../sdk/data/seam\" }\n";

    #[test]
    fn seeded_only_a_data_crate_with_inputs_of_its_own_brings_a_lock() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("app");
        let file = |path: &str, text: &str| {
            let path = dir.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        app(file);
        let read = || {
            let input = selection(&root, "app-logic")?;
            Ok::<_, String>((input.supply, lock(&root, &input)?))
        };
        // The lock that `cargo test` leaves decides nothing here.
        file("Cargo.lock", "version = 4\n");
        assert_eq!(read().unwrap(), (Supply::Sdk, None));
        let sha256 = exact_delivery::encode_hex(Sha256::digest("version = 4\n").into());
        let pinned = Some(api::live::Lock {
            file: "../Cargo.lock".into(),
            sha256,
        });
        let own = (Supply::SdkAndApp, pinned);

        let shared = "exact-data-seam.workspace = true\n";
        let inherited = PLAIN.replace(
            "exact-data-seam = { path = \"../../sdk/data/seam\" }\n",
            shared,
        );
        for text in [
            inherited.clone(),
            format!("{inherited}curve.workspace = true\n"),
            format!("{PLAIN}[dev-dependencies]\ncurve = \"1\"\n"),
        ] {
            file("app/data/Cargo.toml", &text);
            assert_eq!(read().unwrap(), own, "{text}");
        }
        file("app/data/Cargo.toml", PLAIN);
        for extra in ["app/data/build.rs", ".cargo/config.toml"] {
            file(extra, "");
            assert_eq!(read().unwrap(), own, "{extra}");
            fs::remove_file(dir.path().join(extra)).unwrap();
        }
        assert_eq!(read().unwrap().0, Supply::Sdk);

        for (text, reason) in [
            (PLAIN.replace("../../sdk/", "../../other/"), "one Rust SDK"),
            (PLAIN.replace("exact-data-seam", "seam"), "exact-data-seam"),
            (
                format!("{PLAIN}[package.metadata.exact]\ndata-source = \"Other\"\n"),
                "data-source",
            ),
        ] {
            file("app/data/Cargo.toml", &text);
            let refused = read().unwrap_err();
            assert!(refused.contains(reason), "{refused}");
        }
    }
}
