//! What the page paints over the views that show their nodes themselves.
use super::{Drawing, Figure, Read, APART, POSED, SYMBOL, VIEWS};
use std::collections::{BTreeSet, HashMap};

impl Drawing {
    /// Whether a view of its own shows the node, so that the page draws nothing for it.
    pub fn has_own_view(&self) -> bool {
        self.drawn_by_role.is_some() || self.unread.is_some_and(|what| VIEWS.contains(&what))
    }

    /// Whether it is a symbol, which a view shows over what the page draws of the node.
    fn is_symbol(&self) -> bool {
        matches!(self.figure.as_deref(), Some(Figure::Picture(picture)) if picture.kind == SYMBOL)
    }

    fn is_view(&self) -> bool {
        self.has_own_view() || self.is_symbol()
    }

    /// Whether the page draws the box of the node or what is in it.
    fn is_painted(&self) -> bool {
        let has_box = self.paint.is_some() || self.decor.is_some();
        let has_content = self.glyphs.is_some() || self.figure.is_some() && !self.is_symbol();
        !self.has_own_view() && (has_box || has_content)
    }
}

impl Read {
    /// Gives a node that a view of its own shows, or a symbol, a place in the list with [`APART`] too,
    /// if something is painted over it. That comes after the place, and all else in the same scroller
    /// before. So what is over many such views is together, in one layer over all of them.
    pub fn raise(&mut self) {
        if !self.display.iter().any(Drawing::is_view) {
            return;
        }
        // The scroller that each clipper is in or is, if any.
        let mut scrollers: HashMap<u32, u32> = HashMap::new();
        for clipper in &self.clippers {
            let around = clipper
                .within
                .and_then(|node| scrollers.get(&node).copied());
            let own = clipper.content.map(|_| clipper.node);
            scrollers.extend(own.or(around).map(|scroller| (clipper.node, scroller)));
        }
        let scroller = |drawing: &Drawing| drawing.within.and_then(|node| scrollers.get(&node));
        let is_apart = |drawing: &Drawing| matches!(drawing.unread, Some(APART | POSED));
        // Each drawing by its place in the list, and whether this is only the place of its view.
        let mut order = Vec::with_capacity(self.display.len());
        let mut first = 0;
        for list in self.display.chunk_by(|one, next| {
            !is_apart(one) && !is_apart(next) && scroller(one) == scroller(next)
        }) {
            let (levels, covered) = levels(list);
            for level in 0..=levels.iter().copied().max().unwrap_or(0) {
                let drawn = (0..list.len()).filter(|nth| levels[*nth] == level);
                order.extend(drawn.map(|nth| (first + nth, false)));
                let views = covered.iter().filter(|nth| levels[**nth] == level);
                order.extend(views.map(|nth| (first + nth, true)));
            }
            first += list.len();
        }
        if order.len() == self.display.len() {
            return;
        }
        let list = std::mem::take(&mut self.display);
        let places: Vec<_> = list.iter().map(|it| (it.node, it.within)).collect();
        let mut list: Vec<_> = list.into_iter().map(Some).collect();
        self.display
            .extend(order.into_iter().filter_map(|(nth, is_place)| {
                let (node, within) = places[nth];
                match is_place {
                    true => Some(Drawing::apart(node, within, None, APART)),
                    false => list[nth].take(),
                }
            }));
    }
}

/// The views in the list that something is painted over, and for each drawing how many of those are
/// under it and over each other.
fn levels(list: &[Drawing]) -> (Vec<usize>, BTreeSet<usize>) {
    let (mut levels, mut covered) = (Vec::with_capacity(list.len()), BTreeSet::new());
    // The views and what is over one, by their upper edges, and the height of the tallest.
    let (mut below, mut tallest) = (BTreeSet::new(), 0);
    for (nth, drawing) in list.iter().enumerate() {
        let (x, y, width, height) = drawing.rectangle;
        let (is_view, paints) = (drawing.is_view(), drawing.is_painted());
        let mut level = 0;
        if is_view || paints {
            let from = (y.floor() as i32).saturating_sub(tallest);
            let to = (y + height).ceil() as i32;
            for &(_, other) in below.range((from, 0)..(to, 0)) {
                let under: &Drawing = &list[other];
                let (left, top, w, h) = under.rectangle;
                if x >= left + w || left >= x + width || y >= top + h || top >= y + height {
                    continue;
                }
                let covers = paints && under.is_view();
                if covers {
                    covered.insert(other);
                }
                level = level.max(levels[other] + usize::from(covers));
            }
        }
        levels.push(level);
        if is_view || level > 0 {
            below.insert((y.floor() as i32, nth));
            tallest = tallest.max(height.ceil() as i32 + 1);
        }
    }
    (levels, covered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Clipper, Paint, Picture};

    /// A drawing of a node at `y`, of 10 by 10.
    fn at(node: u32, y: f32, change: impl Fn(&mut Drawing)) -> Drawing {
        let mut drawing = Drawing::apart(node, None, None, "");
        (drawing.unread, drawing.rectangle) = (None, (0., y, 10., 10.));
        change(&mut drawing);
        drawing
    }

    fn painted(drawing: &mut Drawing) {
        drawing.paint = Some(Paint::default());
    }

    fn video(drawing: &mut Drawing) {
        drawing.unread = Some(VIEWS[3]);
    }

    fn symbol(drawing: &mut Drawing) {
        drawing.figure = Some(Box::new(Figure::Picture(Picture {
            kind: SYMBOL,
            source: "star".into(),
            fit: 0,
            tint: None,
            stand_in: None,
        })));
    }

    /// The nodes in the order of the list after it was raised. The place of a view is negative.
    fn raised(display: Vec<Drawing>, clippers: Vec<Clipper>) -> Vec<i64> {
        let mut read = Read {
            revision: 0,
            accessibility: vec![],
            display,
            clippers,
            covered: vec![],
            layers: vec![],
            hidden: vec![],
            owned: vec![],
        };
        read.raise();
        let place = |drawing: &Drawing| match drawing.unread {
            Some(APART) => -i64::from(drawing.node),
            _ => drawing.node.into(),
        };
        read.display.iter().map(place).collect()
    }

    #[test]
    fn what_is_over_views_is_together_after_all_of_them() {
        let list = vec![
            at(1, 0., |ground| {
                painted(ground);
                ground.rectangle.3 = 100.;
            }),
            at(2, 0., video),
            at(3, 5., painted),
            at(4, 20., painted),
            at(5, 40., symbol),
            at(6, 45., painted),
            at(7, 60., symbol),
        ];
        // Nothing is over 7, and 4 is over none.
        assert_eq!(raised(list, vec![]), [1, 2, 4, 5, 7, -2, -5, 3, 6]);
    }

    #[test]
    fn a_page_with_nothing_over_a_view_stays_as_it_is() {
        let list = vec![at(1, 0., painted), at(2, 0., symbol), at(3, 10., painted)];
        assert_eq!(raised(list, vec![]), [1, 2, 3]);
    }

    #[test]
    fn a_view_over_what_is_over_another_has_the_next_layer_over_it() {
        let list = vec![
            at(1, 0., video),
            at(2, 5., painted),
            at(3, 8., symbol),
            at(4, 12., painted),
        ];
        assert_eq!(raised(list, vec![]), [1, -1, 2, 3, -3, 4]);
    }

    #[test]
    fn what_a_scroller_holds_stays_together() {
        let clipper = |node, content| Clipper {
            node,
            within: None,
            clip: (0., 0., 100., 100.),
            content,
        };
        let within = |node| {
            move |drawing: &mut Drawing| {
                painted(drawing);
                drawing.within = Some(node);
            }
        };
        let list = vec![
            at(1, 0., |drawing| {
                symbol(drawing);
                drawing.within = Some(10);
            }),
            at(2, 0., within(10)),
            at(3, 20., within(10)),
            at(4, 0., within(11)),
            at(5, 0., painted),
        ];
        // The box 11 only clips, and what is over the scroller is over the symbol too.
        let clippers = vec![clipper(10, Some((100., 200.))), clipper(11, None)];
        assert_eq!(raised(list, clippers), [1, 3, -1, 2, 4, 5]);
    }
}
