//! The extension that draws the `widgets` of app.json (LLP 1126.000).
use super::*;
use contract::snapshot::{compile_drawn, Declaration};
use exact_apple_stamp::plist::{Entitlements, PlistOptions};
use std::fmt::Write as _;

/// The first iOS whose widgets have a container background. An older iPhone runs the app alone.
const MINIMUM_OS: &str = "17.0";

fn entries(
    app_dir: &Path,
    manifest: &contract::Manifest,
) -> Result<std::collections::BTreeMap<String, contract::snapshot::Entry>> {
    compile_drawn(app_dir, manifest)
        .map_err(|errors| Failure::check(contract::format_compile_errors(&errors)))
}

/// Refuse before the app's link, which takes minutes.
pub(crate) fn check(
    app_dir: &Path,
    manifest: &contract::Manifest,
    plan: &exact_plan::Plan,
    standalone: bool,
) -> Result<()> {
    return_if!(manifest.json.pointer("/widgets/0").is_none() => Ok(()));
    reject_if!(!standalone || publication::supports_multiple_scenes(plan) => Failure::check(
        "The iPhone widget needs a standalone, single-window app without collections, Canvas drawers or worlds. Remove `widgets` from app.json to build the app alone."
    ));
    entries(app_dir, manifest).map(drop)
}

/// The `WidgetBundle` that names each entry of app.json.
fn bundle(widgets: &[&contract::Widget]) -> String {
    let mut swift = String::from("import SwiftUI\nimport WidgetKit\n");
    for (index, widget) in widgets.iter().enumerate() {
        let words = || title(&widget.kind);
        let name = widget.title.clone().unwrap_or_else(words);
        let description = widget.description.clone().unwrap_or_else(words);
        let families = widget.families.iter().map(|family| format!(".{family}"));
        let families = families.collect::<Vec<_>>().join(", ");
        let kind = &widget.kind;
        let _ = write!(
            swift,
            "private struct Widget{index}: Widget {{\n\
             \x20 var body: some WidgetConfiguration {{\n\
             \x20   StaticConfiguration(kind: {kind:?}, provider: WidgetProvider(kind: {kind:?})) {{\n\
             \x20     WidgetContent(entry: $0)\n\
             \x20   }}.declared({}, {}, [{families}])\n\
             \x20 }}\n\
             }}\n",
            literal(&name),
            literal(&description),
        );
    }
    // A bundle takes at most ten widgets, or bundles of widgets.
    let groups: Vec<_> = (0..widgets.len()).collect();
    let mut body = String::new();
    for (index, group) in groups.chunks(10).enumerate() {
        let rows: String = group.iter().map(|i| format!("    Widget{i}()\n")).collect();
        let _ = write!(
            swift,
            "private struct Group{index}: WidgetBundle {{\n\x20 var body: some Widget {{\n{rows}\x20 }}\n}}\n"
        );
        let _ = writeln!(body, "    Group{index}().body");
    }
    let _ = write!(
        swift,
        "@main struct {NAME}: WidgetBundle {{\n\x20 var body: some Widget {{\n{body}\x20 }}\n}}\n"
    );
    swift
}

/// `next-trains` as `Next Trains`.
fn title(kind: &str) -> String {
    let words = kind.split(['-', '_', '.']).filter(|word| !word.is_empty());
    let words = words.map(|word| {
        let (first, rest) = word.split_at(word.chars().next().map_or(0, char::len_utf8));
        format!("{}{rest}", first.to_uppercase())
    });
    words.collect::<Vec<_>>().join(" ")
}

/// A Swift string literal. The manifest admits no control character in a label.
fn literal(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The session library that lays the widgets out.
fn session(simulator: bool) -> Result<PathBuf> {
    let target = catalogue::target(simulator);
    let base = Path::new("target/skelios");
    let mut args = rust_archive_in(target, "target/skelios/rust-widget", "exact-apple-session");
    let mut flags = Vec::new();
    catalogue_flags(&mut flags, "rust-native", true);
    flags.extend_from_slice(release_size_flags(target, false));
    push_rustflags(&mut args, &flags);
    push_own_std(&mut args, target, false);
    args.push("--message-format=json-render-diagnostics".into());
    let cargo = catalogue::device_cargo(&root(), base, &mut args)?;
    core_product::run_archive(cargo, &args, "exact_apple_session")
}

pub(super) fn package(
    ctx: &SwiftLinkInputs<'_>,
    opts: &PlistOptions,
    app: &Entitlements,
) -> Result<()> {
    return_if!(ctx.manifest.json.pointer("/widgets/0").is_none() => Ok(()));
    let entries = entries(ctx.app_dir, ctx.manifest)?;
    let extension = ctx.bundle.join(EXTENSION);
    let newer = opts
        .minimum_os
        .split('.')
        .next()
        .and_then(|major| major.parse().ok());
    let newer = newer.is_some_and(|major: u32| major >= 17);
    let minimum_os = if newer { &opts.minimum_os } else { MINIMUM_OS };
    let opts = PlistOptions {
        minimum_os: minimum_os.to_owned(),
        ..opts.clone()
    };
    let point = json!({"NSExtensionPointIdentifier": "com.apple.widgetkit-extension"});
    let info = publication::extension_info(&opts, NAME, "widgets", point);
    publication::prepare_extension(&extension, &info)?;
    for (kind, entry) in &entries {
        fs::write(extension.join(format!("{kind}.plan")), entry.plan.encode())?;
    }

    let work = ctx.out.join("widgets");
    fs::create_dir_all(&work)?;
    let (header, scene) = scene_headers(false, false, true, true, true, false);
    fs::write(work.join("Scene.h"), header)?;
    fs::write(work.join("Scene.swift"), scene)?;
    let widgets: Vec<_> = entries
        .values()
        .filter_map(|entry| match &entry.declaration {
            Declaration::Widget(widget) => Some(widget),
            _ => None,
        })
        .collect();
    fs::write(work.join("Declared.swift"), bundle(&widgets))?;

    let triple = ctx.triple.replace(ctx.minimum_os, minimum_os);
    let executable = extension.join(NAME);
    let mut args = strings(&["--sdk", ctx.sdk_name]);
    args.extend(swift_link::optimized_module(NAME, "6", ctx.sdk, &triple));
    args.extend(strings(&[
        "-application-extension",
        "-emit-executable",
        "-I",
    ]));
    args.push(work.display().to_string());
    args.push("-import-objc-header".into());
    args.push(root().join("apple/include/Session.h").display().to_string());
    for name in ["WidgetDriver", "WidgetProvider", "WidgetText", "WidgetView"] {
        let file = root().join(format!("apple/widget/{name}.swift"));
        args.push(file.display().to_string());
    }
    for name in ["Scene.swift", "Declared.swift"] {
        args.push(work.join(name).display().to_string());
    }
    args.push(session(ctx.options.simulator)?.display().to_string());
    args.extend(strings(&["-Xlinker", "-dead_strip", "-o"]));
    args.push(executable.display().to_string());
    let sections = swift_link::entitle_simulator(
        &mut args,
        &extension,
        ctx.options.simulator,
        &app.widget_extension(ctx.manifest),
    )?;
    run_swift(&args, ctx.swift_cache_root)?;
    sections.remove()?;
    publication::finish_extension(&extension, &executable, ctx.options.simulator)
}

#[cfg(test)]
#[path = "declared_tests.rs"]
mod tests;
