//! The tiles of a page and of the dialogs over it, and the visuals that show them in a window.
use crate::tree::{Error, Paper, Surface, Tree, Visual};
use exact_gpu_d3d11::D3d11Device;
use exact_gpu_device::*;
use exact_uniform::{Layer, LayerKey, Memory, Plan, Renderer, Shape, Shows, Tile, Tiles};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    mem,
};
use windows::Win32::Foundation::HWND;

/// The handles of what every renderer draws with, the first of the renderers', each of which has a range,
/// and the first of the tiles'.
const KIT: u32 = 1;
const FIRST: u32 = 16;
const RANGE: u32 = 1 << 20;
const TILES: u32 = 1 << 30;
/// How many surfaces wait to be drawn into again.
const IDLE: usize = 4;
const FORMAT: Format = Format::Rgba8Unorm;
/// How far, in device pixels, the ground goes. A window that grows shows it before it is laid out anew.
const FAR: i32 = 1 << 14;

type Size2 = [u32; 2];

/// The visuals of one layer of the page: `body` moves in `clip`.
struct Panel {
    clip: Visual,
    body: Visual,
    at: Option<([i32; 2], [i32; 4], Option<Shape>)>,
    tiles: HashMap<[i32; 2], (Visual, Tile)>,
}

/// The page, or a dialog or popover over it.
struct Stage {
    tiles: Tiles,
    /// Holds its ground, and the layers that it shows, the lowest first.
    all: Visual,
    corner: [i32; 2],
    ground: Option<([u8; 3], Visual)>,
    order: Vec<LayerKey>,
    panels: HashMap<LayerKey, Panel>,
}

/// What a window shows one above the other, each by the number that the caller gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Level {
    /// The tiles of a page.
    Page(u32),
    /// Pixels that the caller draws.
    Paper(u32),
}

/// Shows the tiles of pages in a window.
pub struct Host {
    device: D3d11Device,
    submissions: Submissions,
    page: ShaderKey,
    renderers: u32,
    tree: Tree,
    /// Whether the compositor was not yet told all that changed.
    changed: bool,
    levels: Vec<Level>,
    stages: HashMap<u32, Stage>,
    /// Stages that show nothing, for the next dialogs.
    spare: Vec<Stage>,
    papers: HashMap<u32, (Paper, Visual)>,
    surfaces: HashMap<u32, Surface>,
    /// Those that no tile shows, with their numbers, the longest idle first.
    idle: VecDeque<(u32, Surface)>,
    colours: HashMap<[u8; 3], Surface>,
    next: u32,
    /// Textures that tiles are drawn in, before a surface has a copy.
    drafts: Vec<(u32, Size2)>,
    /// The plans whose frames the GPU has not done, the oldest first, each with its stage.
    flying: VecDeque<(u32, u64)>,
}

/// Names what tiles are drawn in.
struct Pool<'a> {
    next: &'a mut u32,
    idle: &'a mut VecDeque<(u32, Surface)>,
    surfaces: &'a mut HashMap<u32, Surface>,
    textures: bool,
    /// Those that a frame draws in, with their sizes.
    made: Vec<(u32, Size2)>,
}

impl Memory for Pool<'_> {
    /// A shared texture cannot be offered to the system without a keyed mutex
    /// (<https://learn.microsoft.com/windows/win32/api/dxgi1_2/nf-dxgi1_2-idxgidevice2-offerresources>).
    const TAKEN: bool = false;
    /// Drivers give a texture whole blocks, of up to 4 MB, so fewer and larger ones take less memory.
    const TILES: i32 = 4;
    const AHEAD: i32 = 2;

    fn target(&mut self, size: Size2) -> Handle<TextureView> {
        let free = |(_, surface): &(u32, Surface)| surface.size == size && surface.is_free();
        let again = self.idle.iter().position(free).filter(|_| self.textures);
        let number = match again.and_then(|at| self.idle.remove(at)) {
            Some((number, surface)) => {
                self.surfaces.insert(number, surface);
                number
            }
            None => {
                *self.next += 1;
                *self.next
            }
        };
        self.made.push((number, size));
        Handle::new(number, 1)
    }
}

impl Host {
    /// Shows pages in a window, over what the window has and under its child windows. The window's own
    /// thread need not be the one that this and later calls are on. `page` names the shader of the
    /// renderer, which the device has.
    pub fn new(device: D3d11Device, page: ShaderKey, window: HWND) -> Result<Self, String> {
        let tree = Tree::new(&device.dxgi(), window).map_err(|e| e.to_string())?;
        let mut host = Self {
            tree,
            device,
            submissions: Submissions::default(),
            page,
            renderers: 0,
            changed: false,
            levels: vec![],
            stages: HashMap::new(),
            spare: vec![],
            papers: HashMap::new(),
            surfaces: HashMap::new(),
            idle: VecDeque::new(),
            colours: HashMap::new(),
            next: TILES,
            drafts: vec![],
            flying: VecDeque::new(),
        };
        let mut frame = Frame {
            commands: vec![],
            bytes: vec![],
        };
        Renderer::make(&mut frame, page, FORMAT, KIT);
        host.submit(&frame)?;
        Ok(host)
    }

    /// Shows these from the next [`Self::commit`] on, the lowest first, and lets go of all others.
    pub fn stack(&mut self, levels: &[Level]) -> Result<(), String> {
        if self.levels == levels {
            return Ok(());
        }
        let stays: HashSet<Level> = levels.iter().copied().collect();
        for level in mem::replace(&mut self.levels, levels.to_vec()) {
            match level {
                _ if stays.contains(&level) => {}
                Level::Page(page) => self.close(page),
                Level::Paper(paper) => drop(self.papers.remove(&paper)),
            }
        }
        for level in levels {
            self.open(*level).map_err(|e| e.to_string())?;
        }
        let visuals = levels.iter().map(|level| match level {
            Level::Page(page) => &self.stages[page].all,
            Level::Paper(paper) => &self.papers[paper].1,
        });
        let shown = self.tree.root().hold(&visuals.collect::<Vec<_>>());
        self.changed = true;
        shown.map_err(|e| e.to_string())
    }

    fn open(&mut self, level: Level) -> Result<(), Error> {
        match level {
            Level::Page(page) if !self.stages.contains_key(&page) => {
                let stage = match self.spare.pop() {
                    Some(stage) => stage,
                    None => {
                        let first = FIRST + self.renderers * RANGE;
                        self.renderers += 1;
                        let renderer = Renderer::new(self.page, FORMAT, first);
                        Stage {
                            tiles: Tiles::new(renderer.with(KIT).on(Capabilities::BASE_INSTANCE)),
                            all: self.tree.visual()?,
                            corner: [0; 2],
                            ground: None,
                            order: vec![],
                            panels: HashMap::new(),
                        }
                    }
                };
                self.stages.insert(page, stage);
            }
            Level::Paper(paper) if !self.papers.contains_key(&paper) => {
                let visual = self.tree.visual()?;
                self.papers.insert(paper, (self.tree.paper()?, visual));
            }
            _ => {}
        }
        Ok(())
    }

    fn close(&mut self, page: u32) {
        self.device.finish();
        while self.is_drawing() {
            self.done();
        }
        let Some(mut stage) = self.stages.remove(&page) else {
            return;
        };
        let tiles = stage.tiles.clear();
        self.free(tiles.iter().map(|view| view.index));
        // Letting go of visuals does not fail while the device is there, which the next frame finds out.
        let _ = stage.all.hold(&[]);
        stage.panels.clear();
        stage.order.clear();
        stage.ground = None;
        self.spare.push(stage);
    }

    /// The tiles of a page that is shown.
    pub fn tiles(&mut self, page: u32) -> &mut Tiles {
        &mut self
            .stages
            .get_mut(&page)
            .expect("a page of the stack")
            .tiles
    }

    /// Writes `rows` of pixels, each `0xAARRGGBB` and premultiplied, to boxes of a paper of `size` device
    /// pixels. What was never written shows nothing, and so does a new size of paper.
    pub fn write<'a>(
        &mut self,
        paper: u32,
        size: [u32; 2],
        patches: impl Iterator<Item = ([i32; 4], &'a [u32])>,
    ) -> Result<(), String> {
        let (paper, visual) = self.papers.get_mut(&paper).expect("a paper of the stack");
        let write = || {
            if paper.fit(size)? {
                visual.show_paper(paper)?;
                self.changed = true;
            }
            for (edges, pixels) in patches {
                paper.draw(edges, |into, at| {
                    self.device.write_out(edges, pixels, into, at)
                })?;
                self.changed = true;
            }
            Ok(())
        };
        write().map_err(|e: Error| e.to_string())
    }

    /// Whether the GPU has not done all that it was given.
    pub fn is_drawing(&self) -> bool {
        !self.flying.is_empty()
    }

    fn submit(&mut self, frame: &Frame) -> Result<(), String> {
        self.submissions.submit(&mut self.device, frame);
        self.hear()
    }

    /// Reads what the device answers.
    fn hear(&mut self) -> Result<(), String> {
        for reply in self.device.poll() {
            match reply.body {
                ReplyBody::Committed | ReplyBody::PassTime { .. } | ReplyBody::PipelineReady(_) => {
                }
                other => return Err(format!("{other:?}")),
            }
        }
        Ok(())
    }

    /// Says that the oldest frame that was flying is done.
    fn done(&mut self) {
        if let Some((page, plan)) = self.flying.pop_front()
            && let Some(stage) = self.stages.get_mut(&page)
        {
            stage.tiles.done(plan);
        }
    }

    /// Plans a refresh of a page that has `corner` at the left top of a window of `size`, over `ground` or
    /// over what is behind it. Draws what it asks for and shows what is drawn from the next
    /// [`Self::commit`] on. Gives the plan, whose layers are those shown.
    pub fn refresh(
        &mut self,
        page: u32,
        (size, corner): (Size, [i32; 2]),
        ground: Option<[u8; 3]>,
        scrolled: impl Fn(u32) -> [i32; 2],
    ) -> Result<Plan, String> {
        self.hear()?;
        while self.flying.len() > self.device.frames_in_flight() {
            self.done();
        }
        let mut stage = self.stages.remove(&page).expect("a page of the stack");
        stage.tiles.look_at(corner);
        while let Some(frame) = stage.tiles.feed() {
            self.submit(&frame)?;
            stage.tiles.reuse(frame);
        }
        let mut plan = self.plan((page, &mut stage), size, ground, &scrolled)?;
        if plan.urgent {
            // The compositor waits for what a surface has, so the GPU's work can show at once.
            self.flying.retain(|(of, number)| {
                let mine = *of == page;
                if mine {
                    stage.tiles.done(*number);
                }
                !mine
            });
            let first = plan;
            plan = self.plan((page, &mut stage), size, ground, &scrolled)?;
            plan.wanted.extend(first.wanted);
            plan.free.extend(first.free);
        }
        let shown = self.show(&mut stage, &plan.layers, corner, ground);
        self.stages.insert(page, stage);
        shown.map_err(|e| e.to_string())?;
        self.free(plan.free.iter().map(|view| view.index));
        self.end(IDLE)?;
        Ok(plan)
    }

    /// Keeps the surfaces of tiles that show no more.
    fn free(&mut self, tiles: impl Iterator<Item = u32>) {
        for tile in tiles {
            let surface = self.surfaces.remove(&tile);
            self.idle.extend(surface.map(|surface| (tile, surface)));
        }
    }

    /// Lets go of idle surfaces but for the last `keep`.
    fn end(&mut self, keep: usize) -> Result<(), String> {
        let over = self.idle.len().saturating_sub(keep);
        let gone: Vec<u32> = self.idle.drain(..over).map(|(number, _)| number).collect();
        if !self.tree.shows_textures() || gone.is_empty() {
            return Ok(());
        }
        self.submit(&Frame {
            commands: gone.into_iter().flat_map(destroyed).collect(),
            bytes: vec![],
        })
    }

    /// Lets go of what only the next scroll could use.
    pub fn rest(&mut self) -> Result<(), String> {
        let mut frames = vec![];
        for stage in self.stages.values_mut().chain(&mut self.spare) {
            frames.push(stage.tiles.forget());
            stage.tiles.trim();
        }
        let drafts = self
            .drafts
            .drain(..)
            .flat_map(|(draft, _)| destroyed(draft));
        frames.push(Frame {
            commands: drafts.collect(),
            bytes: vec![],
        });
        for frame in frames.iter().filter(|frame| !frame.commands.is_empty()) {
            self.submit(frame)?;
        }
        self.end(0)
    }

    /// Shows all that changed since the last call, at once.
    pub fn commit(&mut self) -> Result<(), String> {
        match mem::take(&mut self.changed) {
            true => self.tree.commit().map_err(|e| e.to_string()),
            false => Ok(()),
        }
    }

    fn plan(
        &mut self,
        (page, stage): (u32, &mut Stage),
        size: Size,
        ground: Option<[u8; 3]>,
        scrolled: impl Fn(u32) -> [i32; 2],
    ) -> Result<Plan, String> {
        let textures = self.tree.shows_textures();
        let mut pool = Pool {
            next: &mut self.next,
            idle: &mut self.idle,
            surfaces: &mut self.surfaces,
            textures,
            made: vec![],
        };
        let mut plan = stage.tiles.plan(size, ground, scrolled, &mut pool);
        let made = pool.made;
        if let Some((number, mut frame)) = plan.frame.take() {
            let draws = frame.commands.contains(&Command::EndRenderPass);
            let mut drawn = vec![];
            match textures {
                true => self.make(&mut frame, &made)?,
                false => drawn = self.redirect(&mut frame, &made),
            }
            self.submit(&frame)?;
            stage.tiles.reuse(frame);
            for (tile, draft, size, opaque) in drawn {
                self.keep(tile, draft, size, opaque)
                    .map_err(|e| e.to_string())?;
            }
            if draws {
                self.flying.push_back((page, number));
            }
        }
        Ok(plan)
    }

    /// Has a frame make the textures of its tiles that are new.
    fn make(&mut self, frame: &mut Frame, made: &[(u32, Size2)]) -> Result<(), String> {
        let mut new = vec![];
        for (tile, size) in made {
            if !self.surfaces.contains_key(tile) {
                let memory = self.device.layer_memory(*size)?;
                self.device.draw_into(Handle::new(*tile, 1), &memory);
                let surface = self.tree.texture(&memory.0, *size);
                self.surfaces
                    .insert(*tile, surface.map_err(|e| e.to_string())?);
                new.extend(draft(*tile, *size));
            }
        }
        for command in &frame.commands {
            let Command::BeginRenderPass(pass) = command else {
                continue;
            };
            for target in &pass.colors {
                if let Some(surface) = self.surfaces.get_mut(&target.view.index) {
                    let set = surface.set_opaque(is_opaque(target));
                    set.map_err(|e| e.to_string())?;
                }
            }
        }
        frame.commands.splice(0..0, new);
        Ok(())
    }

    /// Has a frame draw its tiles into drafts, and gives each tile with its draft, its size, and whether it
    /// shows nothing of what is behind it.
    fn redirect(
        &mut self,
        frame: &mut Frame,
        made: &[(u32, Size2)],
    ) -> Vec<(u32, u32, Size2, bool)> {
        let mut drawn = vec![];
        let mut used = vec![false; self.drafts.len()];
        let mut new = vec![];
        for command in &mut frame.commands {
            let Command::BeginRenderPass(pass) = command else {
                continue;
            };
            let [target] = &mut pass.colors[..] else {
                continue;
            };
            let Some((tile, size)) = made.iter().find(|(at, _)| *at == target.view.index) else {
                continue;
            };
            let free = (0..used.len()).find(|at| !used[*at] && self.drafts[*at].1 == *size);
            let at = free.unwrap_or_else(|| {
                self.next += 1;
                self.drafts.push((self.next, *size));
                used.push(false);
                new.extend(draft(self.next, *size));
                used.len() - 1
            });
            used[at] = true;
            let opaque =
                matches!(target.load, ColorLoad::Clear([.., alpha]) if alpha.value() == 1.);
            target.view = Handle::new(self.drafts[at].0, 1);
            drawn.push((*tile, self.drafts[at].0, *size, opaque));
        }
        // Tiles of another size are seldom drawn again.
        let mut at = 0;
        self.drafts.retain(|(index, _)| {
            at += 1;
            let stays = drawn.is_empty() || used[at - 1];
            if !stays {
                new.extend(destroyed(*index));
            }
            stays
        });
        frame.commands.splice(0..0, new);
        drawn
    }

    /// Copies a draft into a surface, which is the tile's from now on.
    fn keep(&mut self, tile: u32, draft: u32, size: Size2, opaque: bool) -> Result<(), Error> {
        let same = |(_, surface): &(u32, Surface)| surface.size == size && surface.opaque == opaque;
        let surface = match self.idle.iter().position(same) {
            Some(at) => self.idle.remove(at).expect("an idle surface").1,
            None => self.tree.surface(size, opaque)?,
        };
        surface.draw(|into, at| self.device.copy_out(Handle::new(draft, 1), into, at))?;
        self.surfaces.insert(tile, surface);
        Ok(())
    }

    /// A surface of one pixel, which a visual makes as large as it is to be.
    fn colour(&mut self, colour: [u8; 3]) -> Result<Surface, Error> {
        if let Some(surface) = self.colours.get(&colour) {
            return Ok(surface.clone());
        }
        let surface = self.tree.surface([1, 1], true)?;
        surface.draw(|into, at| self.device.fill_out(colour, into, at))?;
        self.colours.insert(colour, surface.clone());
        Ok(surface)
    }

    /// Shows layers over the ground. Only what changed is told to the compositor.
    fn show(
        &mut self,
        stage: &mut Stage,
        layers: &[Layer],
        corner: [i32; 2],
        ground: Option<[u8; 3]>,
    ) -> Result<(), Error> {
        let mut order: Vec<LayerKey> = layers.iter().map(|layer| layer.key).collect();
        let regrounded = stage.ground.as_ref().map(|(colour, _)| *colour) != ground;
        if regrounded {
            stage.ground = None;
            if let Some(ground) = ground {
                let surface = self.colour(ground)?;
                let visual = self.tree.visual()?;
                visual.show(&surface)?;
                visual.place([-FAR, -FAR, FAR, FAR], surface.size)?;
                stage.ground = Some((ground, visual));
            }
        }
        for layer in layers {
            if !stage.panels.contains_key(&layer.key) {
                let (clip, body) = (self.tree.visual()?, self.tree.visual()?);
                clip.hold(&[&body])?;
                let panel = Panel {
                    clip,
                    body,
                    at: None,
                    tiles: HashMap::new(),
                };
                stage.panels.insert(layer.key, panel);
            }
        }
        if regrounded || stage.order != order {
            stage.panels.retain(|key, _| order.contains(key));
            let ground = stage.ground.iter().map(|(_, visual)| visual);
            let layers = order.iter().map(|key| &stage.panels[key].clip);
            stage.all.hold(&ground.chain(layers).collect::<Vec<_>>())?;
            mem::swap(&mut stage.order, &mut order);
            self.changed = true;
        }
        if mem::replace(&mut stage.corner, corner) != corner {
            stage.all.offset(corner.map(|side| -side))?;
            self.changed = true;
        }
        for (at, layer) in layers.iter().enumerate() {
            let mut panel = stage
                .panels
                .remove(&layer.key)
                .expect("a panel of the layer");
            // Only the ground is behind the lowest layer, and it shows the same.
            let shown = self.panel(&mut panel, layer, ground.filter(|_| at == 0));
            stage.panels.insert(layer.key, panel);
            shown?;
        }
        Ok(())
    }

    /// Shows a layer, but for the tiles that are all of the colour `behind` it.
    fn panel(
        &mut self,
        panel: &mut Panel,
        layer: &Layer,
        behind: Option<[u8; 3]>,
    ) -> Result<(), Error> {
        let at = (layer.offset, layer.clip, layer.round);
        let before = panel.at.replace(at);
        self.changed |= before != Some(at);
        if before.map(|(_, clip, round)| (clip, round)) != Some((layer.clip, layer.round)) {
            self.tree
                .clip(&panel.clip, layer.clip, layer.round.as_ref())?;
        }
        if before.map(|(offset, ..)| offset) != Some(layer.offset) {
            panel.body.offset(layer.offset)?;
        }
        let behind = behind.map(Shows::Colour);
        let shows = |tile: &&Tile| Some(tile.shows) != behind;
        let mut gone = vec![];
        panel.tiles.retain(|at, (visual, _)| {
            let stays = layer.tiles.iter().filter(shows).any(|tile| tile.at == *at);
            if !stays {
                gone.push(visual.clone());
            }
            stays
        });
        self.changed |= !gone.is_empty();
        for tile in layer.tiles.iter().filter(shows) {
            let held = panel.tiles.get(&tile.at);
            if held.is_some_and(|(_, held)| held == tile) {
                continue;
            }
            let visual = match held {
                Some((visual, _)) => visual.clone(),
                None => match gone.pop() {
                    Some(visual) => visual,
                    None => {
                        let visual = self.tree.visual()?;
                        panel.body.add(&visual)?;
                        visual
                    }
                },
            };
            let surface = match tile.shows {
                Shows::Drawn(view) => self.surfaces[&view.index].clone(),
                Shows::Colour(colour) => self.colour(colour)?,
            };
            visual.show(&surface)?;
            visual.place(tile.edges, surface.size)?;
            self.changed = true;
            panel.tiles.insert(tile.at, (visual, tile.clone()));
        }
        for visual in gone {
            panel.body.drop(&visual)?;
        }
        Ok(())
    }
}

/// What makes a draft.
fn draft(index: u32, [width, height]: Size2) -> [Command; 2] {
    let desc = TextureDesc {
        size: Size { width, height },
        format: FORMAT,
        usage: TextureUsage::RENDER_ATTACHMENT | TextureUsage::COPY_SRC,
        samples: SampleCount::One,
        layers: 0,
    };
    [
        Command::CreateTexture(Handle::new(index, 1), desc),
        Command::CreateTextureView(Handle::new(index, 1), Handle::new(index, 1)),
    ]
}

fn destroyed(index: u32) -> [Command; 2] {
    [Kind::TextureView, Kind::Texture].map(|kind| Command::Destroy(kind, Handle::new(index, 1)))
}

fn is_opaque(target: &ColorAttachment) -> bool {
    matches!(target.load, ColorLoad::Clear([.., alpha]) if alpha.value() == 1.)
}
