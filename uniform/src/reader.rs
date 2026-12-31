//! Turns each scene of the engine into a page, for a window that knows its scene as the engine has it.
use crate::{
    Colours, Encoded, Face, Letter, LetterKey, Look, Manner, Page, Picture, Pictures, RowLine,
    Scheme, Texts, Vectors, lower_rest, mark_links,
};
use exact_painted::{APART, Drawing, Part};
use exact_scene::{Snapshot, exgl::ExglDocument};
use exact_vector::record::Seg;
use std::{collections::HashSet, ops::Range, sync::Arc};

/// What a letter of one of the system's fonts draws. Positions are in CSS pixels, right and down from the
/// pen on the baseline.
pub enum Drawn {
    Form(Vec<Seg>),
    /// In its own colours, with its left, top, right and bottom edges.
    Picture(Picture, [f32; 4]),
}

/// A picture of the page, or a letter that has colours of its own.
pub enum Kept<P> {
    Page(P),
    Letter(Picture),
}

impl<P: Encoded> Encoded for Kept<P> {
    fn decode(&self) -> Picture {
        match self {
            Self::Page(picture) => picture.decode(),
            Self::Letter(picture) => picture.clone(),
        }
    }

    fn raster(&self, key: &crate::RasterKey) -> crate::Bytes {
        match self {
            Self::Page(picture) => picture.raster(key),
            Self::Letter(picture) => key.resample(picture),
        }
    }
}

/// What a window draws: a page, and what has changed of the pictures that it names.
pub struct Sheet<P> {
    pub page: Page,
    /// Those that are new, by their numbers.
    pub pictures: Vec<(u32, Kept<P>)>,
    pub gone: Vec<u32>,
}

impl<P> Sheet<P> {
    /// That of [`Page::of_posed`].
    pub fn of_posed(node: u32, opacity: f32) -> Self {
        Self {
            page: Page::of_posed(node, opacity),
            pictures: vec![],
            gone: vec![],
        }
    }
}

/// What a host knows of a scene that the scene does not say.
#[derive(Clone, Copy)]
pub struct Known<'a> {
    /// The dialogs and popovers. The page has none of them, and an open one is a sheet of its own.
    pub layers: &'a [u32],
    /// The boxes that the host moves or fades, each of which is a sheet of its own too. What they are in
    /// says where they are, in [`Page::apart`].
    pub moving: &'a [u32],
    /// The texts with links, each with the bytes of those, and whether it is shown dark.
    pub links: &'a [(u32, Vec<Range<usize>>, bool)],
    /// The translucent nodes in order, each with its opacity, where the scene does not say.
    pub faded: &'a [(u32, f32)],
    /// What states change, in the order of the nodes.
    pub looks: &'a [Look],
    /// Those under rows, in the order of the nodes.
    pub lines: &'a [RowLine],
    pub colours: Colours<'a>,
    /// The boxes, in order, that transforms turn, scale or move. Each is a sheet of its own.
    pub posed: &'a [u32],
    /// The colour of a link where the system's colours take the place of the app's.
    pub forced: Option<u32>,
}

pub struct Reader<P> {
    pictures: Pictures,
    vectors: Vectors,
    letter: fn(LetterKey) -> Option<Drawn>,
    texts: Texts,
    /// The numbers and the data of the pictures since the last sheet.
    new: Vec<(u32, Kept<P>)>,
    gone: Vec<u32>,
    said: HashSet<String>,
}

impl<P> Reader<P> {
    /// `vectors` are the app's drawings, and `letter` draws a letter of one of the system's fonts.
    pub fn new(vectors: Vectors, letter: fn(LetterKey) -> Option<Drawn>) -> Self {
        Self {
            pictures: Pictures::default(),
            vectors,
            letter,
            texts: Texts::default(),
            new: vec![],
            gone: vec![],
            said: HashSet::new(),
        }
    }

    pub fn has(&self, source: &str) -> bool {
        self.pictures.size(source).is_some()
    }

    /// Gives the picture that the scene names by `source`, and its size in pixels.
    pub fn picture(&mut self, source: &str, size: [u32; 2], picture: P) {
        self.forget(source);
        let number = self.pictures.insert(source, size);
        self.new.push((number, Kept::Page(picture)));
    }

    /// Fit the original in the box, but enlarge from the pixels the host supplied.
    #[cfg(feature = "reduced-pictures")]
    pub fn reduced_picture(
        &mut self,
        source: &str,
        natural: [u32; 2],
        pixels: [u32; 2],
        picture: P,
    ) {
        self.picture(source, natural, picture);
        self.pictures.reduced(source, pixels);
    }

    /// Forgets a picture that the scene names no more.
    pub fn forget(&mut self, source: &str) {
        if let Some(number) = self.pictures.remove(source) {
            self.new.retain(|(new, _)| *new != number);
            self.gone.push(number);
        }
    }

    /// The page of a scene, or of the box `top` in it, for a screen that shows a CSS pixel as `scale`
    /// of its own. None, and a word on the reason, when the scene cannot be read.
    pub fn read(
        &mut self,
        scene: &Snapshot,
        top: Option<u32>,
        known: &Known,
        scheme: Scheme,
        scale: f32,
    ) -> Option<Sheet<P>> {
        self.sheet(scene, top, known, scheme, scale, [0.; 2])
    }

    /// The page of a box that a transform moves, moved right and down by so many CSS pixels.
    pub fn read_posed(
        &mut self,
        scene: &Snapshot,
        top: u32,
        known: &Known,
        scheme: Scheme,
        scale: f32,
        by: [f32; 2],
    ) -> Option<Sheet<P>> {
        self.sheet(scene, Some(top), known, scheme, scale, by)
    }

    fn sheet(
        &mut self,
        scene: &Snapshot,
        top: Option<u32>,
        known: &Known,
        scheme: Scheme,
        scale: f32,
        by: [f32; 2],
    ) -> Option<Sheet<P>> {
        let others = known.layers.iter().chain(known.moving).copied();
        let apart = &others.filter(|node| Some(*node) != top).collect::<Vec<_>>();
        let mut varied: Vec<_> = known.looks.iter().filter_map(Look::fades).collect();
        varied.dedup();
        let part = Part {
            top,
            apart,
            posed: known.posed,
            faded: known.faded,
            varied: &varied,
            ..Part::default()
        };
        let read = self.texts.read(scene, part);
        let mut read = read.map_err(|why| self.say(why)).ok()?;
        let is_shown = |drawing: &Drawing| {
            drawing.unread != Some(APART) || known.moving.contains(&drawing.node)
        };
        read.display.retain(is_shown);
        if known.forced.is_some() {
            let all = read.display.iter_mut();
            all.for_each(|drawing| crate::forced::forced(scene, drawing));
        }
        for (node, links, dark) in known.links {
            let mut texts = read.display.iter_mut().filter(|text| text.node == *node);
            if let Some(text) = texts.next().and_then(|text| text.glyphs.as_mut()) {
                mark_links(Arc::make_mut(text), links, *dark, known.forced);
            }
        }
        for text in read.display.iter().filter_map(|text| text.glyphs.as_ref()) {
            self.letters(text);
        }
        if top.is_some_and(|top| known.posed.contains(&top)) {
            for clipper in &mut read.clippers {
                (clipper.clip.0, clipper.clip.1) = (clipper.clip.0 + by[0], clipper.clip.1 + by[1]);
            }
        }
        let manner = Manner {
            scheme,
            scale,
            by,
            looks: known.looks,
            lines: known.lines,
            colours: known.colours,
        };
        let (page, refused) = lower_rest(
            &read.display,
            &read.clippers,
            &self.pictures,
            &self.vectors,
            manner,
        );
        refused.into_iter().for_each(|why| self.say(why));
        Some(Sheet {
            page,
            pictures: std::mem::take(&mut self.new),
            gone: std::mem::take(&mut self.gone),
        })
    }

    /// Draws the letters that the renderer's own fonts do not have, each once.
    fn letters(&mut self, text: &ExglDocument) {
        let runs = text.lines.iter().flat_map(|line| &line.runs);
        for run in runs.filter(|run| Face::of(run.face_index).platform().is_some()) {
            for glyph in &run.glyphs {
                let key = LetterKey {
                    face: run.face_index,
                    size: run.size_bits,
                    glyph: glyph.gid,
                };
                if self.pictures.find_letter(&key).is_some() {
                    continue;
                }
                let letter = match (self.letter)(key) {
                    Some(Drawn::Form(form)) => Letter::Form(form.into()),
                    Some(Drawn::Picture(picture, edges)) => {
                        let source = format!("letter {key:?}");
                        let number = self.pictures.insert(&source, picture.size);
                        self.new.push((number, Kept::Letter(picture)));
                        Letter::Picture(number, edges)
                    }
                    None => Letter::Form([].into()),
                };
                self.pictures.letter(key, letter);
            }
        }
    }

    fn say(&mut self, why: String) {
        if !self.said.contains(&why) {
            eprintln!("The uniform renderer leaves this out: {why}");
            self.said.insert(why);
        }
    }
}
