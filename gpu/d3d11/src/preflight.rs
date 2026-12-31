//! What the executor does not do, refused by name with its fix before any native call.
use crate::{D3d11Device, convert, objects};
use exact_gpu_device::*;
use exact_gpu_manifest::dxil::BakedDxilShader;
use std::{collections::BTreeMap, rc::Rc};

/// `D3D11_REQ_CONSTANT_BUFFER_ELEMENT_COUNT` elements of 16 bytes, and the largest texture side.
const CONSTANTS: u64 = 65_536;
const SIDE: u32 = windows::Win32::Graphics::Direct3D11::D3D11_REQ_TEXTURE2D_U_OR_V_DIMENSION;
const BUFFER: u64 = 128 << 20;

pub(crate) struct Preflight<'a> {
    device: &'a D3d11Device,
    frame: &'a Frame,
    /// The shader modules that the frame makes.
    modules: BTreeMap<u32, Rc<BakedDxilShader>>,
    /// How many vertex buffers the pipeline of the pass has, once it is set, and whether its shader
    /// [`objects::counts`].
    set: Option<(usize, bool)>,
    /// The same of each pipeline that the frame makes.
    pipelines: BTreeMap<u32, (usize, bool)>,
}

fn require(yes: bool, reason: &str) -> Result<(), String> {
    match yes {
        true => Ok(()),
        false => Err(format!("Direct3D 11 {reason}")),
    }
}

impl<'a> Preflight<'a> {
    pub fn new(device: &'a D3d11Device, frame: &'a Frame) -> Self {
        Self {
            device,
            frame,
            modules: BTreeMap::new(),
            set: None,
            pipelines: BTreeMap::new(),
        }
    }

    fn module(&self, index: u32) -> Rc<BakedDxilShader> {
        if let Some(module) = self.modules.get(&index) {
            return module.clone();
        }
        let key = (Kind::ShaderModule as u32, index);
        match self.device.objects.get(&key) {
            Some(objects::Object::Shader(shader)) => shader.clone(),
            _ => unreachable!("validated shader module"),
        }
    }

    pub fn command(&mut self, c: &Command, _: ValidationView<'_, '_>) -> Result<(), String> {
        use Command::*;
        match c {
            CreateBuffer(_, desc) => {
                let kinds = [BufferUsage::UNIFORM, BufferUsage::VERTEX];
                let [constants, vertices] = kinds.map(|kind| desc.usage.contains(kind));
                let other = !(kinds[0] | kinds[1] | BufferUsage::COPY_DST).0;
                require(
                    constants != vertices && desc.usage.0 & other == 0,
                    "buffer for other than constants or vertices alone; fix: use one buffer for each",
                )?;
                let most = if constants { CONSTANTS } else { BUFFER };
                require(
                    (1..=most).contains(&desc.size) && (vertices || desc.size % 16 == 0),
                    "buffer size; fix: use at most 64 KiB of constants in steps of 16 bytes, or 128 MiB of vertices",
                )
            }
            CreateTexture(_, desc) => {
                let Size { width, height } = desc.size;
                let flat = desc.samples == SampleCount::One && desc.shape() == TextureShape::D2;
                require(
                    flat && width.max(height) <= SIDE,
                    "texture of several samples or layers, or above 16,384 pixels a side; fix: use a flat one",
                )?;
                let other = !(TextureUsage::COPY_SRC
                    | TextureUsage::COPY_DST
                    | TextureUsage::TEXTURE_BINDING
                    | TextureUsage::RENDER_ATTACHMENT)
                    .0;
                require(
                    desc.usage.0 & other == 0 && convert::format(desc.format).is_some(),
                    "texture format or usage; fix: use a colour format that is drawn into, read or copied",
                )
            }
            CreateSampler(_, desc) => require(
                desc.compare.is_none(),
                "sampler that compares; fix: compare in the shader",
            ),
            CreateBakedShaderModule(handle, key, requires) => {
                require(requires.0 == 0, "shader that requires a capability")?;
                let shader = self.device.shaders.get(key);
                let shader = shader.ok_or("unregistered shader key; fix: register its bake")?;
                self.modules.insert(handle.index, shader.clone());
                Ok(())
            }
            CreateBindGroupLayout(_, entries) => {
                let reads = |entry: &BindingLayout| match entry.kind {
                    BindingKind::Uniform => entry.binding < 14,
                    BindingKind::Texture | BindingKind::TextureUnfilterable => {
                        entry.visibility == Stages::Fragment && entry.binding < 128
                    }
                    BindingKind::Sampler => {
                        entry.visibility == Stages::Fragment && entry.binding < 16
                    }
                    _ => false,
                };
                require(
                    entries.iter().all(reads),
                    "binding; fix: bind constants, or textures and samplers that the fragment stage reads",
                )
            }
            CreateBindGroup(_, _, entries) => {
                let whole = |entry: &Binding| !matches!(entry.resource, BindingResource::Buffer(_, offset, _) if offset > 0);
                require(
                    entries.iter().all(whole),
                    "constants from the middle of a buffer; fix: use a buffer of their own",
                )
            }
            CreatePipelineLayout(_, groups) => require(
                groups.len() <= 1,
                "layout of several groups; fix: use group 0",
            ),
            CreateRenderPipeline(handle, desc) => {
                let flat = desc.depth.is_none() && desc.samples == SampleCount::One;
                require(
                    flat && desc.targets.len() == 1,
                    "pipeline with a depth test, several samples or other than one target",
                )?;
                let shader = self.module(desc.shader.index);
                let [vertex, _] = objects::entries(&shader, self.frame, desc)?;
                let counts = objects::counts(&shader.containers[vertex]);
                let made = (desc.vertices.len(), counts);
                self.pipelines.insert(handle.index, made);
                Ok(())
            }
            BeginRenderPass(desc) => {
                self.set = None;
                let resolves = desc.colors.iter().any(|color| color.resolve.is_some());
                require(
                    desc.colors.len() == 1 && desc.depth.is_none() && !resolves,
                    "pass with other than one colour target",
                )
            }
            SetPipeline(handle) => {
                let key = (Kind::RenderPipeline as u32, handle.index);
                let live = || match self.device.objects.get(&key) {
                    Some(objects::Object::Pipeline(it)) => (it.strides.len(), it.counts),
                    _ => unreachable!("validated pipeline"),
                };
                let made = self.pipelines.get(&handle.index).copied();
                self.set = Some(made.unwrap_or_else(live));
                Ok(())
            }
            // The call takes the stride, which the pipeline has.
            SetVertexBuffer(slot, ..) => require(
                self.set.is_some_and(|(slots, _)| (*slot as usize) < slots),
                "vertex buffer without a pipeline that reads it; fix: set the pipeline first",
            ),
            Draw(vertices, instances) => require(
                vertices.start == 0
                    && (instances.start == 0 || self.set.is_some_and(|(_, counts)| !counts)),
                "draw from other than the first vertex or instance, which the shader's index would not count; fix: offset the vertex buffer",
            ),
            Present { target } => require(
                matches!(target, PresentTarget::Surface { .. }),
                "present to other than a surface",
            ),
            CreateTextureView(..)
            | Destroy(..)
            | WriteBuffer { .. }
            | WriteTexture(..)
            | CopyTexture { .. }
            | ReadTexture { .. }
            | EndRenderPass
            | SetBindGroup(..)
            | SetBlendConstant(..)
            | SetViewport(..)
            | SetScissor(..) => Ok(()),
            other => Err(format!(
                "Direct3D 11 draws flat pages and has no {other:?}; fix: use the Vulkan device"
            )),
        }
    }
}
