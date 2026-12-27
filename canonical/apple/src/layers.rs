//! Shows tiles in Core Animation's layers.
use exact_canonical::{Layer, LayerKey, Plan, Shape, Shows, Tile, Tiles};
use exact_gpu_device::*;
use exact_gpu_metal::{LayerMemory, MetalDevice};
use objc2::rc::Retained;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGColor;
use objc2_quartz_core::{CACornerMask, CALayer, CATransaction, kCAFilterNearest};
use std::collections::{HashMap, VecDeque};

/// Textures of the renderer have the handles below, and tiles those from here on.
const FIRST: u32 = 1 << 20;
/// How many textures wait to be drawn into again.
const IDLE: usize = 3;

/// The layers that show one layer of the page: `body` in `round` in `clip`.
struct Panel {
    clip: Retained<CALayer>,
    round: Retained<CALayer>,
    body: Retained<CALayer>,
    at: Option<([i32; 2], [i32; 4], Option<Shape>)>,
    tiles: HashMap<[i32; 2], (Retained<CALayer>, Tile)>,
}

/// Shows a page's tiles in layers, and keeps the memory that they are drawn into.
pub struct Host {
    pub device: MetalDevice,
    submissions: Submissions,
    root: Retained<CALayer>,
    size: Size,
    scale: f64,
    panels: HashMap<LayerKey, Panel>,
    memory: HashMap<u32, (LayerMemory, [u32; 2])>,
    idle: Vec<u32>,
    next: u32,
    /// The plans whose frames the GPU has not done, the oldest first.
    flying: VecDeque<u64>,
}

fn layer() -> Retained<CALayer> {
    let layer = CALayer::new();
    layer.setAnchorPoint(CGPoint::ZERO);
    // SAFETY: Core Animation's names for its filters live as long as the process.
    unsafe {
        layer.setMagnificationFilter(kCAFilterNearest);
        layer.setMinificationFilter(kCAFilterNearest);
    }
    layer
}

impl Host {
    /// Shows a page in `root`, whose sublayers nothing else changes. Its y axis runs down.
    pub fn new(device: MetalDevice, root: Retained<CALayer>) -> Self {
        root.setMasksToBounds(true);
        Self {
            device,
            submissions: Submissions::default(),
            root,
            size: Size {
                width: 0,
                height: 0,
            },
            scale: 1.,
            panels: HashMap::new(),
            memory: HashMap::new(),
            idle: vec![],
            next: FIRST,
            flying: VecDeque::new(),
        }
    }

    /// Shows a screen of `size` device pixels from the next refresh on, `scale` of them to a point.
    pub fn fit(&mut self, size: Size, scale: f64) {
        self.size = size;
        if self.scale != scale {
            self.scale = scale;
            for (_, panel) in self.panels.drain() {
                panel.clip.removeFromSuperlayer();
            }
        }
    }

    /// Whether the GPU has not done all that it was given.
    pub fn is_drawing(&self) -> bool {
        !self.flying.is_empty()
    }

    fn place(&self, layer: &CALayer, edges: [i32; 4]) {
        let [left, top, right, bottom] = edges.map(|edge| f64::from(edge) / self.scale);
        layer.setPosition(CGPoint::new(left, top));
        layer.setBounds(CGRect::new(
            CGPoint::ZERO,
            CGSize::new(right - left, bottom - top),
        ));
    }

    /// Plans a refresh over `ground`, draws what it asks for and shows what is drawn.
    /// Gives the plan, whose layers are those shown.
    pub fn refresh(
        &mut self,
        tiles: &mut Tiles,
        ground: [u8; 3],
        scrolled: impl Fn(u32) -> [i32; 2],
    ) -> Plan {
        for reply in self.device.poll() {
            match reply.body {
                ReplyBody::Committed | ReplyBody::PassTime { .. } | ReplyBody::PipelineReady(_) => {
                }
                other => panic!("{other:?}"),
            }
        }
        while self.flying.len() > self.device.commands_in_flight() {
            tiles.done(self.flying.pop_front().unwrap());
        }
        let mut made = vec![];
        let mut plan = tiles.plan(self.size, ground, scrolled, |size| {
            let ready = |at: &u32| {
                let (memory, of) = &self.memory[at];
                *of == size && !memory.is_in_use()
            };
            if let Some(at) = self.idle.iter().position(ready) {
                return Handle::new(self.idle.remove(at), 1);
            }
            let at = self.next;
            self.next += 1;
            let memory = LayerMemory::new(size).unwrap();
            self.device.draw_into(Handle::new(at, 1), &memory);
            self.memory.insert(at, (memory, size));
            let desc = TextureDesc {
                size: Size {
                    width: size[0],
                    height: size[1],
                },
                format: Format::Bgra8Unorm,
                usage: TextureUsage::RENDER_ATTACHMENT,
                samples: SampleCount::One,
                layers: 0,
            };
            made.extend([
                Command::CreateTexture(Handle::new(at, 1), desc),
                Command::CreateTextureView(Handle::new(at, 1), Handle::new(at, 1)),
            ]);
            Handle::new(at, 1)
        });
        if let Some((number, mut frame)) = plan.frame.take() {
            let draws = frame.commands.contains(&Command::EndRenderPass);
            frame.commands.splice(0..0, made);
            self.submissions.submit(&mut self.device, &frame);
            if draws {
                self.flying.push_back(number);
            }
            tiles.reuse(frame);
        }
        self.show(&plan.layers);
        self.idle.extend(plan.free.iter().map(|view| view.index));
        self.trim();
        plan
    }

    fn show(&mut self, layers: &[Layer]) {
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.panels.retain(|key, panel| {
            let stays = layers.iter().any(|layer| layer.key == *key);
            if !stays {
                panel.clip.removeFromSuperlayer();
            }
            stays
        });
        for (order, page) in layers.iter().enumerate() {
            let mut panel = self.panels.remove(&page.key).unwrap_or_else(|| {
                let (clip, round, body) = (layer(), layer(), layer());
                clip.setMasksToBounds(true);
                clip.addSublayer(&round);
                round.addSublayer(&body);
                self.root.addSublayer(&clip);
                Panel {
                    clip,
                    round,
                    body,
                    at: None,
                    tiles: HashMap::new(),
                }
            });
            let at = Some((page.offset, page.clip, page.round));
            if panel.at != at {
                let clip = page.clip;
                let round = page
                    .round
                    .map_or(clip, |it| it.edges.map(|edge| edge as i32));
                self.place(&panel.clip, clip);
                self.place(
                    &panel.round,
                    std::array::from_fn(|i| round[i] - clip[i % 2]),
                );
                let corners = page.round.unwrap_or_default().corners.x;
                let radius = corners.into_iter().fold(0., f32::max);
                let masks = [
                    CACornerMask::LayerMinXMinYCorner,
                    CACornerMask::LayerMaxXMinYCorner,
                    CACornerMask::LayerMaxXMaxYCorner,
                    CACornerMask::LayerMinXMaxYCorner,
                ];
                let round_ones = masks.into_iter().zip(corners).filter(|(_, by)| *by > 0.);
                panel.round.setMasksToBounds(radius > 0.);
                panel.round.setCornerRadius(f64::from(radius) / self.scale);
                panel
                    .round
                    .setMaskedCorners(round_ones.map(|(corner, _)| corner).collect());
                let by = [0, 1].map(|i| f64::from(page.offset[i] - round[i]) / self.scale);
                panel.body.setPosition(CGPoint::new(by[0], by[1]));
                panel.at = at;
            }
            panel.clip.setZPosition(order as f64);
            panel.tiles.retain(|at, (layer, _)| {
                let stays = page.tiles.iter().any(|tile| tile.at == *at);
                if !stays {
                    layer.removeFromSuperlayer();
                }
                stays
            });
            for tile in &page.tiles {
                let held = panel.tiles.get(&tile.at);
                if held.is_some_and(|(_, held)| held == tile) {
                    continue;
                }
                let layer = held.map_or_else(
                    || {
                        let layer = layer();
                        panel.body.addSublayer(&layer);
                        layer
                    },
                    |(layer, _)| layer.clone(),
                );
                self.place(&layer, tile.edges);
                layer.setOpaque(tile.opaque);
                match tile.shows {
                    Shows::Drawn(view) => self.memory[&view.index].0.show_in(&layer),
                    Shows::Colour(colour) => {
                        let [red, green, blue] = colour.map(|part| f64::from(part) / 255.);
                        layer.setBackgroundColor(Some(&CGColor::new_srgb(red, green, blue, 1.)));
                        // SAFETY: A layer may have no contents.
                        unsafe { layer.setContents(None) };
                    }
                }
                panel.tiles.insert(tile.at, (layer, tile.clone()));
            }
            self.panels.insert(page.key, panel);
        }
        CATransaction::commit();
    }

    /// Ends the textures that have waited longest, past the few that a scroll takes up again.
    fn trim(&mut self) {
        let over = self.idle.len().saturating_sub(IDLE);
        let commands = self.idle.drain(..over).flat_map(|at| {
            self.memory.remove(&at);
            [
                Command::Destroy(Kind::TextureView, Handle::new(at, 1)),
                Command::Destroy(Kind::Texture, Handle::new(at, 1)),
            ]
        });
        let commands: Vec<_> = commands.collect();
        if !commands.is_empty() {
            let bytes = vec![];
            let frame = Frame { commands, bytes };
            self.submissions.submit(&mut self.device, &frame);
        }
    }
}
