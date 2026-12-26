//! The app's own WidgetKit extension (LLP 1126.000 D11).
use super::*;
use exact_apple_stamp::{
    fs_confined::join_confined,
    plist::{Entitlements, PlistOptions},
};

/// What Xcode reads of App Intents in a Swift module.
pub(super) const INTENTS: &str = r#"["AnyResolverProviding", "AppEntity", "AppEnum", "AppIntent", "AppIntentsPackage", "AppShortcutProviding", "AppShortcutsProvider", "DynamicOptionsProvider", "EntityQuery", "IntentValueQuery", "Resolver", "TransientEntity"]"#;

/// The files of one extension: what Swift compiles, and what the bundle holds.
#[derive(Debug, Default, PartialEq)]
struct Files {
    swift: Vec<PathBuf>,
    catalogs: Vec<PathBuf>,
    copied: Vec<PathBuf>,
}

impl Files {
    fn read(&mut self, folder: &Path) -> Result<()> {
        let mut entries = fs::read_dir(folder)?.collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let (path, name) = (entry.path(), entry.file_name());
            let name = name.to_string_lossy();
            let end = name.rsplit_once('.').map_or("", |(_, end)| end);
            let refuse = |why: &str| Err(Failure::check(format!("{}: {why}", path.display())));
            match end {
                _ if name.starts_with('.') => {}
                // The build writes these from app.json.
                "entitlements" => {}
                _ if name == "Info.plist" => {}
                _ if entry.file_type()?.is_symlink() => {
                    return refuse("The build follows no symbolic link here. Put the file itself in the folder.")
                }
                _ if ["Assets.car", "Metadata.appintents", NAME].contains(&&*name) => {
                    return refuse("The build writes a file with this name into the extension. Rename this one.")
                }
                "swift" => self.swift.push(path),
                "xcassets" => self.catalogs.push(path),
                "lproj" | "bundle" => self.copied.push(path),
                "xcstrings" | "storyboard" | "xib" | "metal" | "intentdefinition" | "m" | "c"
                | "h" => {
                    return refuse("The build does not compile this file. A widget extension takes Swift files, asset catalogs, .lproj folders and plain files.")
                }
                _ if entry.file_type()?.is_dir() => self.read(&path)?,
                _ => self.copied.push(path),
            }
        }
        Ok(())
    }
}

/// The extension that `host.ios.widgetBundle` names. iOS takes one for all widgets of an app.
fn files(app: &Path, manifest: &contract::Manifest) -> Result<Option<Files>> {
    let_or_return!(Some(name) = manifest.json.pointer("/host/ios/widgetBundle") => Ok(None));
    let name = name.as_str().unwrap_or_default();
    for key in ["widgets", "live_activities", "controls"] {
        if manifest.json[key].get(0).is_some() {
            return Err(Failure::check(format!(
                "iOS takes one widget extension from an app, and both {key} and host.ios.widgetBundle make it. Move the {key} into `{name}`, or remove host.ios.widgetBundle."
            )));
        }
    }
    let folder = join_confined(app, name).map_err(|e| Failure::check(e.message))?;
    let mut files = Files::default();
    if folder.is_dir() {
        files.read(&folder)?;
    }
    if files.swift.is_empty() {
        return Err(Failure::check(format!(
            "host.ios.widgetBundle names `{name}`, which holds no Swift file. Name the folder beside app.json that holds the extension's `@main` WidgetBundle."
        )));
    }
    Ok(Some(files))
}

pub(crate) fn check(app: &Path, manifest: &contract::Manifest) -> Result<()> {
    files(app, manifest).map(drop)
}

/// Build the extension as Xcode builds it, with the app's identity, version and groups.
pub(super) fn package(
    ctx: &SwiftLinkInputs<'_>,
    opts: &PlistOptions,
    app: &Entitlements,
) -> Result<bool> {
    let_or_return!(Some(files) = files(ctx.app_dir, ctx.manifest)? => Ok(false));
    let extension = ctx.bundle.join(EXTENSION);
    let point = json!({"NSExtensionPointIdentifier": "com.apple.widgetkit-extension"});
    let info = publication::extension_info(opts, NAME, "widgets", point);
    publication::prepare_extension(&extension, &info)?;
    for path in &files.copied {
        let to = extension.join(path.file_name().ok_or("a resource without a name")?);
        reject_if!(to.exists() => "Two resources of the widget extension have the name {}. Rename one.", to.display());
        if path.is_dir() {
            images::copy_assets(path, &to)?;
        } else {
            fs::copy(path, to)?;
        }
    }
    catalogs(ctx, opts, &files.catalogs, &extension)?;

    let mut args = strings(&["--sdk", ctx.sdk_name]);
    args.extend(swift_link::optimized_module(NAME, "5", ctx.sdk, ctx.triple));
    source_paths(&mut args, ctx.swift_cache_root, ctx.sdk);
    fs::write(ctx.out.join("protocols.json"), INTENTS)?;
    collect(ctx, &mut args, "widget");
    args.extend(files.swift.iter().map(|file| file.display().to_string()));
    let executable = extension.join(NAME);
    args.extend(["-o".into(), executable.display().to_string()]);
    let sections = swift_link::link_extension(
        &mut args,
        &extension,
        ctx.options.simulator,
        &app.widget_extension(ctx.manifest),
    )?;
    run_swift(&args, ctx.swift_cache_root)?;
    sections.remove()?;
    let intents = |file: &PathBuf| Ok(fs::read_to_string(file)?.contains("import AppIntents"));
    let intents: Result<Vec<bool>> = files.swift.iter().map(intents).collect();
    if intents?.contains(&true) {
        let system = (ctx.minimum_os, ctx.triple);
        extract(ctx, system, &extension, NAME, "widget", &files.swift)?;
    }
    publication::finish_extension(&extension, &executable, ctx.options.simulator)?;
    Ok(true)
}

/// Compile the asset catalogs into the extension's `Assets.car`.
fn catalogs(
    ctx: &SwiftLinkInputs<'_>,
    opts: &PlistOptions,
    catalogs: &[PathBuf],
    extension: &Path,
) -> Result<()> {
    return_if!(catalogs.is_empty() => Ok(()));
    let mut args = module_pack::icon_args(ctx.sdk_name, ctx.minimum_os, &opts.device_family);
    args.extend(catalogs.iter().map(|path| path.display().to_string()));
    args.extend(["--compile".into(), extension.display().to_string()]);
    run("xcrun", &args).map(drop)
}

#[cfg(test)]
#[path = "own_tests.rs"]
mod tests;
