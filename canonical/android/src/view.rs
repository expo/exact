//! One view: the scene it is given, and what is drawn of it.
use crate::{
    letters::{Drawn, Font},
    surface::Surface,
};
use exact_canonical::{
    Encoded, Face, Letter, LetterKey, Picture, Pictures, Scheme, Vectors, Workers, lower_rest,
};
use exact_gpu_device::Size;
use exact_painted::Part;
use exact_scene::{Revision, Snapshot, exgl};
use exact_vector::shapes;
use std::{
    collections::{HashMap, HashSet},
    ffi::{CString, c_char, c_int},
};

/// The number of the page among what a view shows.
const PAGE: u32 = 0;

unsafe extern "C" {
    fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

pub fn log(text: &str) {
    let text = CString::new(text.replace('\0', " ")).unwrap();
    // SAFETY: Both strings end with a zero, and the log copies them.
    unsafe { __android_log_write(5, c"Exact".as_ptr(), text.as_ptr()) };
}

enum Kept {
    /// The pixels of the host's bitmap, their colours multiplied by their alpha.
    Bitmap([u32; 2], Vec<u8>),
    /// A PNG of this size.
    Png([u32; 2], Vec<u8>),
}

impl Encoded for Kept {
    fn decode(&self) -> Picture {
        match self {
            Self::Bitmap(size, pixels) => Picture::from_premultiplied(*size, pixels.clone()),
            Self::Png(size, file) => Picture {
                size: *size,
                pixels: png(file).unwrap_or_else(|| vec![0; (size[0] * size[1] * 4) as usize]),
            },
        }
    }
}

/// Rows of red, green, blue and alpha.
fn png(file: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(file));
    decoder.set_transformations(png::Transformations::ALPHA | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut pixels).ok()?;
    match frame.color_type {
        png::ColorType::Rgba => Some(pixels),
        png::ColorType::GrayscaleAlpha => {
            let pairs = pixels.as_chunks::<2>().0.iter();
            Some(
                pairs
                    .flat_map(|&[grey, alpha]| [grey, grey, grey, alpha])
                    .collect(),
            )
        }
        _ => None,
    }
}

pub struct View {
    scene: Snapshot,
    vectors: Vectors,
    pictures: Pictures,
    workers: Workers<Kept>,
    /// The engine's faces of Android's fonts, by their index, and those that were opened.
    faces: Vec<String>,
    fonts: HashMap<u32, Option<Font>>,
    /// The letters that the host is to draw, and the one that it draws.
    wanted: Vec<LetterKey>,
    drawing: Option<LetterKey>,
    /// How far each scroller has scrolled, in CSS pixels.
    scrolled: HashMap<u32, [f32; 2]>,
    /// The page, by [`PAGE`], and each dialog or sheet with a view of its own, by its node.
    surfaces: HashMap<u32, Surface>,
    /// What the view has said that it does not draw.
    said: HashSet<String>,
}

impl View {
    pub fn open() -> Result<Self, String> {
        Ok(Self {
            scene: Snapshot::default(),
            vectors: Vectors::default(),
            pictures: Pictures::default(),
            workers: Workers::start(|| ()),
            faces: vec![],
            fonts: HashMap::new(),
            wanted: vec![],
            drawing: None,
            scrolled: HashMap::new(),
            surfaces: HashMap::from([(PAGE, Surface::open()?)]),
            said: HashSet::new(),
        })
    }

    /// Takes the engine's faces from now on.
    pub fn faces(&mut self, faces: Vec<String>) {
        if !faces.starts_with(&self.faces) {
            self.fonts.clear();
            self.pictures.forget_letters();
            self.wanted.clear();
        }
        self.faces = faces;
    }

    /// Takes what the revision's new lines have in Android's fonts.
    fn letters(&mut self, revision: &Revision) {
        let mut wanted = vec![];
        for row in &revision.glyph_lines {
            let start = row.wire_offset as usize;
            let wire = revision.utf8.get(start..start + row.wire_count as usize);
            let wire = wire.and_then(|wire| std::str::from_utf8(wire).ok());
            let Some(wire) = wire.filter(|wire| !wire.is_empty()) else {
                continue;
            };
            let lent = |face| Face::of(face).platform().is_some();
            let mut any = false;
            // Applying the scene reports lines that cannot be read.
            let _ = exgl::visit_run_fonts_base64(wire, |face, _| any |= lent(face));
            let Some(text) = any.then(|| exgl::decode_base64(wire).ok()).flatten() else {
                continue;
            };
            let runs = text.lines.iter().flat_map(|line| &line.runs);
            for run in runs.filter(|run| lent(run.face_index)) {
                let (face, size) = (run.face_index, run.size_bits);
                let glyphs = run.glyphs.iter().map(|glyph| glyph.gid);
                wanted.extend(glyphs.map(|glyph| LetterKey { face, size, glyph }));
            }
        }
        for key in wanted {
            if self.pictures.find_letter(&key).is_none() {
                self.letter(key);
            }
        }
    }

    fn letter(&mut self, key: LetterKey) {
        let face = Face::of(key.face).platform().expect("a face of Android");
        if !self.fonts.contains_key(&face) {
            let name = self.faces.get(face as usize);
            let font = match name.ok_or_else(|| "a font without a name".into()) {
                Ok(name) => Font::open(name),
                Err(why) => Err(why),
            };
            let font = font.map_err(|why| self.say(why)).ok();
            self.fonts.insert(face, font);
        }
        let Some(Some(font)) = self.fonts.get(&face) else {
            return;
        };
        let letter = match font.draw(key.glyph, f32::from_bits(key.size)) {
            Drawn::Form(form) => Letter::Form(form.into()),
            Drawn::Picture(file, size, edges) => {
                let number = self.pictures.insert(&format!("letter {key:?}"), size);
                self.workers.insert(number, Kept::Png(size, file));
                Letter::Picture(number, edges)
            }
            Drawn::Layers => {
                self.wanted.push(key);
                // Nothing, until the host gives it.
                Letter::Form([].into())
            }
        };
        self.pictures.letter(key, letter);
    }

    /// The glyph, the size in CSS pixels and the face of a letter that the host is to draw now.
    pub fn wanted(&mut self) -> Option<String> {
        self.drawing = self.wanted.pop();
        let key = self.drawing?;
        let face = Face::of(key.face).platform()?;
        let (size, name) = (f32::from_bits(key.size), self.faces.get(face as usize)?);
        Some(format!("{} {size} {name}", key.glyph))
    }

    /// Gives that letter: its pixels, and its edges in CSS pixels right and down from the pen.
    pub fn draw(&mut self, size: [u32; 2], pixels: Vec<u8>, edges: [f32; 4]) {
        let Some(key) = self.drawing.take() else {
            return;
        };
        let number = self.pictures.insert(&format!("letter {key:?}"), size);
        self.workers.insert(number, Kept::Bitmap(size, pixels));
        self.pictures.letter(key, Letter::Picture(number, edges));
        self.again();
    }

    pub fn apply(&mut self, revision: &Revision) {
        self.letters(revision);
        if let Err(why) = self.scene.apply(revision) {
            self.scene = Snapshot::default();
            log(&format!(
                "The canonical renderer cannot read the scene: {why}"
            ));
        }
        self.changed();
    }

    /// Gives the app's vector drawings, as the build encodes them for Android.
    pub fn drawings(&mut self, catalogue: &[u8]) {
        match shapes::Drawing::read_catalogue(catalogue) {
            Ok(drawings) => {
                for (site, drawing) in drawings {
                    self.vectors.insert(site, drawing);
                }
            }
            Err(why) => self.say(why.into()),
        }
        self.again();
    }

    /// Gives the pixels of the picture that the scene names by `source`, or new ones of it.
    pub fn picture(&mut self, source: &str, size: [u32; 2], pixels: Vec<u8>) {
        let number = self.pictures.insert(source, size);
        self.workers.insert(number, Kept::Bitmap(size, pixels));
        self.again();
    }

    pub fn scroll(&mut self, node: u32, to: [f32; 2]) {
        self.scrolled.insert(node, to);
    }

    /// Shows the page for 0, or the dialog or sheet `top`, over `ground` or over what is behind it. Whether to call
    /// this again for the next refresh, though nothing else changes.
    pub fn refresh(
        &mut self,
        top: u32,
        size: Size,
        scale: f32,
        scheme: Scheme,
        ground: Option<[u8; 3]>,
    ) -> bool {
        // The host can show its view before the first scene.
        if self.scene.header.revision == 0 {
            return false;
        }
        if !self.surfaces.contains_key(&top) {
            self.changed();
        }
        let surface = self.surfaces.remove(&top).map_or_else(Surface::open, Ok);
        let mut surface = match surface {
            Ok(surface) => surface,
            Err(why) => {
                self.say(why);
                return false;
            }
        };
        if surface.changed {
            let others = self.surfaces.keys().copied().filter(|&other| other != PAGE);
            let part = Part {
                top: (top != PAGE).then_some(top),
                apart: &others.collect::<Vec<_>>(),
            };
            match exact_painted::read_part(&self.scene, part) {
                Ok(read) => surface.read = Some(read),
                Err(why) => self.say(why),
            }
            (surface.changed, surface.lowered) = (false, None);
        }
        if surface.lowered != Some((scheme, scale)) {
            if let Some(read) = &surface.read {
                let by = match self.scene.window_frame(top) {
                    Some((x, y, ..)) if top != PAGE => [-x, -y],
                    _ => [0.; 2],
                };
                let (mut display, mut clippers) = (read.display.clone(), read.clippers.clone());
                for drawing in &mut display {
                    drawing.rectangle.0 += by[0];
                    drawing.rectangle.1 += by[1];
                }
                for clipper in &mut clippers {
                    clipper.clip.0 += by[0];
                    clipper.clip.1 += by[1];
                }
                let (pictures, vectors) = (&self.pictures, &self.vectors);
                let (page, refused) =
                    lower_rest(display, &clippers, pictures, vectors, scheme, scale);
                refused.into_iter().for_each(|why| self.say(why));
                if let Some(Err(why)) = page.map(|page| surface.tiles.show(&page)) {
                    self.say(why);
                }
            }
            surface.lowered = Some((scheme, scale));
        }
        self.surfaces.insert(top, surface);
        let surfaces = &mut self.surfaces;
        self.workers.give(|key, pixels| {
            for surface in surfaces.values_mut() {
                if surface.asked.remove(&key) {
                    surface.tiles.give(key, pixels.clone());
                }
            }
        });
        let scrolled = |node: u32| match self.scrolled.get(&node) {
            Some(by) => by.map(|by| -(by * scale).round() as i32),
            None => [0, 0],
        };
        let surface = surfaces.get_mut(&top).expect("what is shown");
        let (wanted, busy) = surface.draw(size, ground, scrolled);
        surface.asked.extend(&wanted);
        self.workers.ask(wanted);
        busy || !surface.asked.is_empty() || !self.wanted.is_empty()
    }

    /// What the last refresh of the page for 0 or of a dialog shows.
    pub fn shown(&mut self, top: u32) -> Vec<i32> {
        let surface = self.surfaces.get_mut(&top);
        surface.map_or(vec![0], Surface::shown)
    }

    /// Takes the pixels of a tile's texture, once.
    pub fn pixels(&mut self, top: u32, texture: u32) -> Option<Vec<u8>> {
        self.surfaces.get_mut(&top)?.drawn.remove(&texture)
    }

    /// Forgets the page or a dialog, whose view is gone.
    pub fn end(&mut self, top: u32) {
        self.surfaces.remove(&top);
        self.changed();
    }

    /// Reads the scene again for what is shown at its next refresh.
    fn changed(&mut self) {
        for surface in self.surfaces.values_mut() {
            surface.changed = true;
        }
    }

    /// Lowers what is shown again at its next refresh.
    fn again(&mut self) {
        for surface in self.surfaces.values_mut() {
            surface.lowered = None;
        }
    }

    fn say(&mut self, why: String) {
        if !self.said.contains(&why) {
            log(&format!("The canonical renderer leaves this out: {why}"));
            self.said.insert(why);
        }
    }
}
