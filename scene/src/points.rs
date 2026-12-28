//! The boxes under a point, from the front, for `elementFromPoint`.
use crate::{Node, Paint, Placement, Slop, Snapshot};
use std::rc::Rc;

/// What the engine knows of a node beside its scene rows.
pub struct Reading {
    pub id: Option<Rc<str>>,
    /// How far the content has scrolled.
    pub travel: [f64; 2],
    /// `false` with `pointer-events="none"`, also from around the node.
    pub hears: bool,
    pub clips: bool,
    pub layer: Option<Layer>,
}

/// A box over the page, which the boxes around it neither clip nor place in their order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Layer {
    /// The place of its opening among those of the others.
    pub opened: usize,
    /// Every point outside it belongs to its backdrop.
    pub modal: bool,
}

struct Area {
    parent: Option<usize>,
    id: Option<Rc<str>>,
    placement: Placement,
    /// The left, top, right and bottom that take a press, or none.
    hears: Option<[f64; 4]>,
    /// The part that shows the children.
    clip: Option<[f64; 4]>,
    layer: Option<Layer>,
}

/// The boxes on screen, in paint order.
pub struct Points(Vec<Area>);

fn holds([left, top, right, bottom]: [f64; 4], [x, y]: [f64; 2]) -> bool {
    (left..right).contains(&x) && (top..bottom).contains(&y)
}

impl Snapshot {
    /// `read` answers for one node, or none for one that shows nothing.
    pub fn points(&self, mut read: impl FnMut(&Node) -> Option<Reading>) -> Points {
        let mut boxes = Vec::new();
        let mut layers = Vec::new();
        for &root in &self.roots {
            self.point_boxes((root, None, false), &mut read, &mut boxes, &mut layers);
        }
        let mut next = 0;
        while next < layers.len() {
            layers[next..].sort_by_key(|(layer, ..): &(Layer, _, _, _)| *layer);
            let (layer, node, parent, inert) = layers[next];
            next += 1;
            if layer.modal {
                boxes.iter_mut().for_each(|under: &mut Area| under.hears = None);
            }
            self.point_boxes(
                (node, Some((parent, layer)), inert),
                &mut read,
                &mut boxes,
                &mut layers,
            );
        }
        Points(boxes)
    }

    /// Whether a later entry or a native bar is in place of this part of the scene.
    fn covers_points(&self, id: u32) -> bool {
        #[cfg(exact_native)]
        if self.has_covered() && self.bar_replaces(id) {
            return true;
        }
        self.covered.contains(&id)
    }

    #[allow(clippy::type_complexity)]
    fn point_boxes(
        &self,
        (root, over, inert): (u32, Option<(Option<usize>, Layer)>, bool),
        read: &mut impl FnMut(&Node) -> Option<Reading>,
        boxes: &mut Vec<Area>,
        layers: &mut Vec<(Layer, u32, Option<usize>, bool)>,
    ) {
        let mut stack = vec![(root, over.and_then(|(parent, _)| parent), [0.; 2], inert)];
        while let Some((id, parent, travel, inert)) = stack.pop() {
            let Some(item) = self.item(id).filter(|_| !self.covers_points(id)) else { continue };
            let node = &item.node;
            let Some(reading) = read(node) else { continue };
            let layer = if id == root { over.map(|(_, layer)| layer) } else { None };
            if let Some(found) = reading.layer.filter(|_| layer.is_none()) {
                layers.push((found, id, parent, inert));
                continue;
            }
            let modal = layer.is_some_and(|layer| layer.modal);
            let own = node.flags & crate::flag::AUTHOREDINERT != 0;
            let inert = own || inert && !modal;
            let mut around = parent.map_or(Placement::at(0., 0.), |at: usize| boxes[at].placement);
            around.shift(-travel[0], -travel[1]);
            let Some(placement) = self.sides.placement(Some(around), node, [0.; 2]) else {
                continue;
            };
            let [width, height] = [node.width, node.height].map(f64::from);
            let slop = self.row::<Slop>(id).map_or(Slop::default(), |(slop, _)| *slop);
            let [left, top, right, bottom] =
                [slop.left, slop.top, slop.right, slop.bottom].map(f64::from);
            let hears =
                (reading.hears && !inert).then_some([-left, -top, width + right, height + bottom]);
            let clip = reading.clips.then(|| {
                let edges = self.row::<Paint>(id).map_or([0.; 4], |(paint, _)| {
                    [paint.left, paint.top, paint.right, paint.bottom].map(f64::from)
                });
                [edges[0], edges[1], width - edges[2], height - edges[3]]
            });
            let at = boxes.len();
            boxes.push(Area { parent, id: reading.id, placement, hears, clip, layer });
            let mut inline = [(0i64, 0u32); 16];
            let mut spill = Vec::new();
            let mut push = |child| stack.push((child, Some(at), reading.travel, inert));
            match self.rank_children(&item.children, &mut inline, &mut spill) {
                None => item.children.iter().rev().copied().for_each(&mut push),
                Some(ranked) => ranked.iter().rev().for_each(|&(_, child)| push(child)),
            }
        }
    }
}

impl Points {
    /// The `id` at or around the first box under the point.
    pub fn front(&self, point: [f64; 2]) -> Option<&str> {
        let first = *self.under(point).last()?;
        self.owner(first).map(|(_, id)| id)
    }

    /// The `id` of each box under the point, from the front. A box without one stands for the
    /// nearest box around it that has one, unless the point is also in that box.
    pub fn all(&self, point: [f64; 2]) -> Vec<&str> {
        let under = self.under(point);
        let mut owners = Vec::new();
        for &hit in under.iter().rev() {
            let Some((owner, id)) = self.owner(hit) else { continue };
            let own = owner == hit || under.binary_search(&owner).is_err();
            if own && !owners.iter().any(|&(at, _)| at == owner) {
                owners.push((owner, id));
            }
        }
        owners.into_iter().map(|(_, id)| id).collect()
    }

    fn owner(&self, hit: usize) -> Option<(usize, &str)> {
        std::iter::successors(Some(hit), |&at| self.0[at].parent)
            .find_map(|at| Some((at, self.0[at].id.as_deref()?)))
    }

    /// The places of the boxes that take a press at the point.
    fn under(&self, point: [f64; 2]) -> Vec<usize> {
        if !point.iter().all(|n| n.is_finite()) {
            return Vec::new();
        }
        // Whether the clips at and around each box leave the point to its children.
        let mut open = Vec::with_capacity(self.0.len());
        let mut under = Vec::new();
        for (at, node) in self.0.iter().enumerate() {
            let local = node.placement.within(point);
            let shown = node.layer.is_some() || node.parent.is_none_or(|parent| open[parent]);
            open.push(shown && node.clip.is_none_or(|clip| holds(clip, local)));
            let backdrop = node.layer.is_some_and(|layer| layer.modal);
            if node.hears.is_some_and(|area| backdrop || shown && holds(area, local)) {
                under.push(at);
            }
        }
        under
    }
}
