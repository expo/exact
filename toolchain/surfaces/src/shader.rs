//! The Rust types behind native shader canvases (LLP 1181).
use super::*;
use exact_plan::{NodesId, Plan};
use exact_shader_build::{Canvas, SHADER};

/// The crate that the build writes for the shader canvases, as Rust and as Cargo call it.
pub const SHADERS: &str = "exact_app_shaders";
pub const SHADERS_PACKAGE: &str = "exact-app-shaders";

/// Every canvas that draws a shader, with its name.
pub fn shader_canvases(plan: &Plan) -> impl Iterator<Item = (&str, NodesId)> {
    let nodes = (0..).map(NodesId).zip(plan.nodes.iter());
    nodes.filter_map(|(id, node)| {
        let name = plan.str(plan.surface(node.surface?).name);
        name.starts_with(SHADER).then_some((name, id))
    })
}

/// The first canvas of each name that draws a shader. A component that is used twice gives its
/// canvases one name, one WGSL file and the same argument names.
pub fn shaders(plan: &Plan) -> BTreeMap<&str, NodesId> {
    let mut canvases = BTreeMap::new();
    for (name, id) in shader_canvases(plan) {
        canvases.entry(name).or_insert(id);
    }
    canvases
}

/// The checked WGSL and argument declarations, in the order of the generated types.
#[derive(Default)]
pub struct Shaders(BTreeMap<String, (Canvas, String)>);

impl Shaders {
    pub fn read(
        plan: &Plan,
        app: &Path,
        mut check: impl FnMut(&str, &Canvas) -> Result<()>,
    ) -> Result<Self> {
        let mut types = BTreeMap::new();
        for (name, node) in shaders(plan) {
            let surface = plan.node(node).surface.expect("a shader canvas");
            let canvas =
                Canvas::read(plan, surface, app).map_err(|why| format!("shader: {why}"))?;
            check(name, &canvas)?;
            let shader = &canvas.shader;
            let args: String = (plan.surface(surface).args.iter())
                .map(|id| {
                    let name = plan.str(plan.surface_arg(id).name);
                    let member = shader.members.iter().find(|m| m.name == name);
                    let kind = match (name, member) {
                        ("src" | "alphaMode", _) => "string",
                        (_, Some(member)) if member.kind.starts_with("vec") => "list",
                        _ => "number",
                    };
                    format!("Arg::{kind}({name:?}).loose(), ")
                })
                .collect();
            types.insert(name.into(), (canvas, args));
        }
        Ok(Self(types))
    }

    /// Apple binds the clock alongside the authored arguments. The baker and the frame
    /// thread check the same list, including the host's private field.
    pub fn bind_clock(&mut self, calls: &mut Calls) {
        for (name, (_, args)) in &mut self.0 {
            args.push_str(r#"Arg::list("$clock"), "#);
            if let Some(rows) = calls.get_mut(name) {
                for mut row in std::mem::take(rows) {
                    row.push(("$clock".into(), "list".into()));
                    rows.insert(row);
                }
            }
        }
    }

    /// Leave the compiled shaders in the library and their source files out of the app.
    pub fn omit_sources(&self, bundle: &Path) -> Result<()> {
        for (canvas, _) in self.0.values() {
            let file = bundle.join(&canvas.src);
            if file.is_file() {
                fs::remove_file(&file).map_err(|e| format!("omit {}: {e}", file.display()))?;
            }
        }
        Ok(())
    }

    pub fn rows(&self) -> impl Iterator<Item = (String, String)> + '_ {
        self.0
            .keys()
            .enumerate()
            .map(|(i, name)| (name.clone(), format!("{SHADERS}::Shader{i}")))
    }

    pub fn write(&self, engine: &Path, out: &Path) -> Result<()> {
        let mut dependencies = toml::map::Map::new();
        for (name, dir) in [
            ("exact-gpu-shader", "gpu/shader"),
            ("exact-gpu-surface", "gpu/surface"),
        ] {
            dependencies.insert(name.into(), super::path_dependency(&engine.join(dir)));
        }
        let mut manifest = toml::toml! {
            [package]
            name = SHADERS_PACKAGE
            version = "0.1.0"
            edition = "2021"
            publish = false
        };
        manifest.insert("dependencies".into(), dependencies.into());
        let manifest = toml::to_string(&manifest).map_err(|e| e.to_string())?;
        let mut source = String::from(
            "//! The app's shader canvases, written by the native build.\n#![forbid(unsafe_code)]\nuse exact_gpu_shader::{pipeline, wgsl, Canvas, Shader};\nuse exact_gpu_surface::{Arg, Pipeline};\n",
        );
        let write = |file: &Path, text: &str| {
            std::fs::write(file, text).map_err(|e| format!("write {}: {e}", file.display()))
        };
        std::fs::create_dir_all(out.join("src")).map_err(|e| format!("{}: {e}", out.display()))?;
        for (index, (canvas, args)) in self.0.values().enumerate() {
            let shader = &canvas.shader;
            let members: Vec<_> = (shader.members.iter())
                .map(|m| (m.name.as_str(), m.kind, m.offset))
                .collect();
            // A refusal of the bake names the file.
            let file = format!("{index}/{}", canvas.src);
            let path = out.join("src").join(&file);
            let parent = path.parent().expect("a file under src");
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
            write(&path, &canvas.wgsl)?;
            write!(
                source,
                "
pub struct Uniforms{index};
impl Shader for Uniforms{index} {{
    const ARGS: &'static [Arg] = &[{args}];
    const PIPELINES: &'static [Pipeline] = &[pipeline(wgsl!({file:?}), {:?}, {})];
    const SIZE: usize = {};
    const MEMBERS: &'static [(&'static str, &'static str, usize)] = &{members:?};
}}
pub type Shader{index} = Canvas<Uniforms{index}>;
",
                shader.entry,
                shader.size > 0,
                shader.size,
            )
            .unwrap();
        }
        write(&out.join("Cargo.toml"), &manifest)?;
        write(&out.join("src/lib.rs"), &source)
    }
}
