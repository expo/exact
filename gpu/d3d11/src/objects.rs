//! The native objects behind handles.
use crate::{D3d11Device, convert, ffi};
use exact_gpu_device::*;
use exact_gpu_manifest::{dxil::BakedDxilShader, serves};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};
use windows::Win32::Graphics::{Direct3D11::*, Dxgi::Common::DXGI_SAMPLE_DESC};

pub(crate) struct Buffer {
    pub raw: ID3D11Buffer,
    /// What a buffer of constants holds, up to the last byte written: the runtime replaces such a buffer
    /// whole.
    pub constants: Option<RefCell<Vec<u8>>>,
}

pub(crate) struct Texture {
    pub raw: ID3D11Texture2D,
    pub desc: TextureDesc,
}

pub(crate) struct View {
    pub size: Size,
    pub target: Option<ID3D11RenderTargetView>,
    pub shown: Option<ID3D11ShaderResourceView>,
}

/// What a group binds, with its register, and for constants the stages that read them.
/// Each one-element slice is ready to bind without cloning the COM reference on every draw.
pub(crate) enum Bound {
    Constants(u32, u32, [Option<ID3D11Buffer>; 1], [bool; 2]),
    Texture(u32, [Option<ID3D11ShaderResourceView>; 1]),
    Sampler(u32, [Option<ID3D11SamplerState>; 1]),
}

pub(crate) struct Pipeline {
    pub native: ffi::Pipeline,
    pub strides: Vec<u32>,
    pub counts: bool,
}

#[derive(Clone)]
pub(crate) enum Object {
    Buffer(Rc<Buffer>),
    Texture(Rc<Texture>),
    View(Rc<View>),
    Sampler(ID3D11SamplerState),
    Shader(Rc<BakedDxilShader>),
    GroupLayout(Rc<Vec<BindingLayout>>),
    Group(Rc<Vec<Bound>>),
    Layout,
    Pipeline(Rc<Pipeline>),
}

pub(crate) type Objects = BTreeMap<(u32, u32), Object>;
type Staged<T> = Result<T, (u32, &'static str, ffi::Error)>;

/// Makes the frame's new objects in the order of its commands.
pub(crate) fn stage(device: &D3d11Device, frame: &Frame) -> Staged<Objects> {
    let mut staged = Objects::new();
    for (i, c) in (0..).zip(&frame.commands) {
        if let Some((kind, index)) = create_key(c) {
            let object = create(device, &staged, frame, c).map_err(|(what, e)| (i, what, e))?;
            staged.insert((kind as u32, index), object);
        }
    }
    Ok(staged)
}

fn create(
    device: &D3d11Device,
    staged: &Objects,
    frame: &Frame,
    c: &Command,
) -> Result<Object, (&'static str, ffi::Error)> {
    let cx = &device.cx;
    let find = |kind: Kind, index: u32| {
        let key = (kind as u32, index);
        let found = staged.get(&key).or_else(|| device.objects.get(&key));
        found.expect("validated handle")
    };
    use Command::*;
    Ok(match c {
        CreateBuffer(_, desc) => {
            let constants = desc.usage.contains(BufferUsage::UNIFORM);
            let raw = cx.buffer(desc.size as u32, constants);
            Object::Buffer(Rc::new(Buffer {
                raw: raw.map_err(|e| ("buffer", e))?,
                constants: constants.then(Default::default),
            }))
        }
        CreateTexture(handle, desc) if device.layer_memory.contains_key(&handle.index) => {
            Object::Texture(Rc::new(Texture {
                raw: device.layer_memory[&handle.index].0.clone(),
                desc: desc.clone(),
            }))
        }
        CreateTexture(_, desc) => {
            let bind = [
                (TextureUsage::RENDER_ATTACHMENT, D3D11_BIND_RENDER_TARGET),
                (TextureUsage::TEXTURE_BINDING, D3D11_BIND_SHADER_RESOURCE),
            ];
            let bind = bind.iter().filter(|(usage, _)| desc.usage.contains(*usage));
            let native = D3D11_TEXTURE2D_DESC {
                Width: desc.size.width,
                Height: desc.size.height,
                MipLevels: 1,
                ArraySize: 1,
                Format: convert::format(desc.format).expect("preflight admits the format"),
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: bind.fold(0, |all, (_, flag)| all | flag.0 as u32),
                ..Default::default()
            };
            Object::Texture(Rc::new(Texture {
                raw: cx.texture(&native).map_err(|e| ("texture", e))?,
                desc: desc.clone(),
            }))
        }
        CreateTextureView(_, texture) => {
            let Object::Texture(texture) = find(Kind::Texture, texture.index) else {
                unreachable!("validated texture")
            };
            let has = |usage| texture.desc.usage.contains(usage);
            let target = has(TextureUsage::RENDER_ATTACHMENT).then(|| cx.target(&texture.raw));
            let shown = has(TextureUsage::TEXTURE_BINDING).then(|| cx.shown(&texture.raw));
            Object::View(Rc::new(View {
                size: texture.desc.size,
                target: target.transpose().map_err(|e| ("render target", e))?,
                shown: shown.transpose().map_err(|e| ("texture view", e))?,
            }))
        }
        CreateSampler(_, desc) => {
            let sampler = cx.sampler(&convert::sampler(desc));
            Object::Sampler(sampler.map_err(|e| ("sampler", e))?)
        }
        CreateBakedShaderModule(_, key, _) => Object::Shader(device.shaders[key].clone()),
        CreateBindGroupLayout(_, entries) => Object::GroupLayout(Rc::new(entries.clone())),
        CreateBindGroup(_, layout, entries) => {
            let Object::GroupLayout(layout) = find(Kind::BindGroupLayout, layout.index) else {
                unreachable!("validated layout")
            };
            let bound = entries.iter().map(|Binding { binding, resource }| {
                let mut kinds = layout.iter().filter(|entry| entry.binding == *binding);
                let stages = kinds.next().expect("validated binding").visibility;
                match resource {
                    BindingResource::Buffer(buffer, ..) => {
                        let index = buffer.index;
                        let Object::Buffer(buffer) = find(Kind::Buffer, index) else {
                            unreachable!("validated buffer")
                        };
                        let both = stages == Stages::VertexFragment;
                        let stages =
                            [Stages::Vertex, Stages::Fragment].map(|s| both || s == stages);
                        Bound::Constants(*binding, index, [Some(buffer.raw.clone())], stages)
                    }
                    BindingResource::Texture(view) => {
                        let Object::View(view) = find(Kind::TextureView, view.index) else {
                            unreachable!("validated view")
                        };
                        let shown = view.shown.clone().expect("validated usage");
                        Bound::Texture(*binding, [Some(shown)])
                    }
                    BindingResource::Sampler(sampler) => {
                        let Object::Sampler(sampler) = find(Kind::Sampler, sampler.index) else {
                            unreachable!("validated sampler")
                        };
                        Bound::Sampler(*binding, [Some(sampler.clone())])
                    }
                    _ => unreachable!("refused by preflight"),
                }
            });
            Object::Group(Rc::new(bound.collect()))
        }
        CreatePipelineLayout(..) => Object::Layout,
        CreateRenderPipeline(_, desc) => {
            let Object::Shader(shader) = find(Kind::ShaderModule, desc.shader.index) else {
                unreachable!("validated shader")
            };
            let codes = entries(shader, frame, desc).expect("preflight finds the entries");
            let inputs: Vec<_> = (0..)
                .zip(&desc.vertices)
                .flat_map(|(slot, buffer)| {
                    let instance = buffer.step == VertexStep::Instance;
                    buffer.attributes.iter().map(move |a| {
                        let format = convert::vertex_format(a.format);
                        (slot, instance, format, a.offset as u32, a.location)
                    })
                })
                .collect();
            let native = cx.pipeline(
                codes.map(|at| &shader.containers[at][..]),
                &inputs,
                &convert::blend(&desc.targets),
                &convert::rasterizer(desc),
                convert::topology(desc.topology),
            );
            let strides = desc.vertices.iter().map(|buffer| buffer.stride as u32);
            Object::Pipeline(Rc::new(Pipeline {
                native: native.map_err(|e| ("pipeline", e))?,
                strides: strides.collect(),
                counts: counts(&shader.containers[codes[0]]),
            }))
        }
        _ => unreachable!("refused by preflight"),
    })
}

/// Whether a vertex shader reads the number of its instance. Direct3D 11 counts that from the first one
/// drawn, and WebGPU from the first in the buffer.
pub(crate) fn counts(container: &[u8]) -> bool {
    // The names of its inputs are in the container's signature.
    let name = b"SV_InstanceID";
    container.windows(name.len()).any(|at| at == name)
}

/// Where a shader has the vertex and the fragment entry of a pipeline.
pub(crate) fn entries(
    shader: &BakedDxilShader,
    frame: &Frame,
    desc: &PipelineDesc,
) -> Result<[usize; 2], String> {
    let at = |stage: Stages, name: ByteRange| {
        let name = arena(frame, name)?;
        let mut all = shader.reflection.entries.iter();
        let is = |e: &ShaderEntryReflection| {
            e.stage == stage && e.name.as_bytes() == name && serves(e, &desc.vertices)
        };
        all.position(is).ok_or(format!(
            "no {stage:?} entry {:?} for this vertex layout; fix: bake the shader with it",
            String::from_utf8_lossy(name)
        ))
    };
    let fragment = desc.fragment_entry;
    let fragment = fragment.ok_or("Direct3D 11 pipeline without a fragment entry")?;
    Ok([
        at(Stages::Vertex, desc.vertex_entry)?,
        at(Stages::Fragment, fragment)?,
    ])
}
