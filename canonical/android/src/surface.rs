//! What a view shows as tiles: the page, a dialog or a box that moves. One GPU queue draws them all.
use crate::view::log;
use exact_canonical::{Layer, Place, Plan, RasterKey, Renderer, Scheme, Shape, Shows, Tiles};
use exact_gpu_device::*;
use exact_gpu_vulkan::VulkanDevice;
use exact_painted::Read;
use std::collections::{HashMap, HashSet};

/// The handles of a surface's renderer begin at a multiple of the second number after the first, and
/// those of the tiles of every surface at the third. The host takes a tile's as a number above zero.
const FIRST: u32 = 16;
const RANGE: u32 = 1 << 20;
const TILES: u32 = 1 << 30;

/// The GPU queue, and the tiles that it drew.
pub struct Gpu {
    device: VulkanDevice,
    submissions: Submissions,
    shader: ShaderKey,
    surfaces: u32,
    next: u32,
    /// The pixels of each texture that the host has not taken.
    pub drawn: HashMap<u32, Vec<u8>>,
    /// The textures that are gone since the host last asked what is shown.
    gone: Vec<i32>,
}

/// What a refresh shows a surface as.
#[derive(Clone, Copy, PartialEq)]
pub struct Look {
    pub scheme: Scheme,
    pub scale: f32,
    /// How far, in CSS pixels, what it shows is moved from where the scene has it.
    pub by: [f32; 2],
    /// The colour of the box that it is for, as 0xRRGGBBAA, if the host gives one.
    pub fill: Option<u32>,
}

pub struct Surface {
    pub tiles: Tiles,
    /// Whether the scene changed since `read`, and how the page of it was lowered. None when that
    /// has changed since.
    pub changed: bool,
    pub read: Option<Read>,
    pub lowered: Option<Look>,
    /// The left, top, right and bottom of all that it shows.
    pub extent: [i32; 4],
    /// The pictures that it waits for.
    pub asked: HashSet<RasterKey>,
    layers: Vec<Layer>,
    /// The boxes in it that surfaces of their own show.
    pub parts: Vec<Place>,
}

impl Gpu {
    pub fn open() -> Result<Self, String> {
        let manifest = include_bytes!(concat!(env!("OUT_DIR"), "/canonical.shader"));
        let mut device = VulkanDevice::for_readback(Capabilities::default())?;
        device.register_manifest(manifest)?;
        let shader = exact_gpu_manifest::decode_vulkan_manifest(manifest)?.remove(0);
        Ok(Self {
            device,
            submissions: Submissions::default(),
            shader: shader.reflection.key,
            surfaces: 0,
            next: TILES,
            drawn: HashMap::new(),
            gone: vec![],
        })
    }

    pub fn surface(&mut self) -> Surface {
        let first = FIRST + self.surfaces * RANGE;
        self.surfaces += 1;
        Surface {
            tiles: Tiles::new(Renderer::new(self.shader, Format::Rgba8Unorm, first)),
            changed: true,
            read: None,
            lowered: None,
            extent: [0; 4],
            asked: HashSet::new(),
            layers: vec![],
            parts: vec![],
        }
    }

    /// Lets go of the tiles of a surface that nothing shows any longer.
    pub fn clear(&mut self, surface: &mut Surface) {
        self.free(&surface.tiles.clear());
        (surface.changed, surface.lowered) = (true, None);
    }

    fn free(&mut self, views: &[Handle<TextureView>]) {
        if views.is_empty() {
            return;
        }
        let ends = views.iter().flat_map(|view| {
            self.drawn.remove(&view.index);
            self.gone.push(view.index as i32);
            [
                Command::Destroy(Kind::TextureView, Handle::new(view.index, 1)),
                Command::Destroy(Kind::Texture, Handle::new(view.index, 1)),
            ]
        });
        let ends = Frame {
            commands: ends.collect(),
            bytes: vec![],
        };
        self.submissions.submit(&mut self.device, &ends);
    }

    /// Waits for the pixels of as many textures.
    fn wait(&mut self, mut left: usize) {
        while left > 0 {
            for reply in self.device.poll() {
                match reply.body {
                    ReplyBody::Readback { id, bytes, .. } => {
                        left -= 1;
                        self.drawn.insert(id as u32, bytes);
                    }
                    ReplyBody::Committed
                    | ReplyBody::PassTime { .. }
                    | ReplyBody::PipelineReady(_) => {}
                    other => {
                        log(&format!("The canonical renderer's GPU failed: {other:?}"));
                        return;
                    }
                }
            }
            std::thread::yield_now();
        }
    }

    /// How many textures are gone since the last call, and those. A texture that is not among them can
    /// be shown again.
    pub fn gone(&mut self) -> Vec<i32> {
        let mut out = vec![self.gone.len() as i32];
        out.append(&mut self.gone);
        out
    }
}

impl Surface {
    /// Plans and draws one refresh. Gives the pictures that it waits for, and whether there is more to
    /// draw though nothing else changes.
    pub fn draw(
        &mut self,
        gpu: &mut Gpu,
        size: Size,
        ground: Option<[u8; 3]>,
        scrolled: impl Fn(u32) -> [i32; 2],
    ) -> (Vec<RasterKey>, bool) {
        let first = self.draw_once(gpu, size, ground, &scrolled);
        let (plan, drew) = match first {
            // What the first plan drew shows from the second on. Boxes that move are in their new
            // places in this refresh, so what is around them is too.
            (Plan { urgent: true, .. }, _) => self.draw_once(gpu, size, ground, &scrolled),
            first => first,
        };
        (self.layers, self.parts) = (plan.layers, plan.parts);
        (plan.wanted, drew || plan.busy || plan.late)
    }

    /// Plans once, and waits until the GPU has drawn that. Whether it had anything to draw.
    fn draw_once(
        &mut self,
        gpu: &mut Gpu,
        size: Size,
        ground: Option<[u8; 3]>,
        scrolled: impl Fn(u32) -> [i32; 2],
    ) -> (Plan, bool) {
        let mut new = vec![];
        let next = &mut gpu.next;
        let mut plan = self
            .tiles
            .plan(size, ground, scrolled, &mut |sides: [u32; 2]| {
                new.push((*next, sides));
                *next += 1;
                Handle::new(*next - 1, 1)
            });
        let drew = plan.frame.is_some();
        if let Some((number, mut frame)) = plan.frame.take() {
            let made = new.iter().flat_map(|&(at, [width, height])| {
                let texture = Handle::new(at, 1);
                let desc = TextureDesc {
                    size: Size { width, height },
                    format: Format::Rgba8Unorm,
                    usage: TextureUsage::RENDER_ATTACHMENT | TextureUsage::COPY_SRC,
                    samples: SampleCount::One,
                    layers: 0,
                };
                [
                    Command::CreateTexture(texture, desc),
                    Command::CreateTextureView(Handle::new(at, 1), texture),
                ]
            });
            frame.commands.splice(0..0, made);
            frame
                .commands
                .extend(new.iter().map(|&(at, _)| Command::ReadTexture {
                    texture: Handle::new(at, 1),
                    into: at.into(),
                }));
            gpu.submissions.submit(&mut gpu.device, &frame);
            gpu.wait(new.len());
            self.tiles.done(number);
        }
        gpu.free(&plan.free);
        (plan, drew)
    }

    /// Shows nothing at this refresh, because it is far from the screen.
    pub fn skip(&mut self) {
        (self.layers, self.parts) = (vec![], vec![]);
    }

    /// What it shows, the lowest first. The left and top of its node in it, as the bits of floats. How
    /// many boxes in it have surfaces of their own, and for each its node, how far what it is in is
    /// moved, and its [cut](cut).
    ///
    /// Then for each layer:
    /// - how many of those boxes it is over;
    /// - how far its tiles are moved, and its [cut](cut);
    /// - how many tiles it has, and for each its edges, and its colour as 0xAARRGGBB or its texture.
    pub fn shown(&self, corner: [f32; 2]) -> Vec<i32> {
        let mut out = corner.map(|at| at.to_bits() as i32).to_vec();
        out.push(self.parts.len() as i32);
        for part in &self.parts {
            out.push(part.node as i32);
            out.extend(part.offset);
            cut(&mut out, part.clip, part.round);
        }
        for layer in &self.layers {
            out.push(layer.over as i32);
            out.extend(layer.offset);
            cut(&mut out, layer.clip, layer.round);
            out.push(layer.tiles.len() as i32);
            for tile in &layer.tiles {
                out.extend(tile.edges);
                out.push(match tile.shows {
                    Shows::Colour([red, green, blue]) => {
                        i32::from_be_bytes([255, red, green, blue])
                    }
                    Shows::Drawn(view) => view.index as i32,
                });
            }
        }
        out
    }
}

/// The left, top, right and bottom of what shows. Then 1 if a box with round corners cuts it too, with
/// that box's edges and eight radii as the bits of floats, or 0.
fn cut(out: &mut Vec<i32>, clip: [i32; 4], round: Option<Shape>) {
    out.extend(clip);
    out.push(round.is_some().into());
    if let Some(Shape { edges, corners }) = round {
        let radii = (0..4).flat_map(|at| [corners.x[at], corners.y[at]]);
        let floats = edges.into_iter().chain(radii);
        out.extend(floats.map(|float| float.to_bits() as i32));
    }
}
