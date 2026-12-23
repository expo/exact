//! Passive text descendants use the paragraph's box. Byte ranges refer to
//! the displayed string, after whitespace shared by adjacent runs collapses.
use super::*;

pub struct Run {
    pub bytes: std::ops::Range<usize>,
    pub ink: u32,
    pub backgrounds: Vec<u32>,
}

#[derive(Default)]
pub(super) struct Paragraph {
    pub text: String,
    pub runs: Vec<Run>,
    /// The first source run, which measurement takes the font from. Its text can collapse away.
    pub face: Option<u32>,
    /// Inside a run with `display: none`. It shows nothing, but layout still measures it.
    hidden: bool,
    /// The nodes read, for the count of a frame's work.
    pub visited: usize,
    backgrounds: Vec<u32>,
}

pub(super) fn paragraph<'a>(
    view: &View<'a>,
    children: &[u32],
    from: Inherited,
    space: WhiteSpace,
    sample: &mut impl FnMut(u32) -> (Effect, Option<&'a Paint>),
) -> Option<Paragraph> {
    let mut paragraph = Paragraph::default();
    paragraph.collect(view, children, from, space, sample)?;
    if !space.preserves() {
        paragraph.trim();
    }
    Some(paragraph)
}

impl Paragraph {
    fn collect<'a>(
        &mut self,
        view: &View<'a>,
        children: &[u32],
        from: Inherited,
        space: WhiteSpace,
        sample: &mut impl FnMut(u32) -> (Effect, Option<&'a Paint>),
    ) -> Option<()> {
        let interactive = flag::SCROLLS | flag::PRESSABLE | flag::FOCUSABLE | flag::EDITABLE;
        for &id in children {
            self.visited += 1;
            let item = view.snapshot.item(id)?;
            let node = item.node;
            if Kind::of(node.kind) != Some(Kind::Text)
                || (node.width, node.height) != (0., 0.)
                || node.flags & interactive != 0
            {
                return None;
            }
            let palette = from.palette.enter(view.companion, id);
            let ink = palette.text_ink(view.snapshot, id).or(from.ink);
            let meta = view.companion.node(id);
            let alpha = opacity(from.alpha, meta);
            let depth = self.backgrounds.len();
            let hidden = self.hidden;
            let authored = view.snapshot.row::<Authored>(id);
            self.hidden |= authored.is_some_and(|(r, _)| r.state & state::DISPLAYNONE != 0);
            let (change, paint) = sample(id);
            if let Some(p) = paint {
                let color = change
                    .background
                    .unwrap_or_else(|| palette.resolve(view.snapshot, id, *p).background_light);
                let fill = faded(color, alpha);
                if fill & 255 != 0 {
                    self.backgrounds.push(fill);
                }
            }
            // As in layout, children replace a node's own text, but not a formatted time.
            let time = meta.is_some_and(|m| m.semantic_tag.as_deref() == Some("time"));
            let text = view.snapshot.row::<Text>(id);
            let text = text.filter(|_| time || item.children.is_empty());
            if text.is_none() && !item.children.is_empty() {
                let below = Inherited {
                    palette,
                    ink,
                    alpha,
                    ..from
                };
                self.collect(view, &item.children, below, space, sample)?;
            } else {
                self.face.get_or_insert(id);
            }
            if let Some((_, raw)) = text.filter(|_| !self.hidden) {
                let ink = faded(ink.unwrap_or_else(|| palette.canvas_text()), alpha);
                self.append(raw, space, ink);
            }
            self.backgrounds.truncate(depth);
            self.hidden = hidden;
        }
        Some(())
    }

    fn append(&mut self, raw: &str, space: WhiteSpace, ink: u32) {
        for (i, part) in raw
            .split(|c| space == WhiteSpace::PreLine && c == '\n')
            .enumerate()
        {
            if i != 0 {
                self.trim();
            }
            let start = self.text.len();
            if i != 0 {
                self.text.push('\n');
            }
            exact_core_plan::presentation::append_caption(
                &mut self.text,
                part,
                if space.preserves() { 3 } else { 0 },
            );
            if self.text.len() > start {
                self.runs.push(Run {
                    bytes: start..self.text.len(),
                    ink,
                    backgrounds: self.backgrounds.clone(),
                });
            }
        }
    }

    // A space at the end of a run is interior until a hard break or the
    // paragraph end proves otherwise. It belongs to the run that supplied it.
    fn trim(&mut self) {
        if self.text.ends_with(' ') {
            self.text.pop();
            let last = self.runs.last_mut().unwrap();
            last.bytes.end -= 1;
            if last.bytes.is_empty() {
                self.runs.pop();
            }
        }
    }
}

/// Paint in physical pixels at the same position in the batch as the glyphs.
pub fn fill_inline<const HARDWARE: bool>(
    frame: &mut Frame,
    batch: &mut Option<&mut Vec<Quad>>,
    native: &mut impl Native,
    rect: Rect,
    clip: Clip,
    rgba: u32,
) {
    if !batch
        .as_mut()
        .is_some_and(|q| solid(q, rect, SQUARE, clip, rgba))
    {
        finish::<HARDWARE>(frame, batch, native);
        frame.fill(rect, SQUARE, clip, rgba);
    }
}
