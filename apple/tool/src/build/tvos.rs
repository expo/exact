//! A single Metal world under a Contract HUD on the Apple TV simulator.
use crate::{root, run, strings, tool_command, Result};
use exact_core_plan::BindingKey;
use exact_plan::Plan;
use exact_schema::{NodeType, StyleId};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const COLLECTION: &str =
    "Remove collections from the tvOS HUD. Read the game record with exactSurface instead.";
const TARGET: &str = "aarch64-apple-tvos-sim";
const PANEL: &str = r#"Use one root canvas surface=world() width="100%" height="100%" with text and buttons inside rows or columns."#;

pub fn admit(app: &Path, plan: &Plan) -> Result<()> {
    game(app, plan).map(|_| ())
}

fn game<'a>(app: &Path, plan: &'a Plan) -> Result<(&'a str, contract::Manifest)> {
    let mut canvas = None;
    for node in plan.nodes.iter() {
        match NodeType::from_wire(node.node_type) {
            Some(NodeType::View | NodeType::Text | NodeType::Pressable) => (),
            Some(NodeType::Canvas) => {
                if canvas.replace(node).is_some() {
                    return Err(format!("tvOS cannot mount a second canvas. {PANEL}").into());
                }
            }
            kind => {
                let element = match kind {
                    Some(NodeType::TextInput) => "input (text field)",
                    Some(kind) => kind.name(),
                    None => "unknown element",
                };
                return Err(format!("tvOS cannot show {element}. {PANEL}").into());
            }
        }
    }
    let node = canvas.ok_or(PANEL)?;
    let full = |style| {
        node.bindings.iter().any(|id| {
            let binding = plan.binding(id);
            binding.is_style(style)
                && crate::selection::literal_string(plan, binding.expr) == Some("100%")
        })
    };
    if node.parent.is_some()
        || node.arm.is_some()
        || !full(StyleId::Width)
        || !full(StyleId::Height)
    {
        return Err(PANEL.into());
    }
    let surface = plan.surface(node.surface.ok_or(PANEL)?);
    let name = plan.str(surface.name);
    if !surface.args.is_empty() {
        return Err(format!("Remove the arguments from {name}() on tvOS.").into());
    }
    let manifest = contract::Manifest::read(app)?;
    let (worlds, contacts) = super::check_worlds(app, &manifest.json).map_err(|e| e.message)?;
    if worlds.len() != 1 || manifest.json["worlds"][name].as_str().is_none() || !contacts.is_empty()
    {
        return Err(format!(
            "For tvOS declare only {name:?} in app.json worlds and remove touch contacts."
        )
        .into());
    }
    for row in &plan.resources {
        if plan.str(row.source) != exact_plan_analysis::surface_record::SOURCE
            || exact_plan_analysis::surface_record::surface_name(plan, row) != Some(name)
        {
            return Err(format!(
                "Read the tvOS HUD from exactSurface({name:?}) instead of {}.",
                plan.str(row.source)
            )
            .into());
        }
    }
    if let Some(handler) = plan
        .handlers
        .iter()
        .find(|h| h.event != exact_plan::EventKind::Press)
    {
        return Err(format!(
            "tvOS cannot send {:?}. Use press on a button.",
            handler.event
        )
        .into());
    }
    if !plan.timers.is_empty() || !plan.routes.is_empty() {
        return Err(
            "Remove timers and routes from the tvOS HUD. Drive the score from the game record."
                .into(),
        );
    }
    if exact_core_plan::any_command(plan, |command, arity| {
        (command, arity) != ("postMessage", 2)
    }) {
        return Err(
            format!("Use postMessage(text, {name:?}) to send a command to the tvOS game.").into(),
        );
    }
    super::world::linked(&root(), app, &worlds)?;
    Ok((name, manifest))
}

fn session() -> Result<(PathBuf, PathBuf)> {
    let mut cargo = tool_command("cargo");
    cargo.env(
        "RUSTFLAGS",
        "--cfg exact_apple_world --cfg exact_core_product --cfg exact_core_dynamic",
    );
    let args = [
        "rustc",
        "--locked",
        "-p",
        "exact-apple-session",
        "--lib",
        "--crate-type",
        "staticlib",
        "--target",
        TARGET,
        "--message-format=json-render-diagnostics",
    ]
    .map(String::from);
    let messages = super::catalogue::run_recipe_command(&root(), cargo, "cargo", &args)?;
    let archive = super::core_archive::artifact_archive(&messages, "exact_apple_session")
        .ok_or("Cargo did not build the Apple session")?;
    let scene = messages
        .lines()
        .find_map(|line| {
            let row: serde_json::Value = serde_json::from_str(line).ok()?;
            if row["reason"] == "build-script-executed"
                && row["package_id"].as_str()?.contains("#exact-scene@")
            {
                Some(PathBuf::from(row["out_dir"].as_str()?))
            } else {
                None
            }
        })
        .ok_or("Cargo did not generate the scene headers")?;
    Ok((archive, scene))
}

pub fn build(app: &Path, out: &Path, plan: &Plan) -> Result<PathBuf> {
    let (name, manifest) = game(app, plan)?;
    let sdk = run(
        "xcrun",
        &strings(&["--sdk", "appletvsimulator", "--show-sdk-path"]),
    )?;
    fs::create_dir_all(out)?;
    let stage = tempfile::tempdir_in(out)?;
    let work = stage.path();
    let (archive, scene) = session()?;
    let (game, _) = super::build_target_world_archive_with_options(
        app,
        &Default::default(),
        TARGET,
        &out.join("world"),
        false,
        false,
    )?
    .ok_or(PANEL)?;
    fs::write(
        work.join("WorldSession.h"),
        super::world_session_header("exact_session_"),
    )?;
    let routing = format!(
        "import UIKit\nlet gameSurface = {name:?}\n\
         @MainActor func makeWorld(_ frame: CGRect) -> WorldView {{ WorldView(frame: frame) }}\n"
    );
    fs::write(work.join("Surface.swift"), routing)?;
    let bundle = work.join("Game.app");
    fs::create_dir(&bundle)?;
    fs::write(bundle.join("score.plan"), plan.encode())?;
    let mut info = plist::Value::from_file(root().join("trials/tvos/Info.plist"))
        .map_err(|e| e.to_string())?;
    let keys = info.as_dictionary_mut().ok_or("Invalid tvOS Info.plist")?;
    keys.insert("CFBundleIdentifier".into(), manifest.id.into());
    keys.insert("CFBundleName".into(), manifest.name.into());
    info.to_file_xml(bundle.join("Info.plist"))
        .map_err(|e| e.to_string())?;
    let mut args = strings(&[
        "--sdk",
        "appletvsimulator",
        "swiftc",
        "-parse-as-library",
        "-D",
        "GAME",
        "-target",
        "arm64-apple-tvos18.0-simulator",
        "-sdk",
        &sdk,
        "-I",
        &scene.to_string_lossy(),
        "-I",
        &work.to_string_lossy(),
        "-import-objc-header",
        "trials/tvos/Bridge.h",
        "trials/tvos/Remote.swift",
        "trials/tvos/Television.swift",
        "trials/tvos/GameWorld.swift",
        "apple/swift/Snapshot.swift",
        "apple/scene/SceneReads.swift",
        "apple/world/swift/WorldView.swift",
        "apple/world/swift/WorldGamepads.swift",
        "apple/world/swift/WorldAudio.swift",
        "-framework",
        "Security",
        "-framework",
        "MetalPerformanceShaders",
        "-Xlinker",
        "-dead_strip",
    ]);
    for path in [
        scene.join("Scene.swift"),
        work.join("Surface.swift"),
        game,
        archive,
    ] {
        args.push(path.display().to_string());
    }
    args.extend(["-o".into(), bundle.join("Score").display().to_string()]);
    run("xcrun", &args)?;
    run(
        "codesign",
        &[
            "--force".into(),
            "--sign".into(),
            "-".into(),
            bundle.display().to_string(),
        ],
    )?;
    let dest = out.join("Game.app");
    let previous = work.join("previous.app");
    if dest.exists() {
        if !dest.join("score.plan").is_file() {
            return Err(format!(
                "{} is not a tvOS game build. Choose another --out directory.",
                dest.display()
            )
            .into());
        }
        fs::rename(&dest, &previous)?;
    }
    if let Err(error) = fs::rename(bundle, &dest) {
        if previous.exists() {
            fs::rename(previous, &dest)?;
        }
        return Err(error.into());
    }
    Ok(dest)
}
