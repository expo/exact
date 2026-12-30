//! Boxes whose `translate` calculates with the viewport or their own size.
use super::*;
use exact_core_plan::paint::{Offset, Reader};
#[cfg(exact_native)]
use exact_scene::{Sides, TransitionTiming};

/// The boxes, in slot order.
pub(super) type Offsets = Vec<Calculated>;

pub(super) struct Calculated {
    id: SlotId,
    #[cfg(exact_native)]
    now: Offset,
    /// The calculation of the last publication.
    #[cfg(exact_native)]
    published: Option<Offset>,
}

impl<const SELECT: u32> Sites<SELECT> {
    /// Keep the box while its `translate` has a calculation.
    pub(super) fn know_offset(&self, id: SlotId, offset: Option<Offset>) {
        let mut boxes = self.offsets.take();
        match (boxes.binary_search_by_key(&id, |held| held.id), offset) {
            (Ok(_at), Some(_now)) => {
                #[cfg(exact_native)]
                {
                    boxes[_at].now = _now;
                }
            }
            (Err(at), Some(_now)) => boxes.insert(
                at,
                Calculated {
                    id,
                    #[cfg(exact_native)]
                    now: _now,
                    #[cfg(exact_native)]
                    published: None,
                },
            ),
            (Ok(at), None) => {
                boxes.remove(at);
            }
            (Err(_), None) => {}
        }
        self.offsets.set(boxes);
    }

    pub(crate) fn has_offsets(&self) -> bool {
        let boxes = self.offsets.take();
        let any = !boxes.is_empty();
        self.offsets.set(boxes);
        any
    }

    /// The mounted boxes and their offsets, in slot order.
    pub(crate) fn offset_rows(&self, core: &Reader<'_>) -> Vec<(TextNode, [f32; 2])> {
        let mut boxes = self.offsets.take();
        let mut rows = Vec::new();
        boxes.retain_mut(|held| {
            let read = || {
                let row = core.reader().get(held.id)?;
                let (_, site) = self.site(core, row.id)?;
                let [.., width, height] = core.host_frame(&row);
                let paint = core.paint(site.declaration, &row, [width, height])?;
                let (offset, at) = (paint.offset?, paint.translate.unwrap_or_default());
                Some((row, offset, at))
            };
            let Some((row, _offset, at)) = read() else {
                return false;
            };
            #[cfg(exact_native)]
            {
                held.now = _offset;
            }
            rows.push((row, at));
            true
        });
        self.offsets.set(boxes);
        rows
    }
}

#[cfg(exact_native)]
impl<const SELECT: u32> Sites<SELECT> {
    /// Add the published boxes that a resize moved, which the delta does not name.
    pub(crate) fn add_offsets(
        &self,
        core: &Reader<'_>,
        numbers: &NodeNumbers,
        last: &Projection,
        changed: &mut Vec<TextNode>,
    ) {
        let boxes = self.offset_rows(core);
        if boxes.is_empty() {
            return;
        }
        // Both lists are in slot order.
        let mut rest = core::mem::take(changed).into_iter().peekable();
        for (row, now) in boxes {
            let compare = |other: &TextNode| {
                core.table_work().count(|c| c.keys_compared += 1);
                other.id.cmp(&row.id)
            };
            while let Some(before) = rest.next_if(|other| compare(other).is_lt()) {
                changed.push(before);
            }
            if rest.peek().is_some_and(|other| compare(other).is_eq()) {
                continue;
            }
            // A node can have its number before it is published.
            let node = (numbers.held(row.id)).filter(|_| last.rows.index(row.id).is_some());
            if node.is_some_and(|node| shown(&last.tables.sides, node.into()) != now) {
                changed.push(row);
            }
        }
        changed.extend(rest);
    }

    /// Do not play the `translate` transition of a box that only the viewport or its own size
    /// moved: its calculation is the published one.
    pub(crate) fn settle_offsets(
        &self,
        core: &Reader<'_>,
        numbers: &NodeNumbers,
        last: &Projection,
        new: &mut Sides,
    ) {
        let boxes = self.offsets.take();
        for (&node, (row, _)) in &mut new.transforms {
            if row.transitions & 4 == 0 || [row.tx, row.ty] == shown(&last.tables.sides, node) {
                continue;
            }
            let held = numbers
                .resolve(&core.reader(), row.node)
                .and_then(|id| boxes.binary_search_by_key(&id, |held| held.id).ok())
                .map(|at| &boxes[at]);
            if held.is_some_and(|held| held.published == Some(held.now)) {
                row.translate_timing = TransitionTiming {
                    curve: u32::MAX,
                    ..Default::default()
                };
            }
        }
        self.offsets.set(boxes);
    }

    pub(crate) fn publish_offsets(&self) {
        let mut boxes = self.offsets.take();
        for held in &mut boxes {
            held.published = Some(held.now);
        }
        self.offsets.set(boxes);
    }
}

#[cfg(exact_native)]
fn shown(sides: &Sides, node: u64) -> [f32; 2] {
    let row = sides.transforms.get(&node);
    row.map_or([0.; 2], |(row, _)| [row.tx, row.ty])
}
