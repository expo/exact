//! The page as the uniform renderer draws it (LLP 1172.023.007 D19). The host paints its controls as
//! before, on a clear sheet over the page, and those of each dialog and popover on a sheet over that.
mod present;
mod sheets;

use crate::artwork::Artwork;
use crate::picture::{Codec, FileBytes};
use crate::Host;
use display::{
    paint::{Label, Palette, View},
    Calls, Frame, Rect,
};
use exact_scene::{exgl, flag, GlyphLines, Kind};
use exact_uniform_windows::{self as uniform, Look, State};
pub(crate) use present::Presenter;
use sheets::Sheets;
use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap, HashSet},
    ops::Range,
    rc::Rc,
    sync::{Arc, Mutex},
};

#[cfg(not(exact_tier2_text))]
compile_error!("the uniform renderer lays its own text out, which needs --cfg exact_tier2_text");

/// Names the page among the parts of a window, whose other parts have the names of their nodes.
const PAGE: u32 = u32::MAX;

/// A picture's file, and its upright size. The renderer decodes it for each size that a box shows.
#[derive(Clone)]
pub(crate) struct File {
    bytes: FileBytes,
    size: [u32; 2],
    contents: Contents,
}

#[derive(Clone)]
enum Contents {
    Encoded(Codec),
    #[cfg(all(feature = "modules", feature = "own-pictures"))]
    Rgba([u32; 2]),
}

impl File {
    pub fn new(bytes: FileBytes, (width, height): (u32, u32), codec: &Codec) -> Self {
        Self {
            bytes,
            size: [width, height],
            contents: Contents::Encoded(codec.clone()),
        }
    }

    #[cfg(all(feature = "modules", feature = "own-pictures"))]
    pub fn pixels(raster: exact_linux_api::Raster, natural: (u32, u32)) -> Self {
        Self {
            bytes: Arc::new(raster.rgba),
            size: natural.into(),
            contents: Contents::Rgba([raster.width, raster.height]),
        }
    }

    pub fn len(&self) -> usize {
        (*self.bytes).as_ref().len()
    }

    fn read(&self) -> Result<exact_linux_api::Raster, String> {
        let bytes = (*self.bytes).as_ref();
        match &self.contents {
            #[cfg(all(feature = "modules", feature = "own-pictures"))]
            Contents::Rgba([width, height]) => {
                return Ok(exact_linux_api::Raster {
                    width: *width,
                    height: *height,
                    rgba: bytes.to_vec(),
                })
            }
            Contents::Encoded(codec) if exact_linux_api::heif(bytes) => {
                let decode = codec.0.lock().unwrap();
                return decode(bytes, u16::MAX).map(|(raster, ..)| raster);
            }
            Contents::Encoded(_) => (),
        }
        let whole = (u32::MAX, u32::MAX);
        exact_linux_api::own_still(bytes, whole).map(|still| still.raster)
    }
}

impl uniform::Encoded for File {
    fn decode(&self) -> uniform::Picture {
        let read = self.read();
        let read = read.map_err(|why| eprintln!("Windows cannot show a picture: {why}"));
        let (size, pixels) = read.map_or(([1; 2], vec![0; 4]), |raster| {
            ([raster.width, raster.height], raster.rgba)
        });
        uniform::Picture {
            size,
            pixels: pixels.into(),
        }
    }
}

/// The files of the pictures that the page shows, by source.
#[derive(Clone, Default)]
pub(crate) struct Files(Arc<Mutex<Given>>);

#[derive(Default)]
struct Given {
    files: HashMap<String, File>,
    /// Those that the renderer has not heard of.
    new: HashSet<String>,
}

impl Files {
    pub fn give(&self, source: &str, file: &File) {
        let mut all = self.0.lock().unwrap();
        let known = all.files.insert(source.to_owned(), file.clone());
        if !known.is_some_and(|known| Arc::ptr_eq(&known.bytes, &file.bytes)) {
            all.new.insert(source.to_owned());
        }
    }
}

/// What the last page was made from.
#[derive(PartialEq)]
struct Made {
    revision: u64,
    dark: bool,
    scale: f32,
    parts: Vec<u32>,
    links: Vec<Links>,
}

/// A text with links: its node, the bytes of those in its words, and whether it is shown dark.
type Links = (u32, Vec<Range<usize>>, bool);

/// The page of one window, on the thread that has its engine.
pub(crate) struct Uniform {
    reader: uniform::Reader<File>,
    artwork: Arc<Artwork>,
    files: Files,
    /// Where the boxes of each text's links are in it, for the revision that they were found in.
    lines: (u64, HashMap<u32, uniform::Lines>),
    made: Option<Made>,
    sheets: Sheets,
    /// The colours of the node that the walk is at.
    dark: bool,
    links: Vec<Links>,
    presenter: Option<Presenter>,
    /// The pixels of the display that a CSS pixel takes.
    pub scale: f32,
    /// The images that show one of the system's symbols, which the host draws.
    symbols: HashSet<u32>,
    /// What the page shows otherwise while an element is in a state, those states, and the ones that it was
    /// last shown in.
    looks: Vec<Look>,
    states: BTreeSet<(State, u32)>,
    shown: Vec<(State, u32)>,
}

impl Uniform {
    pub fn new(artwork: Arc<Artwork>, files: Files, dpi: u32) -> Self {
        Self {
            reader: reader(&artwork),
            artwork,
            files,
            lines: Default::default(),
            made: None,
            sheets: Sheets::default(),
            dark: false,
            links: Vec::new(),
            presenter: None,
            scale: dpi as f32 / 96.,
            symbols: HashSet::new(),
            looks: Vec::new(),
            states: BTreeSet::new(),
            shown: Vec::new(),
        }
    }

    /// Show the page in a window from now on.
    pub fn present(&mut self, presenter: Presenter) {
        self.presenter = Some(presenter);
    }

    /// Whether the window shows nothing until it gets all of the page again.
    pub fn is_lost(&self) -> bool {
        self.presenter.as_ref().is_some_and(Presenter::is_lost)
    }

    /// Start a walk over the page.
    pub fn begin<C: Calls>(&mut self, host: &Host<C>) {
        let symbols = host.images().iter().filter(|row| row.kind == 2);
        self.symbols = symbols.map(|row| row.node).collect();
        self.links.clear();
        self.sheets.begin();
        self.looks = looks(host, host.palette());
        let states = self.looks.iter();
        self.states = states.map(|look| (look.state, look.element)).collect();
    }

    /// Whether the page shows a node otherwise under the pointer.
    pub fn hovers(&self, id: u32) -> bool {
        self.states.contains(&(State::Over, id))
    }

    /// Whether elements that the page then shows otherwise came into a state, or left one.
    pub fn turns<C: Calls>(&self, host: &Host<C>) -> bool {
        self.presenter.is_some() && self.now(host) != self.shown
    }

    /// The states that change the page now.
    fn now<C: Calls>(&self, host: &Host<C>) -> Vec<(State, u32)> {
        let over = host.hovered().iter().map(|node| (State::Over, *node));
        let keyed = host.view().focus.map(|node| (State::Keyed, node));
        let held = host.active().map(|node| (State::Held, node));
        let all = over.chain(keyed).chain(held);
        all.filter(|state| self.states.contains(state)).collect()
    }

    /// Whether the renderer draws what this node shows.
    pub fn draws(&mut self, id: u32, kind: Kind, palette: Palette) -> bool {
        self.dark = palette.dark;
        match kind {
            Kind::Image => !self.symbols.contains(&id),
            kind => kind == Kind::Svg,
        }
    }

    /// The next boxes are above all that was drawn so far.
    pub fn lift(&mut self, frame: &mut Frame, boxes: &[(u32, (f32, f32))]) {
        self.sheets.lift(frame, boxes);
    }

    /// Find the links in a text that the renderer draws. Says whether this is one.
    pub fn text(&mut self, view: &View<'_>, label: Label<'_>) -> bool {
        let item = view.snapshot.item(label.id);
        let kind = item.and_then(|item| Kind::of(item.node.kind));
        if label.button || kind != Some(Kind::Text) {
            return false;
        }
        if !label.runs.iter().any(|run| run.tracks_hits()) {
            return true;
        }
        let revision = view.snapshot.header.revision;
        if self.lines.0 != revision {
            self.lines = (revision, HashMap::new());
        }
        let lines = self.lines.1.entry(label.id).or_insert_with(|| {
            let row = view.snapshot.row::<GlyphLines>(label.id);
            let text = row.and_then(|(_, text)| exgl::decode_base64(text).ok());
            text.map(|text| uniform::Lines(text)).unwrap_or_default()
        });
        let insets = view.companion.insets.get(&label.id);
        let [top, _, _, left] = insets.copied().unwrap_or_default();
        let corner = [label.rect.x as f32 - left, label.rect.y as f32 - top];
        for run in label.runs.iter().filter(|run| run.tracks_hits()) {
            for [x, y, to_x, to_y] in lines.boxes(&run.bytes) {
                let [left, top] = [corner[0] + x, corner[1] + y];
                run.record_hit(Rect::snap(left, top, to_x - x, to_y - y));
            }
        }
        let links = label.runs.iter().filter(|run| run.is_link(view));
        let links: Vec<_> = links.map(|run| run.bytes.clone()).collect();
        if !links.is_empty() {
            self.links.push((label.id, links, self.dark));
        }
        true
    }

    /// Show what the walk found, in a window of this size in pixels.
    pub fn show<C: Calls>(
        &mut self,
        host: &Host<C>,
        palette: Palette,
        frame: &mut Frame,
        size: (u32, u32),
    ) -> Result<(), String> {
        let update = self.update(host, palette, frame, size);
        match &self.presenter {
            Some(presenter) => presenter.show(update),
            None => Ok(()),
        }
    }

    fn update<C: Calls>(
        &mut self,
        host: &Host<C>,
        palette: Palette,
        frame: &mut Frame,
        (width, height): (u32, u32),
    ) -> present::Update {
        let fresh = self.is_lost() || self.made.is_none();
        if fresh {
            self.reader = reader(&self.artwork);
            self.made = None;
            self.sheets.forget();
        }
        let sheets = self.sheets.end(frame);
        let new = self.follow_pictures(host, fresh);
        let scene = host.snapshot();
        let boxes = sheets.iter().flat_map(|sheet| &sheet.boxes);
        let made = Made {
            revision: scene.header.revision,
            dark: palette.dark,
            scale: self.scale,
            parts: boxes.map(|(node, _)| *node).collect(),
            links: std::mem::take(&mut self.links),
        };
        let again = new || self.made.as_ref() != Some(&made);
        let meta = host.companion().nodes.iter();
        let layers = meta.filter(|(_, meta)| {
            meta.popover.is_some() || meta.semantic_tag.as_deref() == Some("dialog")
        });
        let layers: Vec<u32> = layers.map(|(node, _)| *node).collect();
        // As the host itself fades what it paints, so that a disabled control is faint too.
        let faded = host.companion().nodes.iter().filter_map(|(node, meta)| {
            let styled = meta.disabled_styled || palette.contrast().is_some();
            let shown = &scene.item(*node)?.node;
            let opacity = shown.drawn_opacity(meta.opacity, styled);
            (opacity < 1.).then_some((*node, opacity))
        });
        let mut faded: Vec<_> = faded.collect();
        faded.sort_unstable_by_key(|(node, _)| *node);
        let known = uniform::Known {
            layers: &layers,
            links: &made.links,
            faded: &faded,
            looks: &self.looks,
        };
        let scheme = match palette.dark {
            true => uniform::Scheme::Dark,
            false => uniform::Scheme::Light,
        };
        let (reader, scale) = (&mut self.reader, self.scale);
        let mut part = |top: Option<u32>, (x, y): (f32, f32)| {
            let frame = top.and_then(|top| scene.window_frame(top));
            let place = frame.map_or([0.; 2], |(left, top, ..)| [left - x, top - y]);
            let ground = top.is_none().then(|| palette.canvas().to_be_bytes());
            let sheet = again.then(|| reader.read(scene, top, &known, scheme, scale));
            uniform::Part {
                name: top.unwrap_or(PAGE),
                sheet: sheet.flatten(),
                corner: place.map(|by| (by * scale).round() as i32),
                ground: ground.map(|[red, green, blue, _]| [red, green, blue]),
            }
        };
        let storeys = sheets.into_iter().enumerate().map(|(at, sheet)| {
            let parts = match at {
                0 => vec![part(None, (0., 0.))],
                _ => {
                    let boxes = sheet.boxes.iter();
                    boxes.map(|(top, place)| part(Some(*top), *place)).collect()
                }
            };
            uniform::Storey {
                parts,
                over: sheet.changes,
            }
        });
        let storeys = storeys.collect();
        self.made = Some(made);
        self.shown = self.now(host);
        let items = (0..scene.node_count()).filter_map(|place| scene.item_at(place));
        let scrollers = items.filter(|item| item.node.flags & flag::SCROLLS != 0);
        let scrolled = scrollers.map(|item| {
            let by = host.scrolled(item.node.node);
            (item.node.node, by.map(|by| -(by * scale).round() as i32))
        });
        present::Update {
            fresh,
            frame: uniform::Update {
                size: [width, height],
                storeys,
                scrolled: scrolled.filter(|(_, by)| *by != [0; 2]).collect(),
                states: self.shown.clone(),
            },
        }
    }

    /// Give the reader the files of new pictures, and forget those that no image names.
    fn follow_pictures<C: Calls>(&mut self, host: &Host<C>, fresh: bool) -> bool {
        let given = &mut *self.files.0.lock().unwrap();
        let named = host.companion().nodes.values();
        let named: HashSet<&str> = named.filter_map(|m| m.image_source.as_deref()).collect();
        let (reader, new) = (&mut self.reader, &mut given.new);
        given.files.retain(|source, file| {
            if !named.contains(source.as_str()) {
                reader.forget(source);
                return false;
            }
            if fresh || new.contains(source) {
                reader.picture(source, file.size, file.clone());
            }
            true
        });
        !std::mem::take(new).is_empty()
    }
}

/// What the page shows otherwise under the pointer, with the keyboard's focus and while pressed.
fn looks<C: Calls>(host: &Host<C>, palette: Palette) -> Vec<Look> {
    let scene = host.snapshot();
    let role = |role| {
        let role = exact_scene::ColourRole::of(role)?;
        palette.role(role).map(|colour| [colour; 2])
    };
    let mut looks = uniform::hovered(scene, role);
    for (node, meta) in &host.companion().nodes {
        if let Some(held) = meta.held.as_deref() {
            for (state, row) in [(State::Keyed, held.focus), (State::Held, held.press)] {
                looks.extend(Look::of(scene, state, *node, &row, role));
            }
        }
    }
    if palette.contrast().is_some() {
        // The system's colours replace the app's in each state too.
        looks.retain(|look| look.fades().is_some());
    }
    looks.sort_by_key(|look| look.node);
    looks
}

/// Measures the page's text in the fonts that the renderer draws.
pub(crate) fn measure(engine: &mut exact_core_engine::CoreEngine) {
    engine.set_tier2_layout_factory(
        Box::new(|| {
            let shaper = Rc::new(RefCell::new(uniform::shaper()));
            exact_core_layout::driver_all_with_inline(shaper)
        }),
        Box::new(()),
    );
}

fn reader(artwork: &Artwork) -> uniform::Reader<File> {
    let mut vectors = uniform::Vectors::default();
    for (site, drawing) in artwork.vectors() {
        vectors.insert(*site, drawing.clone());
    }
    uniform::Reader::new(vectors, uniform::letter)
}
