//! What a window shows, as tiles.
use crate::{
    Memory,
    gpu::{Gpu, Targets},
};
use exact_gpu_device::{Handle, Size, TextureView};
use exact_uniform::{
    Encoded, Kept, Layer, Live, QuickMap, QuickSet, RasterKey, Sheet, State, Tiles, Workers,
    uncover,
};
use std::{collections::VecDeque, mem, path::PathBuf};

/// How many textures a surface keeps to draw other tiles into, as many as a fast scroll needs.
const IDLE: usize = 4;
/// After how many refreshes nothing reads a texture that the window no longer shows.
const READ: u64 = 4;
/// After how many bytes of pictures a refresh leaves the others for the next.
const GIVEN: usize = 4 << 20;

/// The tiles of a page, or of a dialog over it.
struct Surface {
    tiles: Tiles,
    live: Live,
    /// The states that elements are in.
    states: Vec<(State, u32)>,
    asked: QuickSet<RasterKey>,
    scrolled: QuickMap<u32, [i32; 2]>,
    /// The plans whose frames the GPU has not done, the oldest first, each with the frame's number.
    flying: VecDeque<(u64, u64)>,
    layers: Vec<Layer>,
    /// Textures that nothing shows, the oldest last, each with its size and the refresh that left it.
    idle: VecDeque<(u32, [u32; 2], u64)>,
    refreshes: u64,
}

impl Surface {
    fn complete(&mut self, done: u64) {
        while let Some((plan, _)) = self.flying.pop_front_if(|(_, by)| *by <= done) {
            self.tiles.done(plan);
        }
    }

    /// Plans once, and gives the GPU what that has to draw. Whether that is on the screen, and whether
    /// there is more to do. `free` gets the textures that nothing shows or draws into again.
    fn plan<P: Encoded>(
        &mut self,
        (gpu, workers): (&mut Gpu, &mut Workers<P>),
        (size, ground): (Size, Option<[u8; 3]>),
        (gone, free): (&mut Vec<u32>, &mut Vec<u32>),
    ) -> (bool, bool) {
        self.complete(gpu.done());
        if let Some(frame) = gpu.used() {
            self.tiles.reuse(frame);
        }
        let mut into = Targets::default();
        let (idle, now, scrolled) = (&mut self.idle, self.refreshes, &self.scrolled);
        let scrolled = |node: u32| scrolled.get(&node).copied().unwrap_or_default();
        let mut target = |sides: [u32; 2]| {
            let ready = |(_, of, since): &_| *of == sides && since + READ <= now;
            if let Some(at) = idle.iter().rposition(ready) {
                let (at, ..) = idle.remove(at).expect("an idle texture");
                gone.push(at);
                into.all.push((at, sides));
                return Handle::new(at, 1);
            }
            let at = gpu.texture();
            into.all.push((at, sides));
            into.new.push(at);
            Handle::new(at, 1)
        };
        let mut plan = self.tiles.plan(size, ground, scrolled, &mut target);
        if let Some((number, frame)) = plan.frame.take() {
            self.flying.push_back((number, gpu.give(frame, into)));
        }
        for view in &plan.free {
            match gpu.drawn.get(&view.index) {
                // The window reads the copy, and never the texture.
                Some(Memory::Copied(size, _)) => {
                    self.idle
                        .push_front((view.index, *size, now.saturating_sub(READ)));
                    gpu.drawn.remove(&view.index);
                    gone.push(view.index);
                }
                Some(memory) => self.idle.push_front((view.index, memory.size(), now)),
                None => free.push(view.index),
            }
        }
        let extra = self.idle.split_off(self.idle.len().min(IDLE));
        free.extend(extra.into_iter().map(|(at, ..)| at));
        let there = plan.wanted.iter().filter(|key| workers.has(key));
        self.asked.extend(there);
        workers.ask(plan.wanted);
        self.layers = plan.layers;
        uncover(&mut self.layers);
        (plan.urgent, plan.busy || plan.late)
    }
}

pub struct View<P> {
    gpu: Gpu,
    workers: Workers<Kept<P>>,
    surfaces: QuickMap<u32, Surface>,
    /// Surfaces that show nothing, for the next dialogs.
    spare: Vec<Surface>,
    /// The number of the next surface.
    next: u32,
    /// The textures that show other pixels, or none, since the window last asked.
    gone: Vec<u32>,
}

impl<P: Encoded> View<P> {
    /// Opens a view that keeps its compiled shaders in the file `cache`. `read` are the DRM modifiers of
    /// [`LayerMemory::FOURCC`] that the window reads.
    pub fn open(cache: PathBuf, read: Vec<u64>) -> Result<Self, String> {
        Ok(Self {
            gpu: Gpu::open(cache, read)?,
            workers: Workers::start(|| ()),
            surfaces: QuickMap::default(),
            spare: vec![],
            next: 0,
            gone: vec![],
        })
    }

    /// Whether a GPU draws the tiles, and not the processor. This waits until the device is open.
    pub fn has_gpu(&mut self) -> bool {
        self.gpu.real()
    }

    /// Adds a surface with tiles of its own, for the page or a dialog, and gives its number.
    pub fn surface(&mut self) -> u32 {
        let surface = self.spare.pop().unwrap_or_else(|| Surface {
            tiles: Tiles::new(self.gpu.renderer()),
            live: Live::default(),
            states: vec![],
            asked: QuickSet::default(),
            scrolled: QuickMap::default(),
            flying: VecDeque::new(),
            layers: vec![],
            idle: VecDeque::new(),
            refreshes: 0,
        });
        self.next += 1;
        self.surfaces.insert(self.next, surface);
        self.next
    }

    /// Lets go of a surface and of what it shows.
    pub fn close(&mut self, surface: u32) {
        let Some(mut closed) = self.surfaces.remove(&surface) else {
            return;
        };
        self.gpu.finish();
        closed.complete(self.gpu.done());
        closed.flying.clear();
        closed.scrolled.clear();
        closed.asked.clear();
        closed.live = Live::default();
        closed.states.clear();
        closed.layers.clear();
        let idle = closed.idle.drain(..).map(|(at, ..)| at);
        let tiles = closed.tiles.clear().into_iter().map(|view| view.index);
        let old = idle.chain(tiles).collect();
        self.end(old);
        self.spare.push(closed);
    }

    /// Shows a page in a surface from its next refresh on.
    pub fn show(&mut self, surface: u32, sheet: Sheet<P>) -> Result<(), String> {
        for number in sheet.gone {
            self.workers.remove(number);
        }
        for (number, picture) in sheet.pictures {
            self.workers.insert(number, picture);
        }
        let Some(surface) = self.surfaces.get_mut(&surface) else {
            return Ok(());
        };
        let page = surface.live.take(sheet.page, &surface.states, &[]);
        surface.tiles.show(&page)
    }

    /// Takes the states that elements are in now. Whether they change the page of the surface.
    pub fn turn(&mut self, surface: u32, states: Vec<(State, u32)>) -> Result<bool, String> {
        let Some(surface) = self.surfaces.get_mut(&surface) else {
            return Ok(false);
        };
        surface.states = states;
        let turned = surface.live.turn(&surface.states, &[]);
        let shown = turned.map(|page| surface.tiles.show(&page));
        shown.map_or(Ok(false), |shown| shown.map(|()| true))
    }

    /// Says how far, in device pixels, a scroller has moved its content right and down.
    pub fn scroll(&mut self, surface: u32, node: u32, by: [i32; 2]) {
        if let Some(surface) = self.surfaces.get_mut(&surface) {
            surface.scrolled.insert(node, by);
        }
    }

    /// Plans and draws one refresh of a surface of `size` device pixels, whose left top is at `corner` of
    /// the page. Whether to call this again for the next one, though nothing else changes. Fails when
    /// the GPU draws no more.
    pub fn refresh(
        &mut self,
        surface: u32,
        size: Size,
        corner: [i32; 2],
        ground: Option<[u8; 3]>,
    ) -> Result<bool, String> {
        self.workers.give(GIVEN, |key, pixels| {
            let asked = self.surfaces.values_mut();
            let mut asked = asked.filter_map(|it| it.asked.remove(&key).then_some(&mut it.tiles));
            let Some(first) = asked.next() else { return };
            asked.for_each(|tiles| tiles.give(key, pixels.clone()));
            first.give(key, pixels);
        });
        let Some(surface) = self.surfaces.get_mut(&surface) else {
            return Ok(false);
        };
        surface.refreshes += 1;
        surface.tiles.look_at(corner);
        let mut free = vec![];
        let mut plan = |gpu: &mut Gpu, free: &mut Vec<u32>| {
            let with = (gpu, &mut self.workers);
            surface.plan(with, (size, ground), (&mut self.gone, free))
        };
        let (urgent, mut more) = plan(&mut self.gpu, &mut free);
        if urgent {
            // What the first plan drew shows from the second on.
            self.gpu.finish();
            (_, more) = plan(&mut self.gpu, &mut free);
        }
        let more = more || !surface.flying.is_empty() || !surface.asked.is_empty();
        self.end(free);
        self.gpu.lost.take().map_or(Ok(more), Err)
    }

    fn end(&mut self, textures: Vec<u32>) {
        self.gpu.end(&textures);
        self.gone.extend(textures);
    }

    /// What the last refresh of a surface shows, the lowest first. A [`Layer::clip`] is in the page's
    /// pixels.
    pub fn layers(&self, surface: u32) -> &[Layer] {
        self.surfaces
            .get(&surface)
            .map_or(&[], |surface| &surface.layers)
    }

    /// What to show of a tile's texture.
    pub fn memory(&self, view: Handle<TextureView>) -> Option<&Memory> {
        self.gpu.drawn.get(&view.index)
    }

    /// The textures that show other pixels, or none, since the last call.
    pub fn gone(&mut self) -> Vec<u32> {
        mem::take(&mut self.gone)
    }

    /// Lets go of what only the next scroll could use, once nothing was drawn for a while.
    pub fn rest(&mut self) {
        for surface in self.surfaces.values_mut().chain(&mut self.spare) {
            let frame = surface.tiles.forget();
            if !frame.commands.is_empty() {
                self.gpu.give(frame, Targets::default());
            }
        }
        let surfaces = self.surfaces.values_mut();
        let idle = surfaces.flat_map(|surface| surface.idle.drain(..));
        let idle = idle.map(|(at, ..)| at).collect();
        self.end(idle);
        self.gpu.calm();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Memory, Picture};
    use exact_painted::{Clip, Drawing};
    use exact_scene::Paint;
    use exact_uniform::{Page, Pictures, Scheme, Shows, Vectors, lower};

    struct Never;

    impl Encoded for Never {
        fn decode(&self) -> Picture {
            unreachable!("a page without pictures")
        }
    }

    const SIZE: [u32; 2] = [200, 300];
    const GROUND: [u8; 3] = [255; 3];

    fn red(row: i32) -> u8 {
        row as u8 * 20
    }

    /// Rows of 100 pixels, each with a colour in its left half.
    fn rows() -> Page {
        let row = |at: i32| Drawing {
            node: at as u32,
            rectangle: (0., at as f32 * 100., 100., 100.),
            paint: Some(Paint {
                background_light: u32::from_be_bytes([red(at), 80, 200, 255]),
                ..Paint::default()
            }),
            patterns: 0,
            decor: None,
            text: None,
            glyphs: None,
            font: None,
            heading: None,
            colour: None,
            roles: Default::default(),
            inks: vec![],
            figure: None,
            drawn_by_role: None,
            unread: None,
            clip: Clip::Unclipped,
            within: None,
            faded: None,
        };
        let rows: Vec<_> = (0..12).map(row).collect();
        let (pictures, vectors) = (Pictures::default(), Vectors::default());
        lower(&rows, &[], &pictures, &vectors, Scheme::Light, 1.).unwrap()
    }

    /// Checks each pixel that the view shows of the page from `top` on.
    fn check(view: &View<Never>, surface: u32, top: i32) {
        let mut seen = 0;
        for tile in view.layers(surface).iter().flat_map(|layer| &layer.tiles) {
            let [left, first, right, last] = tile.edges;
            let shown = |x: i32, y: i32| match tile.shows {
                Shows::Colour(colour) => colour,
                Shows::Drawn(drawn) => {
                    let Some(Memory::Copied([width, _], pixels)) = view.memory(drawn) else {
                        panic!("a tile without a copy");
                    };
                    let pixels = pixels.as_ref();
                    let at = ((y - first) as u32 * width + (x - left) as u32) as usize * 4;
                    [pixels[at], pixels[at + 1], pixels[at + 2]]
                }
            };
            for y in first.max(top)..last.min(top + SIZE[1] as i32) {
                for x in left..right {
                    let wanted = if x < 100 {
                        [red(y / 100), 80, 200]
                    } else {
                        GROUND
                    };
                    assert_eq!(shown(x, y), wanted, "{x} {y}");
                    seen += u32::from(x < 100);
                }
            }
        }
        // The ground beside the rows needs no tile.
        assert_eq!(seen, 100 * SIZE[1]);
    }

    #[test]
    #[ignore = "requires Vulkan"]
    fn a_window_that_shares_no_memory_shows_copies() {
        let cache = std::env::temp_dir().join(format!("uniform-copies-{}", std::process::id()));
        let mut view = View::<Never>::open(cache.clone(), vec![]).unwrap();
        let surface = view.surface();
        let sheet = Sheet {
            page: rows(),
            pictures: vec![],
            gone: vec![],
        };
        view.show(surface, sheet).unwrap();
        let [width, height] = SIZE;
        // Down and up again, so that textures are drawn into a second time.
        for top in [0, 90, 280, 510, 790, 900, 610, 300, 0] {
            let mut refresh =
                || view.refresh(surface, Size { width, height }, [0, top], Some(GROUND));
            while refresh().unwrap() {
                std::thread::yield_now();
            }
            check(&view, surface, top);
            view.gone();
        }
        view.rest();
        drop(view);
        let _ = std::fs::remove_file(cache);
    }
}
