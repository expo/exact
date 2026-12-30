//! The native objects behind handles.
use crate::{
    GlesDevice, convert,
    ffi::{self, Name, gl},
    preflight::{Plan, Planned, filters},
};
use exact_gpu_device::*;
use exact_gpu_manifest::{gles::STORAGE_ROW, platform::BakedPlatformShader};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

pub(crate) struct Buffer {
    pub name: Name,
    /// What the shaders read of a storage buffer. A write goes to the buffer first, so that the
    /// texture is filled from there, because a write may start inside a texel.
    pub texels: Option<Name>,
}

impl Buffer {
    /// Copies a range of the buffer into its texture.
    pub fn show(&self, cx: &ffi::Context, offset: u64, length: u64) {
        let Some(texels) = &self.texels else { return };
        cx.glBindTexture(gl::TEXTURE_2D, texels.raw);
        cx.glBindBuffer(gl::PIXEL_UNPACK_BUFFER, self.name.raw);
        for (at, from) in convert::storage_boxes(offset, length) {
            cx.texture_copy(gl::TEXTURE_2D, at, convert::STORAGE, from);
        }
        cx.glBindBuffer(gl::PIXEL_UNPACK_BUFFER, 0);
    }
}

pub(crate) struct Texture {
    pub name: Name,
    /// `TEXTURE_2D` or `TEXTURE_2D_ARRAY`.
    pub target: u32,
    pub index: u32,
    pub desc: TextureDesc,
    pub levels: u32,
}

pub(crate) struct Sampler {
    pub name: Name,
    pub filters: bool,
}

pub(crate) enum Bound {
    /// A buffer's range, as its offset and size.
    Buffer(Rc<Buffer>, u64, u64),
    Texture(Rc<Texture>),
    Sampler(Rc<Sampler>),
}

/// What a group binds, by binding.
pub(crate) type Group = BTreeMap<u32, Bound>;

pub(crate) struct Pipeline {
    pub plan: Rc<Plan>,
    pub desc: PipelineDesc,
    pub program: Name,
    /// The formats of the vertex layout.
    pub array: Name,
    /// Where the program has `naga_vs_first_instance`, and what it holds.
    pub first_instance: Option<(i32, Cell<u32>)>,
    /// The block of each of the plan's facts, and what it holds.
    pub facts: Vec<(Name, RefCell<Vec<u32>>)>,
}

pub(crate) enum Object {
    Buffer(Rc<Buffer>),
    Texture(Rc<Texture>),
    View(Rc<Texture>),
    Sampler(Rc<Sampler>),
    Shader(Rc<BakedPlatformShader>),
    Layout,
    Group(Rc<Group>),
    Pipeline(Rc<Pipeline>),
}

pub(crate) type Objects = BTreeMap<(u32, u32), Object>;

/// Makes the frame's new objects in the order of its commands. A failure drops them all.
pub(crate) fn stage(
    device: &GlesDevice,
    frame: &Frame,
    mut planned: BTreeMap<u32, Planned>,
) -> Result<Objects, Refusal> {
    let mut staged = Objects::new();
    for (i, c) in (0..).zip(&frame.commands) {
        let Some((kind, index)) = create_key(c) else {
            continue;
        };
        let object = create(device, &staged, &mut planned, c).and_then(|object| {
            let failed = device.cx.error();
            failed.map_or(Ok(object), |error| Err(error.into()))
        });
        let object = object.map_err(|why: String| Refusal {
            command_index: i,
            reason: format!("OpenGL ES {kind:?}: {why}"),
        })?;
        staged.insert((kind as u32, index), object);
    }
    Ok(staged)
}

fn create(
    device: &GlesDevice,
    staged: &Objects,
    planned: &mut BTreeMap<u32, Planned>,
    c: &Command,
) -> Result<Object, String> {
    let cx = &device.cx;
    let find = |kind: Kind, index: u32| {
        let key = (kind as u32, index);
        let found = staged.get(&key).or_else(|| device.objects.get(&key));
        found.expect("validated handle")
    };
    use Command::*;
    Ok(match c {
        CreateBuffer(_, desc) => Object::Buffer(Rc::new(buffer(cx, desc))),
        CreateTexture(h, desc) => Object::Texture(Rc::new(texture(cx, h.index, desc, 1))),
        CreateMipTexture(h, desc, levels) => {
            Object::Texture(Rc::new(texture(cx, h.index, desc, *levels)))
        }
        CreateTextureView(_, h) => match find(Kind::Texture, h.index) {
            Object::Texture(texture) => Object::View(texture.clone()),
            _ => unreachable!("validated texture"),
        },
        CreateSampler(_, desc) => Object::Sampler(Rc::new(sampler(cx, desc, 1))),
        CreateAnisotropicSampler(_, desc, most) => {
            Object::Sampler(Rc::new(sampler(cx, desc, *most)))
        }
        CreateBakedShaderModule(_, key, _) => Object::Shader(device.shaders[key].clone()),
        CreateBindGroupLayout(..) | CreatePipelineLayout(..) => Object::Layout,
        CreateBindGroup(_, _, entries) => {
            let bound = |entry: &Binding| match entry.resource {
                BindingResource::Buffer(h, offset, size) => match find(Kind::Buffer, h.index) {
                    Object::Buffer(buffer) => Bound::Buffer(buffer.clone(), offset, size),
                    _ => unreachable!("validated buffer"),
                },
                BindingResource::Texture(h) => match find(Kind::TextureView, h.index) {
                    Object::View(texture) => Bound::Texture(texture.clone()),
                    _ => unreachable!("validated view"),
                },
                BindingResource::Sampler(h) => match find(Kind::Sampler, h.index) {
                    Object::Sampler(sampler) => Bound::Sampler(sampler.clone()),
                    _ => unreachable!("validated sampler"),
                },
                _ => unreachable!("preflight refuses the layout"),
            };
            let entries = entries.iter().map(|entry| (entry.binding, bound(entry)));
            Object::Group(Rc::new(entries.collect()))
        }
        CreateRenderPipeline(h, desc) => {
            let planned = planned.remove(&h.index).expect("preflight plans it");
            Object::Pipeline(Rc::new(pipeline(cx, desc, planned)?))
        }
        _ => unreachable!("refused by preflight"),
    })
}

fn buffer(cx: &Rc<ffi::Context>, desc: &BufferDesc) -> Buffer {
    let name = Name::new(cx, ffi::Kind::Buffer);
    // Whole texels, and whole vectors of a uniform block.
    let size = desc.size.next_multiple_of(16);
    cx.glBindBuffer(gl::COPY_WRITE_BUFFER, name.raw);
    cx.buffer_data(gl::COPY_WRITE_BUFFER, size as usize, None, gl::DYNAMIC_DRAW);
    let texels = desc.usage.contains(BufferUsage::STORAGE).then(|| {
        let rows = size.div_ceil(u64::from(STORAGE_ROW) * 16) as i32;
        let texels = Name::new(cx, ffi::Kind::Texture);
        cx.glBindTexture(gl::TEXTURE_2D, texels.raw);
        let format = convert::STORAGE.stored;
        cx.glTexStorage2D(gl::TEXTURE_2D, 1, format, STORAGE_ROW as i32, rows);
        nearest(cx, gl::TEXTURE_2D);
        texels
    });
    let buffer = Buffer { name, texels };
    buffer.show(cx, 0, size);
    buffer
}

/// An integer texture has no other filter, and a texture that is only loaded has no sampler.
fn nearest(cx: &ffi::Context, target: u32) {
    let filters = [
        (gl::TEXTURE_MIN_FILTER, gl::NEAREST_MIPMAP_NEAREST),
        (gl::TEXTURE_MAG_FILTER, gl::NEAREST),
    ];
    for (name, filter) in filters {
        cx.glTexParameteri(target, name, filter as i32);
    }
}

fn texture(cx: &Rc<ffi::Context>, index: u32, desc: &TextureDesc, levels: u32) -> Texture {
    let name = Name::new(cx, ffi::Kind::Texture);
    let format = convert::format(desc.format).expect("preflight admits the format");
    let (width, height) = (desc.size.width as i32, desc.size.height as i32);
    let target = match desc.layers {
        0 => gl::TEXTURE_2D,
        _ => gl::TEXTURE_2D_ARRAY,
    };
    cx.glBindTexture(target, name.raw);
    match desc.layers {
        0 => cx.glTexStorage2D(target, levels as i32, format.stored, width, height),
        layers => cx.glTexStorage3D(
            target,
            levels as i32,
            format.stored,
            width,
            height,
            layers as i32,
        ),
    }
    nearest(cx, target);
    Texture {
        name,
        target,
        index,
        desc: desc.clone(),
        levels,
    }
}

fn sampler(cx: &Rc<ffi::Context>, desc: &SamplerDesc, anisotropy: u8) -> Sampler {
    let name = Name::new(cx, ffi::Kind::Sampler);
    let set = |what, value: u32| cx.glSamplerParameteri(name.raw, what, value as i32);
    let address = convert::address(desc.address);
    set(gl::TEXTURE_WRAP_S, address);
    set(gl::TEXTURE_WRAP_T, address);
    set(gl::TEXTURE_MAG_FILTER, convert::magnify(desc.mag));
    set(
        gl::TEXTURE_MIN_FILTER,
        convert::minify(desc.min, desc.mipmap),
    );
    if let Some(compare) = desc.compare {
        set(gl::TEXTURE_COMPARE_MODE, gl::COMPARE_REF_TO_TEXTURE);
        set(gl::TEXTURE_COMPARE_FUNC, convert::compare(compare));
    }
    // The driver lowers the number to its own most. One without the extension filters evenly.
    if anisotropy > 1 && cx.limits.anisotropy {
        set(gl::TEXTURE_MAX_ANISOTROPY, anisotropy.into());
    }
    Sampler {
        name,
        filters: filters(desc),
    }
}

fn pipeline(
    cx: &Rc<ffi::Context>,
    desc: &PipelineDesc,
    (plan, [vertex, fragment]): Planned,
) -> Result<Pipeline, String> {
    let program = cx.program(&vertex, &fragment)?;
    let array = Name::new(cx, ffi::Kind::VertexArray);
    cx.glBindVertexArray(array.raw);
    for (slot, layout) in (0..).zip(&desc.vertices) {
        for a in &layout.attributes {
            let (parts, kind) = convert::vertex(a.format);
            let (at, offset) = (a.location, a.offset as u32);
            match a.format {
                VertexFormat::Uint32 => cx.glVertexAttribIFormat(at, parts, kind, offset),
                format => {
                    let normalized = u8::from(format == VertexFormat::Unorm8x4);
                    cx.glVertexAttribFormat(at, parts, kind, normalized, offset);
                }
            }
            cx.glVertexAttribBinding(at, slot);
            cx.glEnableVertexAttribArray(at);
        }
        let instance = layout.step == VertexStep::Instance;
        cx.glVertexBindingDivisor(slot, instance.into());
    }
    cx.glBindVertexArray(0);
    let at = cx.uniform(&program, c"naga_vs_first_instance");
    let facts = plan.facts.iter();
    let facts = facts.map(|_| (Name::new(cx, ffi::Kind::Buffer), RefCell::default()));
    Ok(Pipeline {
        facts: facts.collect(),
        plan,
        desc: desc.clone(),
        program,
        array,
        first_instance: (at >= 0).then(|| (at, Cell::new(0))),
    })
}
