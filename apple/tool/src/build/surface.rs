//! The Swift side of the canvases that an app's own Rust type draws (LLP 1009).
use super::core_archive::artifacts;
use super::*;
pub use exact_surface_build::{canvas_refusals, has_drawer, hears_surfaces};
use exact_surface_build::{cargo, path_dependency};
pub(super) use exact_surface_build::{
    crate_name, dependency, drawer, engine, package, package_name, patches, refresh_lock,
    shader_file, Rows, APP_LOCK,
};
use exact_surface_build::{Calls, Target};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::process::{Command, Stdio};

use exact_surface_build::shader::{shader_canvases, Shaders};

pub fn has_shader(plan: &exact_plan::Plan) -> bool {
    shader_canvases(plan).next().is_some()
}

/// A shader canvas supplies its own generated surface even without a manifest row.
pub fn draws_with_gpu(manifest: &contract::Manifest, plan: &exact_plan::Plan) -> bool {
    manifest.draws_in_rust() || has_shader(plan)
}

/// Check the same files and uniforms for both Apple products before selecting a link unit.
pub fn apple_shaders(
    plan: &exact_plan::Plan,
    app: &Path,
    standalone: bool,
) -> std::result::Result<Shaders, String> {
    for (name, node) in shader_canvases(plan) {
        if !standalone || app.join("delivery.json").is_file() {
            return Err(format!("{name} needs a standalone Apple build without signed updates. Remove delivery.json or use a gradient."));
        }
        if exact_shader_build::read_from_two_places(plan, node.0 as usize, name) {
            return Err(format!("{name}: {}", exact_shader_build::ONE_PLACE));
        }
    }
    Shaders::read(plan, app, |name, canvas| {
        if canvas.shader.members.iter().any(|m| m.name == "time") {
            return Err(format!(
                "{name}: iOS and macOS draw still shaders only. Remove the time uniform from {} or use a still image.",
                canvas.src
            ));
        }
        Ok(())
    })
}

impl Given {
    pub fn omit_shader_sources(&self, bundle: &Path) -> std::result::Result<(), String> {
        self.shaders.omit_sources(bundle)
    }

    pub fn read_shaders(
        &mut self,
        plan: &exact_plan::Plan,
        app: &Path,
        standalone: bool,
    ) -> std::result::Result<(), String> {
        self.shaders = apple_shaders(plan, app, standalone)?;
        Ok(())
    }
}

mod linux;
mod web;
pub use linux::library as linux_library;
pub use web::{module as web_module, repairs, Module as WebModule};

/// A Swift function that tells an app's own surface from a game's, by its name.
pub fn drawn_selector(rows: &Rows) -> String {
    let drawn = rows.iter().filter(|(_, row)| drawer(row).is_some());
    let names: Vec<_> = drawn.map(|(name, _)| name).collect();
    if names.is_empty() {
        return String::new();
    }
    format!("func drawsSurface(_ name: String?) -> Bool {{ {names:?}.contains(name) }}\n")
}

/// What a plan passes to the surfaces: the arguments of each canvas, and the app's fonts.
#[derive(Default)]
pub struct Given {
    pub(super) capture: bool,
    pub(super) shaders: Shaders,
    calls: Calls,
    /// Values of `exact_apple_world::surface::Face` in Rust.
    fonts: String,
}

pub fn given(plan: &exact_plan::Plan, map: &contract::SourceMap) -> Given {
    Given {
        calls: map.surface_calls(plan),
        shaders: Shaders::default(),
        capture: exact_core_plan::uses_canvas_capture(plan),
        fonts: fonts(plan),
    }
}

pub fn capture_folders(
    plan: &exact_plan::Plan,
    config: &serde_json::Value,
    rows: &Rows,
) -> std::result::Result<Option<Vec<String>>, String> {
    use exact_surface_build::capture::{check, Drawing};
    check(plan, config, Drawing::Surfaces(rows)).map_err(|why| why.message)
}

pub const CAPTURE_HEADER: &str = include_str!("../../../world/include/exact_world_capture.h");

/// Use the image loader's app roots and send capture events through each host's native input.
pub fn capture_links(folders: &[String], mac: bool) -> String {
    let paths: Vec<_> = folders.iter().map(|folder| folder.as_bytes()).collect();
    let (root, post) = if mac {
        (
            "(Bundle.main.bundleIdentifier ?? \"\", NSTemporaryDirectory())",
            r#"
    guard !retired, let session, let snapshot, let node = snapshot.node(id) else { return }
    let target = ExactSceneTarget(revision: snapshot.header.revision, node: id, generation: node.generation)
    _ = postAppNativeEvent(session, target, SceneNativeEvent.capture.rawValue, value, snapshot)
    take()"#,
        )
    } else {
        (
            "nil",
            r#"
    guard let target = snapshot?.nativeTarget(id) else { return }
    nativeInput(target, .capture, value: value)"#,
        )
    };
    format!(
        r#"
extension SessionView {{
  static let captureFiles = ExactAppFiles(home: NSHomeDirectory(), mac: {root})
  static let captureFolders: [[UInt8]] = {paths:?}
  func capturedCanvas(_ id: UInt32, _ value: String) {{{post}
  }}
}}
"#
    )
}

fn fonts(plan: &exact_plan::Plan) -> String {
    let mut out = String::new();
    for family in &plan.families {
        for face in family.faces.iter().map(|id| plan.face(id)) {
            let (family, source) = (plan.str(family.name), plan.str(face.source).trim());
            let (weights, italic) = ([face.weight, face.weight_max], face.italic);
            writeln!(out, "    exact_apple_world::surface::Face {{ family: {family:?}, source: {source:?}, weights: {weights:?}, italic: {italic} }},").unwrap();
        }
    }
    out
}

pub(super) fn header() -> &'static str {
    include_str!("../../../world/include/exact_world_surface.h")
}

/// Members of `SessionView` that `SurfaceView.swift` needs. `ready` says when the session takes
/// an event, and `post` sends one.
pub fn swift_hooks(base: &str, shaders: bool, events: bool, ready: &str, post: &str) -> String {
    let picture = if shaders {
        format!(
            "static let shaderPrefix = {:?}\n{}",
            exact_shader_build::SHADER,
            include_str!("../../../surface/swift/Shader.swift")
        )
    } else {
        r#"struct ShaderPicture {
    var scale: CGFloat { 1 }
    static func matches(_: String) -> Bool { false }
    func bind(_: SurfaceView, _: UnsafePointer<UInt8>, _: Int) {}
    func failed(_: SurfaceView, _: String) {}
  }"#
        .to_owned()
    };
    let post = if events {
        format!("\n    let kind: SceneNativeEvent = failed ? .imageerror : .message{post}")
    } else {
        String::new()
    };
    format!(
        "  typealias SurfaceBase = {base}
  {picture}
  var takesSurfaceEvents: Bool {{ {ready} }}
  func postSurfaceEvent(_ id: UInt32, _ value: String, failed: Bool = false) {{{post}}}
"
    )
}

/// The file in the world table's crate that lists the app's fonts.
pub(super) const FONTS: &str = "surface-fonts.rs";

/// Bakes the surfaces of the world table in `crate_dir`, which also includes the app's fonts.
/// `target` is the name that a world's `bake_shaders` takes.
pub(super) fn bake(
    root: &Path,
    (rows, given): (&Rows, &Given),
    dirs: &BTreeMap<String, PathBuf>,
    lock: Option<&Path>,
    target: &str,
    crate_dir: &Path,
) -> Result<Vec<Vec<u8>>> {
    let target = if target == web::TARGET {
        Target::Web
    } else {
        Target::Metal(match target {
            "ios" => "Ios",
            "ios-sim" => "IosSimulator",
            _ => "MacOs",
        })
    };
    if has_drawer(rows) && !matches!(target, Target::Web) {
        let fonts = format!("&[\n{}]\n", given.fonts);
        fs::write(crate_dir.join(FONTS), fonts)?;
    }
    Ok(exact_surface_build::bake(
        root,
        (rows, &given.calls),
        dirs,
        lock,
        target,
        (crate_dir, &crate_dir.join("bake-target")),
    )?)
}

/// The file of `package` that ends in `extension`, where Cargo's messages say it wrote it.
fn built(messages: &[u8], package: &str, extension: &str) -> Option<PathBuf> {
    let messages = String::from_utf8_lossy(messages);
    artifacts(&messages, &package.replace('-', "_"))
        .filter_map(|row| {
            let mut files = row["filenames"]
                .as_array()?
                .iter()
                .filter_map(|f| f.as_str());
            files.find(|f| f.ends_with(extension)).map(PathBuf::from)
        })
        .last()
}

/// The files that Cargo's record of a build lists, where a space in a name has a backslash.
fn sources(record: &str) -> impl Iterator<Item = PathBuf> + '_ {
    let files = record.split_once(": ").map_or("", |(_, files)| files);
    let files = files.trim_end().replace("\\ ", "\0");
    let files: Vec<_> = files.split(' ').map(|f| f.replace('\0', " ")).collect();
    files
        .into_iter()
        .filter(|f| !f.is_empty())
        .map(PathBuf::from)
}

#[cfg(test)]
#[path = "surface_tests.rs"]
mod tests;
