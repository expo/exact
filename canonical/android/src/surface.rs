//! The page or a dialog as tiles, drawn by a GPU queue of its own.
use crate::view::log;
use exact_canonical::{Layer, RasterKey, Renderer, Scheme, Shape, Shows, Tiles};
use exact_gpu_device::*;
use exact_gpu_vulkan::VulkanDevice;
use exact_painted::Read;
use std::collections::{HashMap, HashSet};

/// The first handles of the renderer's own textures, and of the tiles.
const FIRST: u32 = 16;
const TILES: u32 = 1 << 20;

pub struct Surface {
    device: VulkanDevice,
    submissions: Submissions,
    pub tiles: Tiles,
    /// Whether the scene changed since `read`, and how the page of it was lowered. None when that
    /// has changed since.
    pub changed: bool,
    pub read: Option<Read>,
    pub lowered: Option<(Scheme, f32)>,
    /// The pictures that it waits for.
    pub asked: HashSet<RasterKey>,
    next: u32,
    layers: Vec<Layer>,
    /// The pixels of each texture that the host has not taken.
    pub drawn: HashMap<u32, Vec<u8>>,
    /// The textures that are gone since the host last asked what is shown.
    gone: Vec<i32>,
}

impl Surface {
    pub fn open() -> Result<Self, String> {
        let shader = include_bytes!(concat!(env!("OUT_DIR"), "/canonical.shader"));
        let mut device = VulkanDevice::for_readback(Capabilities::default())?;
        device.register_manifest(shader)?;
        let key = exact_gpu_manifest::decode_vulkan_manifest(shader)?
            .remove(0)
            .reflection
            .key;
        Ok(Self {
            device,
            submissions: Submissions::default(),
            tiles: Tiles::new(Renderer::new(key, Format::Rgba8Unorm, FIRST)),
            changed: true,
            read: None,
            lowered: None,
            asked: HashSet::new(),
            next: TILES,
            layers: vec![],
            drawn: HashMap::new(),
            gone: vec![],
        })
    }

    /// Plans and draws one refresh. Gives the pictures that it waits for, and whether there is more to
    /// draw though nothing else changes.
    pub fn draw(
        &mut self,
        size: Size,
        ground: Option<[u8; 3]>,
        scrolled: impl Fn(u32) -> [i32; 2],
    ) -> (Vec<RasterKey>, bool) {
        let mut new = vec![];
        let next = &mut self.next;
        let mut plan = self.tiles.plan(size, ground, scrolled, |sides| {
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
            self.submissions.submit(&mut self.device, &frame);
            self.wait(new.len());
            self.tiles.done(number);
        }
        let ends = plan.free.iter().flat_map(|view| {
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
        if !ends.commands.is_empty() {
            self.submissions.submit(&mut self.device, &ends);
        }
        self.layers = plan.layers;
        (plan.wanted, drew || plan.busy || plan.late)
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
    /// be shown again. Then for each layer:
    /// - how far its tiles are moved, and the left, top, right and bottom of what shows;
    /// - 1 if a box with round corners cuts it too, with that box's edges and eight radii as the bits of
    ///   floats, or 0;
    /// - how many tiles it has, and for each its edges, and its colour as 0xAARRGGBB or its texture.
    pub fn shown(&mut self) -> Vec<i32> {
        let mut out = vec![self.gone.len() as i32];
        out.append(&mut self.gone);
        for layer in &self.layers {
            out.extend(layer.offset);
            out.extend(layer.clip);
            out.push(layer.round.is_some().into());
            if let Some(Shape { edges, corners }) = layer.round {
                let radii = (0..4).flat_map(|at| [corners.x[at], corners.y[at]]);
                let floats = edges.into_iter().chain(radii);
                out.extend(floats.map(|float| float.to_bits() as i32));
            }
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
