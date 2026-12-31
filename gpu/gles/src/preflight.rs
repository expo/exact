//! What the executor or its driver does not do, refused by name with its fix before any GL call.
use crate::{GlesDevice, convert, limits::TARGETS, objects::Object};
use exact_gpu_device::*;
use exact_gpu_manifest::{
    binding_kind_compatible,
    gles::{Fact, GlesShader, Place, STORAGE_ROW, Slot},
    platform::BakedPlatformShader,
};
use std::{collections::BTreeMap, rc::Rc};

/// What a pipeline's draws bind and are held to.
pub(crate) struct Plan {
    /// What the units of both stages hold.
    pub slots: Vec<Slot>,
    /// The facts of each stage that has some, with the block's binding point.
    pub facts: Vec<(u32, Vec<Fact>)>,
    /// The least bytes of each buffer that a stage reads.
    minimums: BTreeMap<Place, u64>,
    /// The vertex stage reads the number of its vertex, which a base vertex counts into.
    pub counts: bool,
}

/// A pipeline of the frame, with its vertex and fragment text.
pub(crate) type Planned = (Rc<Plan>, [String; 2]);

#[derive(Default)]
struct Pass {
    plan: Option<Rc<Plan>>,
    /// The size that each vertex slot was bound with.
    vertices: BTreeMap<u32, u64>,
    /// The bytes of an index and of the bound slice.
    index: (u64, u64),
    /// The vertices and the instances that the bound slices hold, once they, the groups and
    /// the pipeline have been checked together.
    held: Option<[u64; 2]>,
}

pub(crate) struct Preflight<'a> {
    device: &'a GlesDevice,
    frame: &'a Frame,
    modules: BTreeMap<u32, Rc<BakedPlatformShader>>,
    /// Whether each sampler that the frame makes filters without comparing.
    samplers: BTreeMap<u32, bool>,
    pub planned: BTreeMap<u32, Planned>,
    pass: Pass,
}

fn require(yes: bool, reason: impl std::fmt::Display) -> Result<(), String> {
    match yes {
        true => Ok(()),
        false => Err(format!("OpenGL ES {reason}")),
    }
}

/// Whether a sampler filters without comparing.
pub(crate) fn filters(desc: &SamplerDesc) -> bool {
    let linear = [desc.min, desc.mag, desc.mipmap].contains(&Filter::Linear);
    linear && desc.compare.is_none()
}

/// Refuses a base vertex that needs the driver's own draw from one, when it has none. The others
/// go to the offsets of the vertex buffers.
fn base_vertex(base: i32, counts: bool, driver: bool) -> Result<(), String> {
    let why = match base {
        0 => return Ok(()),
        ..0 => "the base vertex is negative",
        _ if counts => "the shader reads the number of a vertex drawn from a base",
        _ => return Ok(()),
    };
    require(
        driver,
        format_args!(
            "GL_EXT_draw_elements_base_vertex is missing, and {why}; fix: use the Vulkan device"
        ),
    )
}

/// Refuses a picture that is larger than the driver's signed count of bytes.
fn readback(size: Size) -> Result<(), String> {
    require(
        u64::from(size.width) * u64::from(size.height) * 4 <= i32::MAX as u64,
        "reads back at most 2147483647 bytes; fix: draw into a smaller texture",
    )
}

const EMPTY: &str = "#version 310 es\nprecision highp float;\nvoid main() {}\n";

impl<'a> Preflight<'a> {
    pub fn new(device: &'a GlesDevice, frame: &'a Frame) -> Self {
        Self {
            device,
            frame,
            modules: BTreeMap::new(),
            samplers: BTreeMap::new(),
            planned: BTreeMap::new(),
            pass: Pass::default(),
        }
    }

    fn live(&self, kind: Kind, index: u32) -> Option<&'a Object> {
        self.device.objects.get(&(kind as u32, index))
    }

    fn texture(&self, desc: &TextureDesc) -> Result<(), String> {
        let limits = &self.device.cx.limits;
        let Size { width, height } = desc.size;
        require(
            desc.samples == SampleCount::One && desc.shape() != TextureShape::Volume,
            "texture of several samples or a volume; fix: use one sample and layers",
        )?;
        require(
            width.max(height) <= limits.side && desc.layers <= limits.layers,
            format_args!(
                "texture above {} pixels a side or {} layers; fix: use a smaller one",
                limits.side, limits.layers
            ),
        )?;
        let known = TextureUsage::COPY_SRC
            | TextureUsage::COPY_DST
            | TextureUsage::TEXTURE_BINDING
            | TextureUsage::RENDER_ATTACHMENT;
        require(
            desc.usage.0 & !known.0 == 0 && convert::format(desc.format).is_some(),
            format_args!(
                "texture of {:?} with usage {:#x}; fix: use RGBA8, R8, Rgba16Float or Depth32Float that is drawn into, read or copied",
                desc.format, desc.usage.0
            ),
        )?;
        match desc.usage.contains(TextureUsage::RENDER_ATTACHMENT) {
            true => self.target(desc.format),
            false => Ok(()),
        }
    }

    /// Refuses a format that no pass can draw into.
    fn target(&self, format: Format) -> Result<(), String> {
        require(
            convert::format(format).is_some(),
            format_args!(
                "draws into no {format:?}; fix: use RGBA8, R8, Rgba16Float or Depth32Float"
            ),
        )?;
        require(
            format != Format::Rgba16Float || self.device.cx.limits.half_targets,
            "GL_EXT_color_buffer_half_float is missing, and the picture is drawn in Rgba16Float; fix: use the Vulkan device",
        )
    }

    fn buffer(&self, desc: &BufferDesc) -> Result<(), String> {
        let texels = u64::from(STORAGE_ROW) * u64::from(self.device.cx.limits.side) * 16;
        // The store is rounded up to whole texels, and a 32-bit driver takes its size as signed.
        let whole = i32::MAX as u64 & !15;
        let most = match desc.usage.contains(BufferUsage::STORAGE) {
            true => texels.min(whole),
            false => whole,
        };
        require(
            desc.usage.0 & BufferUsage::INDIRECT.0 == 0,
            "buffer of draw arguments; fix: draw with counts in the commands",
        )?;
        require(
            desc.size <= most,
            format_args!("buffer above {most} bytes; fix: use a smaller one"),
        )
    }

    fn group(&self, layout: &[BindingLayout], entries: &[Binding]) -> Result<(), String> {
        let limits = &self.device.cx.limits;
        for entry in entries {
            let BindingResource::Buffer(_, offset, size) = entry.resource else {
                continue;
            };
            let kind = layout.iter().find(|l| l.binding == entry.binding);
            let binding = entry.binding;
            match kind.ok_or("validated binding")?.kind {
                BindingKind::Uniform => {
                    require(
                        offset % limits.block_step == 0,
                        format_args!(
                            "binding {binding} starts at byte {offset} of a uniform buffer; fix: start at a multiple of {}",
                            limits.block_step
                        ),
                    )?;
                    require(
                        size <= limits.block_bytes,
                        format_args!(
                            "binding {binding} has {size} uniform bytes, and GL_MAX_UNIFORM_BLOCK_SIZE is {}; fix: bind fewer",
                            limits.block_bytes
                        ),
                    )?;
                }
                _ => require(
                    offset == 0,
                    format_args!(
                        "binding {binding} starts inside a storage buffer; fix: use a buffer of its own"
                    ),
                )?,
            }
        }
        Ok(())
    }

    fn pipeline(
        &self,
        desc: &PipelineDesc,
        view: &ValidationView<'_, '_>,
    ) -> Result<Planned, String> {
        let limits = &self.device.cx.limits;
        require(
            desc.samples == SampleCount::One && desc.targets.len() <= TARGETS,
            "pipeline of several samples or above 4 targets; fix: use one sample and fewer targets",
        )?;
        let same = |pair: &[ColorTarget]| {
            (&pair[0].blend, pair[0].write_mask) == (&pair[1].blend, pair[1].write_mask)
        };
        require(
            desc.targets.windows(2).all(same),
            "pipeline that blends its targets apart; fix: give them one blend and mask",
        )?;
        let targets = desc.targets.iter().map(|target| target.format);
        for format in targets.chain(desc.depth.as_ref().map(|depth| depth.format)) {
            self.target(format)?;
        }
        let attributes = desc.vertices.iter().flat_map(|vertex| &vertex.attributes);
        let fit = |a: &VertexAttribute| {
            a.location < limits.attributes && a.offset <= limits.attribute_offset
        };
        require(
            desc.vertices.len() <= limits.vertex_buffers as usize
                && desc.vertices.iter().all(|v| v.stride <= limits.stride)
                && attributes.clone().all(fit),
            format_args!(
                "vertex layout above {} attributes, {} buffers, a stride of {} or an offset of {}; fix: pack the vertex",
                limits.attributes, limits.vertex_buffers, limits.stride, limits.attribute_offset
            ),
        )?;
        let shader = match self.modules.get(&desc.shader.index) {
            Some(made) => made,
            None => match self.live(Kind::ShaderModule, desc.shader.index) {
                Some(Object::Shader(shader)) => shader,
                _ => unreachable!("validated shader module"),
            },
        };
        let groups = view.layout(&desc.layout)?;
        let mut plan = Plan {
            slots: vec![],
            facts: vec![],
            minimums: BTreeMap::new(),
            counts: false,
        };
        let mut texts = [String::new(), EMPTY.into()];
        let stages = [
            (Stages::Vertex, Some(desc.vertex_entry), &desc.vertices[..]),
            (Stages::Fragment, desc.fragment_entry, &[]),
        ];
        for ((stage, name, layouts), text) in stages.into_iter().zip(&mut texts) {
            let Some(name) = name else { continue };
            let (entry, artifact) = shader.artifact(stage, arena(self.frame, name)?, layouts)?;
            for b in &entry.bindings {
                let entries = groups
                    .get(b.group as usize)
                    .map(|group| view.bindings(group));
                let entries = entries.transpose()?.unwrap_or_default();
                let bound = entries.iter().find(|e| e.binding == b.binding);
                require(
                    bound.is_some_and(|e| {
                        binding_kind_compatible(e.kind, b.kind)
                            && (e.visibility == stage || e.visibility == Stages::VertexFragment)
                    }),
                    format_args!(
                        "layout differs from `{}` at group {} binding {}; fix: match the shader's kind and stage",
                        entry.name, b.group, b.binding
                    ),
                )?;
                if matches!(b.kind, BindingKind::Uniform | BindingKind::StorageRead) {
                    let least = plan.minimums.entry((b.group, b.binding)).or_default();
                    *least = b.min_binding_size.max(*least);
                }
            }
            let GlesShader { glsl, slots, facts } = GlesShader::decode(stage, artifact)?;
            if let Some(unit) = slots.iter().find_map(|slot| match slot {
                Slot::Facts(unit) => Some(*unit),
                _ => None,
            }) {
                plan.facts.push((unit, facts));
            }
            plan.slots.extend(slots);
            plan.counts |= stage == Stages::Vertex && glsl.contains("gl_VertexID");
            *text = glsl;
        }
        Ok((Rc::new(plan), texts))
    }

    /// Checks what a draw reads, and gives how many vertices and instances it holds.
    fn held(&self, plan: &Plan, view: &ValidationView<'_, '_>) -> Result<[u64; 2], String> {
        let bound = |(group, binding): Place| {
            let entries = view.group(group)?.iter();
            let mut found = entries.filter(|entry| entry.binding == binding);
            Ok::<_, String>(&found.next().expect("the layout has the binding").resource)
        };
        for (&(group, binding), &least) in &plan.minimums {
            let BindingResource::Buffer(_, _, size) = *bound((group, binding))? else {
                unreachable!("validated buffer")
            };
            require(
                size >= least,
                format_args!(
                    "group {group} binding {binding} has {size} bytes, and the shader reads {least}; fix: bind at least those"
                ),
            )?;
        }
        for slot in &plan.slots {
            let Slot::Texture(_, texture, Some(sampler)) = *slot else {
                continue;
            };
            let (&BindingResource::Texture(texture), &BindingResource::Sampler(sampler)) =
                (bound(texture)?, bound(sampler)?)
            else {
                unreachable!("validated texture and sampler")
            };
            let filters = self.samplers.get(&sampler.index).copied();
            let filters =
                filters.unwrap_or_else(|| match self.live(Kind::Sampler, sampler.index) {
                    Some(Object::Sampler(sampler)) => sampler.filters,
                    _ => unreachable!("validated sampler"),
                });
            require(
                !filters || !view.attachment(&texture)?.format.is_depth(),
                "filters no depth texture without comparing; fix: use a nearest sampler",
            )?;
        }
        let (_, desc) = view.drawing();
        let mut held = [u64::MAX; 2];
        for (slot, layout) in (0..).zip(&desc.vertices) {
            let size = self.pass.vertices.get(&slot).copied().unwrap_or_default();
            let held = &mut held[usize::from(layout.step == VertexStep::Instance)];
            for a in &layout.attributes {
                // An element ends after its last attribute, which the slice must reach.
                let room = size.checked_sub(a.offset + convert::vertex_bytes(a.format));
                let count = match (room, layout.stride) {
                    (None, _) => 0,
                    (_, 0) => u64::MAX,
                    (Some(room), stride) => room / stride + 1,
                };
                *held = count.min(*held);
            }
        }
        Ok(held)
    }

    fn draw(
        &mut self,
        view: &ValidationView<'_, '_>,
        elements: &Span,
        base: Option<i32>,
        instances: &Span,
    ) -> Result<(), String> {
        let plan = self.pass.plan.as_ref().expect("validated pipeline");
        let [vertices, held] = match self.pass.held {
            Some(held) => held,
            None => *self.pass.held.insert(self.held(plan, view)?),
        };
        if elements.start == elements.end || instances.start == instances.end {
            return Ok(());
        }
        require(
            elements.end.max(instances.end - instances.start) <= i32::MAX as u32,
            "draw above 2147483647 vertices or instances; fix: draw fewer",
        )?;
        let most = match base {
            Some(_) => self.pass.index.1 / self.pass.index.0,
            None => vertices,
        };
        require(
            u64::from(elements.end) <= most && u64::from(instances.end) <= held,
            "draw reads past a bound vertex or index slice; fix: bind more or draw fewer",
        )?;
        let base = base.unwrap_or_default();
        require(
            base <= 0 || (base as u64) < vertices,
            "draw starts past a bound vertex slice; fix: bind more or lower the base vertex",
        )?;
        base_vertex(base, plan.counts, self.device.cx.draws_from_base_vertex())
    }

    pub fn command(&mut self, c: &Command, view: ValidationView<'_, '_>) -> Result<(), String> {
        use Command::*;
        match c {
            CreateBuffer(_, desc) => self.buffer(desc),
            CreateTexture(_, desc) | CreateMipTexture(_, desc, _) => self.texture(desc),
            CreateSampler(h, desc) | CreateAnisotropicSampler(h, desc, _) => {
                self.samplers.insert(h.index, filters(desc));
                Ok(())
            }
            CreateShaderModule(..) => {
                Err("OpenGL ES compiles no WGSL; fix: bake the shaders for `gles`".into())
            }
            CreateBakedShaderModule(h, key, _) => {
                let shader = self.device.shaders.get(key);
                let shader = shader.ok_or("unregistered shader key; fix: register its bake")?;
                self.modules.insert(h.index, shader.clone());
                Ok(())
            }
            CreateBindGroupLayout(_, entries) => {
                use BindingKind::*;
                let other = entries.iter().find(|entry| {
                    !matches!(
                        entry.kind,
                        Uniform
                            | StorageRead
                            | Texture
                            | TextureUnfilterable
                            | TextureArray
                            | TextureArrayUnfilterable
                            | DepthTexture
                            | Sampler
                            | ComparisonSampler
                    )
                });
                match other {
                    Some(BindingLayout { binding, kind, .. }) => Err(format!(
                        "OpenGL ES binding {binding} is a {kind:?}; fix: read buffers and flat or layered textures"
                    )),
                    None => Ok(()),
                }
            }
            CreateBindGroup(_, layout, entries) => self.group(view.bindings(layout)?, entries),
            CreateRenderPipeline(h, desc) => {
                let planned = self.pipeline(desc, &view)?;
                self.planned.insert(h.index, planned);
                Ok(())
            }
            WriteTexture(h, _, _, pitch, _) | WriteTextureMip(h, _, _, pitch, ..) => {
                let bytes = view.texture(h)?.format.bytes_per_pixel();
                require(
                    pitch % bytes == 0,
                    "texture rows that start inside a pixel; fix: use a pitch of whole pixels",
                )
            }
            CopyTexture { source, .. } => require(
                matches!(
                    view.texture(source)?.format,
                    Format::Rgba8Unorm | Format::R8Unorm
                ),
                "CopyTexture needs linear RGBA8 or R8; fix: copy a linear eight-bit color texture",
            ),
            ReadTexture { texture, .. } => {
                let desc = view.texture(texture)?;
                require(
                    matches!(
                        desc.format,
                        Format::R8Unorm | Format::Rgba8Unorm | Format::Rgba8UnormSrgb
                    ),
                    "reads back only R8 and RGBA8; fix: draw the picture into an RGBA8 texture",
                )?;
                readback(desc.size)
            }
            BeginRenderPass(desc) => {
                self.pass = Pass::default();
                require(
                    !desc.colors.is_empty() || desc.depth.is_some(),
                    "pass with no attachment; fix: attach color or depth",
                )?;
                let resolves = desc.colors.iter().any(|color| color.resolve.is_some());
                require(
                    desc.colors.len() <= TARGETS && !resolves,
                    "pass that resolves samples or has more than 4 targets; fix: use one sample and fewer targets",
                )
            }
            SetPipeline(h) => {
                let live = || match self.live(Kind::RenderPipeline, h.index) {
                    Some(Object::Pipeline(pipeline)) => pipeline.plan.clone(),
                    _ => unreachable!("validated pipeline"),
                };
                let made = self.planned.get(&h.index).map(|(plan, _)| plan.clone());
                self.pass.plan = Some(made.unwrap_or_else(live));
                self.pass.held = None;
                Ok(())
            }
            SetBindGroup(..) => {
                self.pass.held = None;
                Ok(())
            }
            SetVertexBuffer(slot, _, _, size) => {
                self.pass.vertices.insert(*slot, *size);
                self.pass.held = None;
                Ok(())
            }
            SetIndexBuffer(_, format, _, size) => {
                self.pass.index = (convert::index(*format).1, *size);
                Ok(())
            }
            SetViewport(v) => require(
                [v.x, v.y, v.width, v.height]
                    .iter()
                    .all(|side| side.value().fract() == 0.0 && side.value().abs() <= 65_536.0),
                "viewport between pixels; fix: use whole ones",
            ),
            Draw(vertices, instances) => self.draw(&view, vertices, None, instances),
            DrawIndexed(indices, base, instances) => {
                self.draw(&view, indices, Some(*base), instances)
            }
            #[cfg(target_os = "android")]
            Present {
                target: PresentTarget::Surface { texture, .. },
            } => require(
                view.texture(texture)?.format == Format::Rgba8Unorm,
                "Android window needs Rgba8Unorm; fix: draw into an Rgba8Unorm texture",
            ),
            CreateTextureView(..)
            | CreatePipelineLayout(..)
            | Destroy(..)
            | WriteBuffer { .. }
            | EndRenderPass
            | SetScissor(..)
            | SetBlendConstant(..)
            | Present {
                target: PresentTarget::SharedTexture(_),
            } => Ok(()),
            other => {
                let other = format!("{other:?}");
                let name = other.split(['(', ' ']).next().unwrap_or_default();
                Err(format!(
                    "OpenGL ES device has no {name}; fix: use the Vulkan device"
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_past_a_signed_count_of_bytes_is_not_read_back() {
        let side = |side| Size {
            width: side,
            height: side,
        };
        assert_eq!(readback(side(16_384)), Ok(()));
        // 2^31 and 2^32 bytes.
        for size in [
            Size {
                width: 32_768,
                height: 16_384,
            },
            side(32_768),
        ] {
            assert!(readback(size).unwrap_err().contains("; fix: "));
        }
    }

    #[test]
    fn a_base_vertex_that_the_driver_must_add_is_refused_with_its_reason() {
        for (base, counts, why) in [
            (-1, false, "the base vertex is negative"),
            (-1, true, "the base vertex is negative"),
            (1, true, "the shader reads the number of a vertex"),
        ] {
            let refused = base_vertex(base, counts, false).unwrap_err();
            assert!(refused.contains(why), "{refused}");
            assert_eq!(base_vertex(base, counts, true), Ok(()));
        }
        for (base, counts) in [(0, true), (0, false), (1, false)] {
            assert_eq!(base_vertex(base, counts, false), Ok(()));
        }
    }
}
