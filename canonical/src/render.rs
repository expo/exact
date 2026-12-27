use crate::{
    Glyph, Item, Quad, Shape,
    atlas::{Atlas, Place},
};
use exact_canonical_text::Mask;
use exact_gpu_device::*;

pub const CANONICAL_WGSL: &str = include_str!("canonical.wgsl");

const STRIDE: u32 = 120;
const UNIFORM: u64 = 16;
/// The atlas's sides in texels. The first holds over a thousand glyphs of a 34-pixel font.
const SIDES: [u32; 3] = [1024, 2048, 4096];
/// Marks an instance that is no glyph.
const NO_MASK: u32 = u32::MAX;

pub fn vertex_layout() -> VertexLayout {
    let format = |location| match location {
        7 => VertexFormat::Unorm8x4,
        8 => VertexFormat::Uint32,
        _ => VertexFormat::Float32x4,
    };
    VertexLayout {
        stride: u64::from(STRIDE),
        step: VertexStep::Instance,
        attributes: (0..9)
            .map(|location| VertexAttribute {
                format: format(location),
                offset: u64::from(location.min(7) * 16 + location / 8 * 4),
                location,
            })
            .collect(),
    }
}

impl Quad {
    /// `mask` is the texel of the atlas that the quad's first pixel shows.
    fn write(&self, mask: u32, out: &mut Vec<u8>) {
        for part in [
            self.outer.edges,
            self.outer.corners.x,
            self.outer.corners.y,
            self.hole.edges,
            self.hole.corners.x,
            self.hole.corners.y,
            self.clip,
        ] {
            out.extend(part.iter().flat_map(|value| value.to_le_bytes()));
        }
        out.extend(self.colour);
        out.extend(mask.to_le_bytes());
    }
}

impl Glyph {
    fn write(&self, place: Place, out: &mut Vec<u8>) {
        let [x, y] = [0, 1].map(|i| (self.origin[i] + place.from[i]) as f32);
        let [width, height] = place.size.map(|side| side as f32);
        Quad {
            outer: Shape {
                edges: [x, y, x + width, y + height],
                ..Shape::default()
            },
            hole: Shape::default(),
            clip: self.clip,
            colour: self.colour,
        }
        .write(place.at[0] | place.at[1] << 16, out);
    }
}

/// Draws items into a texture view of one format. It owns the handles of each kind from
/// `first_handle` up, and submits nothing: the host submits the frames in order.
pub struct Renderer {
    key: ShaderKey,
    format: Format,
    first_handle: u32,
    /// The instance buffer's handle and how many quads it holds. A larger list takes a new
    /// buffer, because a destroyed handle cannot be used again.
    buffer: Option<(u32, u32)>,
    ready: bool,
    pub(crate) atlas: Atlas,
    /// The handle and side of the atlas's texture. Its view and the bind group share the handle.
    texture: Option<(u32, u32)>,
}

fn append(frame: &mut Frame, bytes: &[u8]) -> ByteRange {
    let offset = frame.bytes.len() as u32;
    frame.bytes.extend_from_slice(bytes);
    ByteRange {
        offset,
        length: bytes.len() as u32,
    }
}

impl Renderer {
    /// `key` names [`CANONICAL_WGSL`] baked for the device.
    pub fn new(key: ShaderKey, format: Format, first_handle: u32) -> Self {
        Self {
            key,
            format,
            first_handle,
            buffer: None,
            ready: false,
            atlas: Atlas::new(SIDES[0]),
            texture: None,
        }
    }

    fn handle<K>(&self) -> Handle<K> {
        Handle::new(self.first_handle, 1)
    }

    /// The frame that clears `target` to `page`, an opaque colour, and draws `items` over it.
    /// Fails, and changes nothing, when their glyphs are more than the largest atlas holds.
    pub fn draw(
        &mut self,
        target: Handle<TextureView>,
        size: Size,
        page: [u8; 3],
        items: &[Item],
    ) -> Result<Frame, String> {
        let new = self.glyphs(items)?;
        let mut frame = Frame {
            commands: vec![],
            bytes: vec![],
        };
        if !self.ready {
            self.create(&mut frame);
            self.ready = true;
        }
        let texture = self.texture(&mut frame);
        for (place, mask) in new {
            let bytes = append(&mut frame, &mask.coverage);
            let region = Rect {
                x: place.at[0],
                y: place.at[1],
                width: mask.width,
                height: mask.height,
            };
            let write =
                Command::WriteTexture(Handle::new(texture, 1), region, bytes, mask.width, 0);
            frame.commands.push(write);
        }
        let mut viewport = [0; UNIFORM as usize];
        viewport[..4].copy_from_slice(&(size.width as f32).to_le_bytes());
        viewport[4..8].copy_from_slice(&(size.height as f32).to_le_bytes());
        let bytes = append(&mut frame, &viewport);
        frame.commands.push(Command::WriteBuffer {
            buffer: self.handle(),
            offset: 0,
            bytes,
        });

        let mut data = Vec::with_capacity(items.len() * STRIDE as usize);
        for item in items {
            match item {
                Item::Quad(quad) => quad.write(NO_MASK, &mut data),
                Item::Glyph(glyph) => {
                    if let Some(place) = self.atlas.places[&glyph.key] {
                        glyph.write(place, &mut data);
                    }
                }
            }
        }
        let count = data.len() as u32 / STRIDE;
        let instances = (count > 0).then(|| {
            let buffer = self.instances(&mut frame, count);
            let bytes = append(&mut frame, &data);
            frame.commands.push(Command::WriteBuffer {
                buffer,
                offset: 0,
                bytes,
            });
            buffer
        });

        let [red, green, blue] = page.map(|channel| Scalar::new(f32::from(channel) / 255.));
        frame.commands.push(Command::BeginRenderPass(PassDesc {
            colors: vec![ColorAttachment {
                view: target,
                resolve: None,
                load: ColorLoad::Clear([red, green, blue, Scalar::new(1.)]),
                store: Store::Store,
            }],
            depth: None,
            reads: vec![Handle::new(texture, 1)],
            pass: 0,
        }));
        if let Some(buffer) = instances {
            frame.commands.extend([
                Command::SetPipeline(self.handle()),
                Command::SetBindGroup(0, Handle::new(texture, 1)),
                Command::SetVertexBuffer(0, buffer, 0, u64::from(count * STRIDE)),
                Command::Draw(
                    Span { start: 0, end: 4 },
                    Span {
                        start: 0,
                        end: count,
                    },
                ),
            ]);
        }
        frame.commands.push(Command::EndRenderPass);
        Ok(frame)
    }

    /// The masks of `items` that the atlas's texture does not have yet. An atlas that is full
    /// starts again, with twice the side while it can grow, holding this frame's glyphs alone.
    fn glyphs(&mut self, items: &[Item]) -> Result<Vec<(Place, Mask)>, String> {
        if let Some(new) = self.atlas.add(items) {
            return Ok(new);
        }
        let next = SIDES[2].min(self.atlas.side * 2);
        for side in SIDES.into_iter().filter(|side| *side >= next) {
            self.atlas = Atlas::new(side);
            if let Some(new) = self.atlas.add(items) {
                return Ok(new);
            }
        }
        self.atlas = Atlas::new(next);
        Err("the glyphs of this frame are more than the largest atlas holds; fix: draw this page with the platform's renderer".into())
    }

    /// The handle of the atlas's texture, made again when the atlas has grown.
    fn texture(&mut self, frame: &mut Frame) -> u32 {
        let side = self.atlas.side;
        let index = match self.texture {
            Some((index, made)) if made == side => return index,
            Some((index, _)) => {
                frame.commands.extend([
                    Command::Destroy(Kind::BindGroup, Handle::new(index, 1)),
                    Command::Destroy(Kind::TextureView, Handle::new(index, 1)),
                    Command::Destroy(Kind::Texture, Handle::new(index, 1)),
                ]);
                index + 1
            }
            None => self.first_handle,
        };
        self.texture = Some((index, side));
        let view = Handle::new(index, 1);
        frame.commands.extend([
            Command::CreateTexture(
                Handle::new(index, 1),
                TextureDesc {
                    size: Size {
                        width: side,
                        height: side,
                    },
                    format: Format::R8Unorm,
                    usage: TextureUsage::TEXTURE_BINDING | TextureUsage::COPY_DST,
                    samples: SampleCount::One,
                    layers: 0,
                },
            ),
            Command::CreateTextureView(view, Handle::new(index, 1)),
            Command::CreateBindGroup(
                Handle::new(index, 1),
                self.handle(),
                vec![
                    Binding {
                        binding: 0,
                        resource: BindingResource::Buffer(self.handle(), 0, UNIFORM),
                    },
                    Binding {
                        binding: 1,
                        resource: BindingResource::Texture(view),
                    },
                ],
            ),
        ]);
        index
    }

    /// The instance buffer, replaced by one twice as large as needed when it is too small.
    fn instances(&mut self, frame: &mut Frame, count: u32) -> Handle<Buffer> {
        if let Some((index, holds)) = self.buffer {
            if holds >= count {
                return Handle::new(index, 1);
            }
            frame
                .commands
                .push(Command::Destroy(Kind::Buffer, Handle::new(index, 1)));
        }
        // The uniform buffer has the first handle.
        let index = self.buffer.map_or(self.first_handle, |(index, _)| index) + 1;
        let holds = count.next_power_of_two().max(64);
        self.buffer = Some((index, holds));
        frame.commands.push(Command::CreateBuffer(
            Handle::new(index, 1),
            BufferDesc {
                size: u64::from(holds) * u64::from(STRIDE),
                usage: BufferUsage::VERTEX | BufferUsage::COPY_DST,
            },
        ));
        Handle::new(index, 1)
    }

    fn create(&self, frame: &mut Frame) {
        let vertex_entry = append(frame, b"vs_main");
        let fragment_entry = Some(append(frame, b"fs_main"));
        let over = BlendComponent {
            src: BlendFactor::One,
            dst: BlendFactor::OneMinusSrcAlpha,
            operation: BlendOp::Add,
        };
        frame.commands.extend([
            Command::CreateBuffer(
                self.handle(),
                BufferDesc {
                    size: UNIFORM,
                    usage: BufferUsage::UNIFORM | BufferUsage::COPY_DST,
                },
            ),
            Command::CreateBakedShaderModule(self.handle(), self.key, Capabilities::default()),
            Command::CreateBindGroupLayout(
                self.handle(),
                vec![
                    BindingLayout {
                        binding: 0,
                        visibility: Stages::Vertex,
                        kind: BindingKind::Uniform,
                    },
                    BindingLayout {
                        binding: 1,
                        visibility: Stages::Fragment,
                        kind: BindingKind::Texture,
                    },
                ],
            ),
            Command::CreatePipelineLayout(self.handle(), vec![self.handle()]),
            Command::CreateRenderPipeline(
                self.handle(),
                PipelineDesc {
                    layout: self.handle(),
                    shader: self.handle(),
                    vertex_entry,
                    fragment_entry,
                    vertices: vec![vertex_layout()],
                    targets: vec![ColorTarget {
                        format: self.format,
                        blend: Some(BlendState {
                            color: over.clone(),
                            alpha: over,
                        }),
                        write_mask: 15,
                    }],
                    depth: None,
                    topology: Topology::TriangleStrip,
                    strip_index: None,
                    samples: SampleCount::One,
                    cull: Cull::None,
                    front: FrontFace::Ccw,
                },
            ),
        ]);
    }
}
