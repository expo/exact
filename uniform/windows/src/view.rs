//! What a window shows, from one frame of the host to the next.
use crate::{
    Encoded, Sheet,
    host::{Host, Level},
};
use exact_gpu_d3d11::D3d11Device;
use exact_gpu_device::Size;
use exact_uniform::{Kept, PAGE_WGSL, QuickMap, QuickSet, RasterKey, Workers};
use windows::Win32::Foundation::HWND;

const SHADERS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/page.dxbc"));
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
}

struct Shown {
    name: u32,
    corner: [i32; 2],
    ground: Option<[u8; 3]>,
    /// The pictures that it waits for.
    asked: QuickSet<RasterKey>,
}

/// Draws what a window shows. It belongs to the thread that opened it, which need not be the window's.
pub struct View<P> {
    host: Host,
    workers: Workers<Kept<P>>,
    size: Size,
    shown: Vec<Shown>,
    scrolled: QuickMap<u32, [i32; 2]>,
}

impl<P: Encoded> View<P> {
    /// `window` is an `HWND`. Each thread that decodes pictures calls `begin` first.
    pub fn open(window: usize, begin: fn()) -> Result<Self, String> {
        let shaders = exact_gpu_manifest::decode_dxil_manifest(SHADERS)?;
        let mut device = D3d11Device::open(false)?;
        device.register_shaders(shaders)?;
        let page = exact_gpu_manifest::shader_text_key(PAGE_WGSL);
        Ok(Self {
            host: Host::new(device, page, HWND(window as _))?,
            workers: Workers::start(begin),
            size: Size {
                width: 0,
                height: 0,
            },
            shown: vec![],
            scrolled: QuickMap::default(),
        })
    }

    /// Shows a frame of the host from the next [`Self::refresh`] on.
    pub fn update(&mut self, update: Update<P>) -> Result<(), String> {
        let mut levels = vec![];
        for (storey, paper) in update.storeys.iter().zip(0..) {
            levels.extend(storey.parts.iter().map(|part| Level::Page(part.name)));
            levels.push(Level::Paper(paper));
        }
        self.host.stack(&levels)?;
        let mut shown = std::mem::take(&mut self.shown);
        for (storey, paper) in update.storeys.into_iter().zip(0..) {
            for part in storey.parts {
                let before = shown.iter().position(|shown| shown.name == part.name);
                let asked = before.map(|at| shown.swap_remove(at).asked);
                if let Some(sheet) = part.sheet {
                    for number in sheet.gone {
                        self.workers.remove(number);
                    }
                    for (number, picture) in sheet.pictures {
                        self.workers.insert(number, picture);
                    }
                    self.host.tiles(part.name).show(&sheet.page)?;
                }
                self.shown.push(Shown {
                    name: part.name,
                    corner: part.corner,
                    ground: part.ground,
                    asked: asked.unwrap_or_default(),
                });
            }
            let patches = storey.over.iter();
            let patches = patches.map(|patch| (patch.edges, &patch.pixels[..]));
            self.host.write(paper, update.size, patches)?;
        }
        let [width, height] = update.size;
        self.size = Size { width, height };
        self.scrolled = update.scrolled.into_iter().collect();
        Ok(())
    }

    /// Draws what is to be drawn now, and shows what is drawn. Whether there is more to do, though no frame
    /// comes. Fails when the GPU draws no more: another view can then take the place of this one.
    pub fn refresh(&mut self) -> Result<bool, String> {
        let (host, shown) = (&mut self.host, &mut self.shown);
        self.workers.give(GIVEN, |key, pixels| {
            let asked = shown
                .iter_mut()
                .filter_map(|part| part.asked.remove(&key).then_some(part.name));
            let mut asked: Vec<u32> = asked.collect();
            let last = asked.pop();
            for name in asked {
                host.tiles(name).give(key, pixels.clone());
            }
            if let Some(name) = last {
                host.tiles(name).give(key, pixels);
            }
        });
        let scrolled = |node: u32| self.scrolled.get(&node).copied().unwrap_or_default();
        let mut more = false;
        for part in shown {
            let place = (self.size, part.corner);
            let plan = host.refresh(part.name, place, part.ground, scrolled)?;
            let there = plan.wanted.iter().filter(|key| self.workers.has(key));
            part.asked.extend(there);
            self.workers.ask(plan.wanted);
            more |= plan.busy || plan.late || !part.asked.is_empty();
        }
        host.commit()?;
        Ok(more || host.is_drawing())
    }

    /// Lets go of what only the next scroll could use, once nothing was drawn for a while.
    pub fn rest(&mut self) -> Result<(), String> {
        self.host.rest()
    }
}
