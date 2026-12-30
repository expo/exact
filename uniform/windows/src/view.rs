//! What a window shows, from one frame of the host to the next.
use crate::{
    Encoded, Sheet,
    host::{Host, Level},
    tree::wait_for_refresh,
};
use exact_gpu_device::Size;
use exact_uniform::{Kept, Live, QuickMap, QuickSet, RasterKey, State, Workers};
use windows::Win32::Foundation::HWND;

/// After how many bytes of pictures a refresh leaves the others for the next.
const GIVEN: usize = 4 << 20;

/// A page: the one of the window, or that of a dialog or popover over it.
pub struct Part<P> {
    /// Names it from one update to the next.
    pub name: u32,
    /// What it shows from now on, if that changed.
    pub sheet: Option<Sheet<P>>,
    /// What of it is at the left top of the window, in device pixels.
    pub corner: [i32; 2],
    /// The colour behind it. Without one it shows what is behind it.
    pub ground: Option<[u8; 3]>,
}

/// Pixels that the host drew for a box, given by its edges: each `0xAARRGGBB`, premultiplied.
pub struct Patch {
    pub edges: [i32; 4],
    pub pixels: Vec<u32>,
}

/// Pages, and what the host draws over them. The patches of one stay until others replace them, or the
/// window has another size.
pub struct Storey<P> {
    pub parts: Vec<Part<P>>,
    pub over: Vec<Patch>,
}

/// One frame of the host.
pub struct Update<P> {
    /// In device pixels.
    pub size: [u32; 2],
    /// The lowest first.
    pub storeys: Vec<Storey<P>>,
    /// How far each scroller has moved its content right and down, in device pixels.
    pub scrolled: Vec<(u32, [i32; 2])>,
    /// The states that elements are in.
    pub states: Vec<(State, u32)>,
}

/// One level of the window.
pub(crate) struct Stage {
    pub level: Level,
    pub corner: [i32; 2],
    pub ground: Option<[u8; 3]>,
    /// The pictures that it waits for.
    pub asked: QuickSet<RasterKey>,
    /// The page of a part.
    pub live: Live,
}

/// Draws what a window shows. It belongs to the thread that opened it, which need not be the window's.
pub struct View<P> {
    host: Host,
    workers: Workers<Kept<P>>,
    size: Size,
    stages: Vec<Stage>,
    scrolled: QuickMap<u32, [i32; 2]>,
    /// Whether the window does not show all of this yet.
    changed: bool,
}

impl<P: Encoded> View<P> {
    /// `window` is an `HWND`. Each thread that decodes pictures calls `begin` first.
    pub fn open(window: usize, begin: fn()) -> Result<Self, String> {
        Ok(Self {
            host: Host::new(HWND(window as _))?,
            workers: Workers::start(begin),
            size: Size {
                width: 0,
                height: 0,
            },
            stages: vec![],
            scrolled: QuickMap::default(),
            changed: false,
        })
    }

    /// Shows a frame of the host from the next [`Self::refresh`] on.
    pub fn update(&mut self, update: Update<P>) -> Result<(), String> {
        let mut levels = vec![];
        for (storey, paper) in update.storeys.iter().zip(0..) {
            levels.extend(storey.parts.iter().map(|part| Level::Page(part.name)));
            levels.push(Level::Paper(paper));
        }
        self.host.keep(&levels)?;
        let mut before = std::mem::take(&mut self.stages);
        let mut stage = |level, corner, ground| {
            let same = before.iter().position(|stage| stage.level == level);
            let same = same.map(|at| before.swap_remove(at));
            let (asked, live) = same.map_or_else(Default::default, |same| (same.asked, same.live));
            Stage {
                level,
                corner,
                ground,
                asked,
                live,
            }
        };
        for (storey, paper) in update.storeys.into_iter().zip(0..) {
            for part in storey.parts {
                let level = Level::Page(part.name);
                let mut stage = stage(level, part.corner, part.ground);
                let page = if let Some(sheet) = part.sheet {
                    for number in sheet.gone {
                        self.workers.remove(number);
                    }
                    for (number, picture) in sheet.pictures {
                        self.workers.insert(number, picture);
                    }
                    Some(stage.live.take(sheet.page, &update.states))
                } else {
                    stage.live.turn(&update.states)
                };
                if let Some(page) = page {
                    self.host.tiles(level).show(&page)?;
                }
                self.stages.push(stage);
            }
            let patches = storey.over.iter();
            let patches = patches.map(|patch| (patch.edges, &patch.pixels[..]));
            self.host.write(paper, update.size, patches)?;
            self.stages.push(stage(Level::Paper(paper), [0; 2], None));
        }
        let [width, height] = update.size;
        self.size = Size { width, height };
        self.scrolled = update.scrolled.into_iter().collect();
        self.changed = true;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn parts(&mut self) -> (&mut Host, &[Stage]) {
        (&mut self.host, &self.stages)
    }

    /// Draws what changed, if the window takes a frame. Whether to call it again soon though no frame of the
    /// host comes. Fails when the GPU draws no more: another view can then take the place of this one.
    pub fn refresh(&mut self) -> Result<bool, String> {
        let (host, stages) = (&mut self.host, &mut self.stages);
        self.workers.give(GIVEN, |key, pixels| {
            let asked = stages
                .iter_mut()
                .filter_map(|stage| stage.asked.remove(&key).then_some(stage.level));
            for level in asked {
                host.tiles(level).give(key, pixels.clone());
                self.changed = true;
            }
        });
        // A window can be too small for a pixel.
        self.changed &= self.size.width != 0 && self.size.height != 0 && !stages.is_empty();
        if self.changed && host.is_ready(0)? {
            let scrolled = |node: u32| self.scrolled.get(&node).copied().unwrap_or_default();
            for (at, wanted) in host.show(self.size, stages, scrolled)? {
                let there = wanted.iter().filter(|key| self.workers.has(key));
                stages[at].asked.extend(there);
                self.workers.ask(wanted);
            }
            self.changed = false;
        }
        let waits = stages.iter().any(|stage| !stage.asked.is_empty());
        Ok(waits || self.changed)
    }

    /// Waits at most `ms` until the window takes another frame, or for the next refresh if it does already.
    pub fn wait(&mut self, ms: u32) -> Result<(), String> {
        if self.host.is_ready(0)? {
            wait_for_refresh(ms);
        } else {
            self.host.is_ready(ms)?;
        }
        Ok(())
    }

    /// Lets go of what only the next frames could use, once nothing was drawn for a while.
    pub fn rest(&mut self) -> Result<(), String> {
        self.host.rest()
    }
}
