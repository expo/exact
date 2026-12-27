//! Shows tiles in Core Animation's layers.
use exact_canonical::{Layer, LayerKey, Plan, Shows, Tiles};
use exact_gpu_device::*;
use exact_gpu_metal::{LayerMemory, MetalDevice};
use objc2::rc::Retained;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGColor;
use objc2_quartz_core::{CALayer, CATransaction, kCAFilterNearest};
use std::collections::{HashMap, VecDeque};

/// Textures of the renderer have the handles below, and tiles those from here on.
const FIRST: u32 = 1 << 20;
/// How many textures wait to be drawn into again.
const IDLE: usize = 3;

/// The layers that show one layer of the page.
struct Panel {
    clip: Retained<CALayer>,
    body: Retained<CALayer>,
    at: ([i32; 2], [i32; 4]),
    tiles: HashMap<[i32; 2], (Retained<CALayer>, Shows)>,
}

/// Shows a page's tiles in layers, and keeps the memory that they are drawn into.
pub struct Host {
    pub device: MetalDevice,
    submissions: Submissions,
    root: Retained<CALayer>,
    scale: f64,
    pixels: Size,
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
    /// Shows a screen of `pixels` in `root`, `scale` of them to a point.
    pub fn new(device: MetalDevice, root: Retained<CALayer>, scale: u32, pixels: Size) -> Self {
        root.setGeometryFlipped(true);
        root.setMasksToBounds(true);
        Self {
            device,
            submissions: Submissions::default(),
            root,
            scale: scale.into(),
            pixels,
            panels: HashMap::new(),
            memory: HashMap::new(),
            idle: vec![],
            next: FIRST,
            flying: VecDeque::new(),
        }
    }

    fn place(&self, layer: &CALayer, edges: [i32; 4]) {
        let [left, top, right, bottom] = edges.map(|edge| f64::from(edge) / self.scale);
        layer.setPosition(CGPoint::new(left, top));
        layer.setBounds(CGRect::new(
            CGPoint::ZERO,
            CGSize::new(right - left, bottom - top),
        ));
    }

    /// Plans a refresh over a white screen, draws what it asks for and shows what is drawn.
    /// Gives the plan, whose layers are those shown.
    pub fn refresh(&mut self, tiles: &mut Tiles, scrolled: impl Fn(u32) -> [i32; 2]) -> Plan {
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
        let mut plan = tiles.plan(self.pixels, [255; 3], scrolled, |size| {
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
                let (clip, body) = (layer(), layer());
                clip.setMasksToBounds(true);
                clip.addSublayer(&body);
                self.root.addSublayer(&clip);
                Panel {
                    clip,
                    body,
                    at: ([0; 2], [0; 4]),
                    tiles: HashMap::new(),
                }
            });
            if panel.at != (page.offset, page.clip) {
                if panel.at.1 != page.clip {
                    self.place(&panel.clip, page.clip);
                }
                let by = [0, 1].map(|i| f64::from(page.offset[i] - page.clip[i]) / self.scale);
                panel.body.setPosition(CGPoint::new(by[0], by[1]));
                panel.at = (page.offset, page.clip);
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
                if held.is_some_and(|(_, shows)| *shows == tile.shows) {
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
                panel.tiles.insert(tile.at, (layer, tile.shows));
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
