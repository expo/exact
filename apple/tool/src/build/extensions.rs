//! Compiled iOS extensions bring their own executable, plist and resources.
use super::*;
use exact_apple_stamp::fs_confined::join_confined;
use exact_toolchain_api::macho;
use std::collections::BTreeSet;

pub(super) fn paths(manifest: &contract::Manifest, simulator: bool) -> impl Iterator<Item = &str> {
    let sdk = if simulator { "simulator" } else { "device" };
    manifest.json["host"]["ios"]["extensions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(move |row| row[sdk].as_str())
}

fn plain_files(path: &Path) -> Result<()> {
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            plain_files(&entry.path())?;
        } else if !kind.is_file() {
            return Err(format!(
                "Supply regular files and directories only. Replace {}.",
                entry.path().display()
            )
            .into());
        }
    }
    Ok(())
}

fn inspect(path: &Path, simulator: bool) -> Result<String> {
    plain_files(path)?;
    let info = path.join("Info.plist");
    let field = |key: &str| -> Result<String> {
        let value = run(
            "/usr/bin/plutil",
            &strings(&[
                "-extract",
                key,
                "raw",
                "-expect",
                "string",
                info.to_str().ok_or("Use a UTF-8 path")?,
            ]),
        )
        .map_err(|error| format!("Set {key} in Info.plist. {error}"))?;
        if value.is_empty() {
            return Err(format!("Set {key} in Info.plist.").into());
        }
        Ok(value)
    };
    field("NSExtension.NSExtensionPointIdentifier")?;
    let id = field("CFBundleIdentifier")?;
    let executable = field("CFBundleExecutable")?;
    if Path::new(&executable).file_name() != Some(executable.as_ref()) {
        return Err("Set CFBundleExecutable to a file name in the extension.".into());
    }
    let binary = fs::read(path.join(&executable))?;
    macho::verify_ios_extension(&binary, &executable, simulator)
        .map_err(|error| error.to_string())?;
    Ok(id)
}

pub fn check(root: &Path, manifest: &contract::Manifest, app: &str, simulator: bool) -> Result<()> {
    let json = &manifest.json;
    let mut names = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let widgets = json.pointer("/host/ios/widgetBundle").is_some()
        || ["widgets", "controls", "live_activities"]
            .iter()
            .any(|key| json[*key].get(0).is_some());
    for (present, file, suffix) in [
        (widgets, widgets::EXTENSION, "widgets"),
        (
            json.get("share_target").is_some(),
            share_target::EXTENSION,
            "share",
        ),
    ] {
        if present {
            names.insert(file.to_lowercase());
            ids.insert(format!("{app}.{suffix}").to_ascii_lowercase());
        }
    }
    for name in paths(manifest, simulator) {
        let problem = |why: String| Failure::check(format!("host.ios.extensions: {name}: {why}"));
        let path = join_confined(root, name).map_err(|e| problem(e.to_string()))?;
        if path.extension().is_none_or(|ext| ext != "appex") || !path.is_dir() {
            return Err(problem(
                "Name a compiled .appex folder relative to app.json.".into(),
            ));
        }
        let file = format!("PlugIns/{}", path.file_name().unwrap().to_string_lossy());
        if !names.insert(file.to_lowercase()) {
            return Err(problem(format!(
                "Another extension uses {file}. Rename the product."
            )));
        }
        let id = inspect(&path, simulator).map_err(|e| problem(e.to_string()))?;
        if !id.starts_with(&format!("{app}."))
            || exact_apple_stamp::plist::validate_bundle_id(&id).is_err()
        {
            return Err(problem(format!(
                "Change CFBundleIdentifier {id} to a valid ID beginning with {app}."
            )));
        }
        if !ids.insert(id.to_ascii_lowercase()) {
            return Err(problem(format!(
                "Another extension uses {id}. Choose a unique CFBundleIdentifier."
            )));
        }
    }
    Ok(())
}

pub(super) fn package(ctx: &swift_link::SwiftLinkInputs<'_>) -> Result<()> {
    for name in paths(ctx.manifest, ctx.options.simulator) {
        let from = ctx.app_dir.join(name);
        let to = ctx.bundle.join("PlugIns").join(from.file_name().unwrap());
        fs::create_dir_all(to.parent().unwrap())?;
        fs::create_dir(&to)?;
        resident::copy_dir(&from, &to, false)?;
        if ctx.options.simulator {
            publication::sign_simulator(&to)?;
        }
    }
    Ok(())
}
