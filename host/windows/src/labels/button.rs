//! A native caption occupies the part of the button left by its symbol (LLP 1258.003).
use super::*;
fn captions<'a>(view: &'a View<'_>, id: u32) -> impl Iterator<Item = (u32, &'a str)> {
    let scene = view.snapshot;
    scene
        .item(id)
        .into_iter()
        .flat_map(|item| item.children.iter())
        .filter_map(|&child| {
            let text = scene.row::<Text>(child)?.1.trim();
            (!text.is_empty() && !scene.display_none(child)).then_some((child, text))
        })
}

#[cfg(feature = "artwork")]
pub(super) fn first(view: &View<'_>, id: u32) -> u32 {
    captions(view, id).next().map_or(id, |(node, _)| node)
}

impl Labels {
    pub(super) fn button(
        &mut self,
        view: &View<'_>,
        frame: &mut Frame,
        mut label: Label<'_>,
        batch: &mut Option<&mut Vec<Quad>>,
    ) -> Result<()> {
        let face = view.companion.caption(label.id);
        if !view
            .snapshot
            .item(label.id)
            .is_some_and(|item| Kind::of(item.node.kind) == Some(Kind::Button))
        {
            return self.draw(view, frame, label, None, batch);
        }
        let mut texts = captions(view, label.id);
        let Some((first, title)) = texts.next() else {
            return self.draw(view, frame, label, None, batch);
        };
        label.face = first;
        let title_style = view.companion.caption(first);
        let wraps = title_style.wrap.or(face.wrap).unwrap_or(true);
        let single = title_style.clamp.or(face.clamp).unwrap_or(false);
        label.white_space = if single || !wraps {
            WhiteSpace::Nowrap
        } else {
            WhiteSpace::Normal
        };
        let inset = 12.min((label.rect.w - 1).max(0) / 2);
        label.rect = label.rect.inset([0, inset, 0, inset]);
        label.width = label.rect.w.max(1) as u32;
        let second = texts.next();
        if let Some((node, subtitle)) = second.filter(|_| face.column) {
            let lines = [(first, title), (node, subtitle)];
            let mut heights = [0; 2];
            for ((node, text), height) in lines.into_iter().zip(&mut heights) {
                let style = Style {
                    face: Face::of(view, node),
                    space: label.white_space,
                    rtl: false,
                    clamp: 0,
                    balance: false,
                    break_words: false,
                    height: None,
                };
                let mut runs = Runs::default();
                runs.push(text, style.space, style.face, None, language(view, node));
                let size = (label.width as f32, 1e6);
                *height = self.measure.layout(&runs, &style, size)?.1.height as i32;
            }
            label.rect.y += (label.rect.h - heights[0] - heights[1] - 1) / 2;
            for ((face, text), height) in lines.into_iter().zip(heights) {
                label.rect.h = height;
                self.draw(
                    view,
                    frame,
                    Label {
                        face,
                        text,
                        ..label
                    },
                    None,
                    batch,
                )?;
                label.rect.y += height + 1;
            }
            return Ok(());
        }
        let text = if second.is_none() { title } else { label.text };
        self.draw(view, frame, Label { text, ..label }, None, batch)
    }
}
