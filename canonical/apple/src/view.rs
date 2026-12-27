//! One view: the scene it is given, and the page that is drawn of it.
use crate::{layers::Host, workers::Workers};
use exact_canonical::{Page, Picture, Pictures, Renderer, Scheme, Tiles, Vectors, lower};
use exact_gpu_device::{Capabilities, Format, Size};
use exact_gpu_metal::MetalDevice;
use exact_painted::{Drawing, Read, SHADOW, VIEWS};
use exact_scene::{Revision, Snapshot};
use exact_vector::shapes;
use objc2::rc::Retained;
use objc2_quartz_core::CALayer;
use std::collections::{HashMap, HashSet};

/// The first handle of the renderer's own textures and buffers.
const FIRST: u32 = 16;

pub struct View {
    scene: Snapshot,
    read: Option<Read>,
    vectors: Vectors,
    pictures: Pictures,
    workers: Workers,
    tiles: Tiles,
    host: Host,
    /// How far each scroller has scrolled, in points.
    scrolled: HashMap<u32, [f32; 2]>,
    /// Whether the scene changed since `read`, and how the page of it was lowered. None when that
    /// has changed since.
    changed: bool,
    lowered: Option<(Scheme, f32)>,
    /// What the view has said that it does not draw.
    said: HashSet<String>,
}

impl View {
    pub fn open(root: Retained<CALayer>) -> Result<Self, String> {
        let shader = include_bytes!(concat!(env!("OUT_DIR"), "/canonical.shader"));
        let shader = exact_gpu_manifest::decode_metal_manifest(shader)
            .map_err(|why| format!("{why:?}"))?
            .remove(0);
        let key = shader.reflection.key;
        let mut device = MetalDevice::new(Capabilities::default())?;
        device.register_shaders(vec![shader])?;
        Ok(Self {
            scene: Snapshot::default(),
            read: None,
            vectors: Vectors::default(),
            pictures: Pictures::default(),
            workers: Workers::start(),
            tiles: Tiles::new(Renderer::new(key, Format::Bgra8Unorm, FIRST)),
            host: Host::new(device, root),
            scrolled: HashMap::new(),
            changed: false,
            lowered: None,
            said: HashSet::new(),
        })
    }

    /// Applies a revision of the scene. Fails when it is not based on the scene that is held, and
    /// then takes only a whole one.
    pub fn apply(&mut self, revision: &Revision) -> Result<(), String> {
        self.changed = true;
        self.scene.apply(revision).inspect_err(|_| {
            self.scene = Snapshot::default();
        })
    }

    /// Gives the app's drawings, as the build encodes them.
    pub fn drawings(&mut self, catalogue: &[u8]) -> Result<(), &'static str> {
        for (site, drawing) in shapes::Drawing::read_catalogue(catalogue)? {
            self.vectors.insert(site, drawing);
        }
        self.lowered = None;
        Ok(())
    }

    pub fn picture(&mut self, source: &str, picture: Picture) {
        let number = self.pictures.insert(source, picture.size);
        self.workers.insert(number, picture);
        self.lowered = None;
    }

    pub fn scroll(&mut self, node: u32, to: [f32; 2]) {
        self.scrolled.insert(node, to);
    }

    /// Shows the page as it is now. Whether to call this again for the next refresh, though nothing
    /// else changes.
    pub fn refresh(&mut self, size: Size, scale: f32, scheme: Scheme, ground: [u8; 3]) -> bool {
        // The host can show its view before the first scene.
        if self.scene.header.revision == 0 {
            return false;
        }
        if self.changed {
            match exact_painted::read(&self.scene) {
                Ok(read) => self.read = Some(read),
                Err(why) => self.say(why),
            }
            (self.changed, self.lowered) = (false, None);
        }
        if self.lowered != Some((scheme, scale)) {
            let page = self.page(scheme, scale);
            if let Some(Err(why)) = page.map(|page| self.tiles.show(&page)) {
                self.say(why);
            }
            self.lowered = Some((scheme, scale));
        }
        self.workers
            .give(|key, pixels| self.tiles.give(key, pixels));
        let scrolled = |node: u32| {
            let to = self.scrolled.get(&node).copied().unwrap_or_default();
            to.map(|to| -(to * scale).round() as i32)
        };
        self.host.fit(size, scale.into());
        let plan = self.host.refresh(&mut self.tiles, ground, scrolled);
        self.workers.ask(plan.wanted);
        plan.busy || plan.late || self.workers.is_busy() || self.host.is_drawing()
    }

    /// The page without what this renderer does not draw. It names that once in the log, but for
    /// what the host's own views show: controls, a video and the like, and shadows.
    fn page(&mut self, scheme: Scheme, scale: f32) -> Option<Page> {
        let read = self.read.as_ref()?;
        let (pictures, vectors) = (&self.pictures, &self.vectors);
        let lowered =
            |list: &[Drawing]| lower(list, &read.clippers, pictures, vectors, scheme, scale);
        if let Ok(page) = lowered(&read.display) {
            return Some(page);
        }
        let mut refused = vec![];
        let mut drawn = read.display.clone();
        drawn.retain_mut(|drawing| {
            drawing.unread.take_if(|what| *what == SHADOW);
            let own_view = drawing.unread.is_some_and(|what| VIEWS.contains(&what));
            drawing.drawn_by_role.is_none() && !own_view
        });
        drawn.retain(|drawing| {
            let why = lowered(std::slice::from_ref(drawing)).err();
            let draws = why.is_none();
            refused.extend(why);
            draws
        });
        let page = lowered(&drawn).map_err(|why| refused.push(why)).ok();
        refused.into_iter().for_each(|why| self.say(why));
        page
    }

    fn say(&mut self, why: String) {
        if !self.said.contains(&why) {
            eprintln!("The canonical renderer leaves this out: {why}");
            self.said.insert(why);
        }
    }
}
