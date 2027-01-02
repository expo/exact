//! The lines of a text. Each box draws its own under all the text inside it, in its own colour, size
//! and place (CSS Text Decoration 3 §2).
use super::*;
use exact_core_engine::ParagraphFacts;
use exact_scene::TextLineInk;

/// What the app says of the lines of a run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineLook {
    /// The colours of the lines that the font places, in RGBA order: the underline, and the line
    /// through the text.
    pub inks: [Option<u32>; 2],
    /// The lines that the host places, in the order that it draws them: each covers those before it,
    /// and the strikes come last.
    pub placed: Box<[Placed]>,
}

/// A line that the host places.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// Through the letters and not under them.
    pub through: bool,
    /// Without one, the line has the colour of its letters.
    pub ink: Option<u32>,
    /// From the baseline to the top of the line, in layout pixels. Without one, the font decides.
    pub offset: Option<f32>,
    /// The box around the run that draws the line, unless the run itself does.
    pub around: Option<Around>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Around {
    /// The colour of its letters. Without one, they have the colour of the whole text.
    pub letters: Option<u32>,
    pub face: ParagraphFacts,
}

impl LineLook {
    /// Give the host the lines that the font places. Where a host places one in a part of a text, it
    /// places them all, so that a line has one edge from end to end. `around` is the box that draws
    /// the lines of the run, unless the run itself does.
    pub fn take(&mut self, lines: &mut u8, around: Option<Around>) {
        let mut placed = std::mem::take(&mut self.placed).into_vec();
        for line in &mut placed {
            line.around = line.around.or(around);
        }
        for (i, ink) in self.inks.iter_mut().enumerate() {
            if *lines >> i & 1 != 0 {
                placed.push(Placed {
                    through: i == 1,
                    ink: ink.take(),
                    offset: None,
                    around,
                });
            }
        }
        *lines &= !3;
        placed.sort_by_key(|line| line.through);
        self.placed = placed.into();
    }
}

/// What of a font gives a line its place and its thickness.
pub fn line_font(face: ParagraphFacts) -> (f32, u16, u16) {
    let weight = if face.weight == 0 { 400 } else { face.weight };
    (face.size, face.family, weight)
}

/// A text whose runs can have lines.
#[derive(Clone, Copy)]
pub struct Lined<'a> {
    pub scene: &'a Snapshot,
    pub companion: &'a TerminalCompanion,
    pub node: u32,
    /// The palette of the whole scene.
    pub page: Palette,
    pub palette: Palette,
    /// The colour of its letters, if it is fixed.
    pub ink: Option<u32>,
}

impl Lined<'_> {
    fn row(&self, id: u32) -> TextLineInk {
        let row = self.scene.row::<TextLineInk>(id);
        row.map_or_else(Default::default, |(row, _)| *row)
    }

    fn face(&self, id: u32) -> Option<ParagraphFacts> {
        let meta = self.companion.node(id)?;
        let mut face = meta.paragraph?;
        if face.weight == 0 && meta.semantic_tag.as_deref() == Some("strong") {
            face.weight = 700;
        }
        Some(face)
    }

    /// The colours around and in the letters of `id`, which is in this text.
    fn colours(&self, id: u32) -> (Palette, Option<u32>) {
        let Some(parent) = self.scene.parent(id).filter(|_| id != self.node) else {
            return (self.palette, self.ink);
        };
        let (palette, ink) = self.colours(parent);
        let palette = palette.enter(self.companion, id);
        (palette, palette.text_ink(self.scene, id).or(ink))
    }

    /// The colours around and in the letters of a box that holds this text.
    fn colours_around(&self, id: u32) -> (Palette, Option<u32>) {
        let palette = self.page.at(self.scene, self.companion, Some(id));
        if palette.contrast().is_some() {
            let ink = self.palette.text_ink(self.scene, id);
            return (self.palette, ink.or(self.ink));
        }
        let coloured = |id: u32| {
            let palette = self.page.at(self.scene, self.companion, Some(id));
            palette.text_ink(self.scene, id)
        };
        // Letters that take their colour from the box can change it with a state.
        let ink = match (coloured(id), coloured(self.node)) {
            (ink, own) if ink == own => self.ink,
            (ink, _) => ink.or_else(|| Some(palette.canvas_text())),
        };
        (palette, ink)
    }

    /// The underlines of the run `id`, or the strikes through it, from its own to the outermost.
    fn lines(&self, id: u32, through: bool, palette: Palette, alpha: u32) -> Vec<Placed> {
        let kind = u32::from(through);
        // Its box draws this line over the same one of a box around it, or apart from it.
        let (again, apart) = (8 << (2 * kind), 16 << (2 * kind));
        let parent = |id| {
            let lined = |&id: &u32| {
                let meta = self.companion.node(id);
                meta.is_some_and(|m| m.text_decoration_line >> kind & 1 != 0)
            };
            self.scene.parent(id).filter(lined)
        };
        let mut found = Vec::new();
        let mut next = Some(id);
        let mut inside = true;
        while let Some(shown) = next {
            // Without a start of its own, the line is the one of the parent, if that has any.
            let mut owner = shown;
            while self.row(owner).lines & (again | apart) == 0 {
                let Some(above) = parent(owner) else { break };
                inside &= owner != self.node;
                owner = above;
            }
            let row = self.row(owner);
            let (palette, ink) = match (owner == id, inside) {
                (true, _) => (palette, None),
                (_, true) => self.colours(owner),
                _ => self.colours_around(owner),
            };
            let around = (owner != id).then(|| Around {
                letters: ink.map(|ink| faded(ink, alpha)),
                face: self
                    .face(owner)
                    .or(self.face(self.node))
                    .unwrap_or_default(),
            });
            // High contrast draws each line in the colour of its letters.
            let own = row.lines >> kind & 1 != 0 && palette.contrast().is_none();
            let pair = match through {
                true => [row.through_light, row.through_dark],
                false => [row.underline_light, row.underline_dark],
            };
            found.push(Placed {
                through,
                ink: own.then(|| palette.pick(pair)),
                offset: (!through && row.lines & 4 != 0).then_some(row.underline_offset),
                around,
            });
            inside &= owner != self.node;
            next = parent(owner).filter(|_| self.row(owner).lines & again != 0);
        }
        let letters = |line: &Placed| line.around.and_then(|around| around.letters);
        found.retain(|line| line.ink.or(letters(line)).is_none_or(|ink| ink & 255 != 0));
        found
    }

    /// The lines of the run `id` that a host draws where the font puts them, and what the app says
    /// of its lines. The run has letters of the colour `ink` in this palette.
    pub fn of(
        &self,
        id: u32,
        palette: Palette,
        ink: Option<u32>,
        alpha: u32,
    ) -> (u8, Option<LineLook>) {
        let all = (self.companion.node(id)).map_or(0, |m| m.text_decoration_line);
        if all == 0 {
            return (all, None);
        }
        let mut lines = all;
        let mut look = LineLook::default();
        let own = line_font(self.face(id).unwrap_or_default());
        let opacity = |ink: Option<u32>| ink.unwrap_or(255) & 255;
        let drawn = |line: &Placed| {
            let letters = line.around.map_or(ink, |around| around.letters);
            let alpha = opacity(letters);
            let ink = line.ink.map_or(letters, |ink| Some(ink & !255 | alpha));
            (
                ink,
                line.offset,
                line.around.map_or(own, |a| line_font(a.face)),
            )
        };
        let mut placed = Vec::new();
        for i in (0..2).filter(|i| all >> i & 1 != 0) {
            let mut found = self.lines(id, i == 1, palette, alpha);
            // An equal line is under the inner one.
            found.dedup_by(|outer, inner| drawn(outer) == drawn(inner));
            match &found[..] {
                // The font places it.
                [line]
                    if line.offset.is_none()
                        && drawn(line).2 == own
                        // Its line is as opaque as the letters of the run.
                        && (line.ink.is_some() || opacity(drawn(line).0) == opacity(ink)) =>
                {
                    look.inks[i] = line.ink.or(drawn(line).0.filter(|own| Some(*own) != ink));
                }
                _ => {
                    lines &= !(1 << i);
                    placed.extend(found.into_iter().rev());
                }
            }
        }
        if !placed.is_empty() {
            look.placed = placed.into();
            look.take(&mut lines, None);
        }
        let changed = lines != all || look != LineLook::default();
        (lines, changed.then_some(look))
    }
}
