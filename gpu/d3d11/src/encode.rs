//! What a frame does, as calls of the immediate context.
use crate::{
    D3d11Device, convert, ffi,
    objects::{Bound, Object, Pipeline},
};
use exact_gpu_device::*;
use std::rc::Rc;
use windows::Win32::Graphics::{Direct3D11::*, Dxgi::Common::DXGI_SAMPLE_DESC};

/// A copy of a texture that the processor reads when the GPU has done the frame.
pub(crate) struct Readback {
    id: ReadbackId,
    texture: ID3D11Texture2D,
    size: Size,
    format: Format,
}

impl Readback {
    pub fn read(self, cx: &ffi::Context) -> ffi::Result<ReplyBody> {
        let Size { width, height } = self.size;
        let row = self.format.row_bytes(width) as usize;
        Ok(ReplyBody::Readback {
            id: self.id,
            width,
            height,
            format: self.format,
            bytes: cx.read(&self.texture, row, height as usize)?,
        })
    }
}

#[derive(Default)]
pub(crate) struct Encoded {
    /// Whether the GPU got any work.
    pub works: bool,
    pub readbacks: Vec<Readback>,
}

/// What a pass has set, and what it bound to read.
#[derive(Default)]
struct Pass {
    pipeline: Option<Rc<Pipeline>>,
    constant: [f32; 4],
    read: Vec<u32>,
    /// A page changes the picture of each group but keeps the same constants.
    constants: Option<(u32, u32, [bool; 2])>,
}

/// The first failure ends the frame: what follows it may read what it made.
pub(crate) fn run(
    device: &D3d11Device,
    frame: &Frame,
    out: &mut Encoded,
) -> Result<(), (&'static str, ffi::Error)> {
    let mut pass = Pass::default();
    for c in &frame.commands {
        out.works |= !matches!(c, Command::Destroy(..)) && create_key(c).is_none();
        command(device, frame, c, &mut pass, out)?;
    }
    Ok(())
}

fn edges(at: &Rect) -> [u32; 4] {
    [at.x, at.y, at.x + at.width, at.y + at.height]
}

fn command(
    device: &D3d11Device,
    frame: &Frame,
    c: &Command,
    pass: &mut Pass,
    out: &mut Encoded,
) -> Result<(), (&'static str, ffi::Error)> {
    let cx = &device.cx;
    let find = |kind: Kind, index: u32| &device.objects[&(kind as u32, index)];
    let bytes = |range| arena(frame, range).expect("validated bytes");
    let texture = |index| match find(Kind::Texture, index) {
        Object::Texture(texture) => texture,
        _ => unreachable!("validated texture"),
    };
    let buffer = |index| match find(Kind::Buffer, index) {
        Object::Buffer(buffer) => buffer,
        _ => unreachable!("validated buffer"),
    };
    use Command::*;
    match c {
        WriteBuffer {
            buffer: into,
            offset,
            bytes: from,
        } => {
            let (into, from, start) = (buffer(into.index), bytes(*from), *offset as usize);
            let end = start + from.len();
            if from.is_empty() {
                return Ok(());
            }
            match &into.constants {
                Some(held) => {
                    let mut held = held.borrow_mut();
                    let long = held.len().max(end);
                    held.resize(long, 0);
                    held[start..end].copy_from_slice(from);
                    cx.constants(&into.raw, &held)
                        .map_err(|e| ("constants", e))?;
                }
                None => {
                    let part = [start as u32, 0, end as u32, 1];
                    cx.write(&into.raw, part, from, 0);
                }
            }
        }
        WriteTexture(into, region, from, row, _) => {
            if region.width > 0 && region.height > 0 {
                let into = &texture(into.index).raw;
                cx.write(into, edges(region), bytes(*from), *row);
            }
        }
        CopyTexture {
            source,
            region,
            target,
            x,
            y,
        } => {
            let [source, target] = [source, target].map(|at| &texture(at.index).raw);
            cx.copy(source, edges(region), target, [*x, *y]);
        }
        ReadTexture { texture: of, into } => {
            let of = texture(of.index);
            let Size { width, height } = of.desc.size;
            let copy = cx.texture(&D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: 1,
                ArraySize: 1,
                Format: convert::format(of.desc.format).expect("preflight admits the format"),
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_STAGING,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..Default::default()
            });
            let copy = copy.map_err(|e| ("readback", e))?;
            cx.copy(&of.raw, [0, 0, width, height], &copy, [0, 0]);
            out.readbacks.push(Readback {
                id: *into,
                texture: copy,
                size: of.desc.size,
                format: of.desc.format,
            });
        }
        BeginRenderPass(desc) => {
            let ColorAttachment { view, load, .. } = &desc.colors[0];
            let Object::View(view) = find(Kind::TextureView, view.index) else {
                unreachable!("validated view")
            };
            let clear = match load {
                ColorLoad::Clear(value) => Some(value.map(Scalar::value)),
                ColorLoad::Load => None,
            };
            let target = view.target.as_ref().expect("validated usage");
            cx.begin(target, [view.size.width, view.size.height], clear);
            *pass = Pass::default();
        }
        EndRenderPass => cx.end(&pass.read),
        SetPipeline(handle) => {
            let Object::Pipeline(pipeline) = find(Kind::RenderPipeline, handle.index) else {
                unreachable!("validated pipeline")
            };
            cx.pipe(&pipeline.native, pass.constant);
            pass.pipeline = Some(pipeline.clone());
        }
        SetBlendConstant(constant) => {
            let BlendConstant {
                red,
                green,
                blue,
                alpha,
            } = constant;
            pass.constant = [red, green, blue, alpha].map(|part| part.value());
            if let Some(pipeline) = &pass.pipeline {
                cx.pipe(&pipeline.native, pass.constant);
            }
        }
        SetBindGroup(_, group) => {
            let Object::Group(group) = find(Kind::BindGroup, group.index) else {
                unreachable!("validated group")
            };
            for bound in group.iter() {
                match bound {
                    Bound::Constants(slot, index, buffer, stages) => {
                        let key = (*slot, *index, *stages);
                        if pass.constants.replace(key) != Some(key) {
                            cx.bind_constants(*slot, buffer, *stages);
                        }
                    }
                    Bound::Texture(slot, view) => {
                        cx.bind_texture(*slot, view);
                        if !pass.read.contains(slot) {
                            pass.read.push(*slot);
                        }
                    }
                    Bound::Sampler(slot, sampler) => cx.bind_sampler(*slot, sampler),
                }
            }
        }
        SetVertexBuffer(slot, from, offset, _) => {
            let pipeline = pass.pipeline.as_ref();
            let strides = pipeline.map(|pipeline| &pipeline.strides);
            let stride = strides.and_then(|strides| strides.get(*slot as usize));
            let stride = *stride.expect("preflight has the pipeline first");
            cx.vertices(*slot, &buffer(from.index).raw, stride, *offset as u32);
        }
        SetViewport(v) => {
            let of = [v.x, v.y, v.width, v.height, v.min_depth, v.max_depth];
            cx.viewport(of.map(Scalar::value));
        }
        SetScissor(rect) => cx.scissor(edges(rect)),
        Draw(vertices, instances) => cx.draw(vertices.end - vertices.start, instances.clone()),
        Present { target } => {
            let PresentTarget::Surface { surface, texture } = target else {
                unreachable!("preflight has a surface")
            };
            let shown = device.present(*surface, texture.index);
            shown.map_err(|e| ("present", e))?;
        }
        Destroy(..) => {}
        made => debug_assert!(create_key(made).is_some(), "preflight refuses {made:?}"),
    }
    Ok(())
}
