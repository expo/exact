//! Boxes whose `translate` calculates with the viewport or their own size.
use super::*;
use exact_core::SmallSort;
use exact_core_plan::paint::{Offset, Reader};
#[cfg(exact_native)]
use exact_scene::{Sides, TransitionTiming};

/// The boxes, and the viewport of the last publication.
#[derive(Default)]
pub(crate) struct Offsets {
    boxes: Vec<SlotId>,
    #[cfg(exact_native)]
    viewport: [f32; 2],
}

impl<const SELECT: u32> Sites<SELECT> {
    pub(super) fn know_offset(&self, id: SlotId) {
        let mut held = self.offsets.take();
        held.boxes.push(id);
        self.offsets.set(held);
    }

    pub(crate) fn has_offsets(&self) -> bool {
        let held = self.offsets.take();
        let any = !held.boxes.is_empty();
        self.offsets.set(held);
        any
    }

    /// The box's calculation, and the offset that it gives now.
    fn offset(&self, core: &Reader<'_>, row: &TextNode) -> Option<(Offset, [f32; 2])> {
        let (_, site) = self.site(core, row.id)?;
        let [.., width, height] = core.host_frame(row);
        let paint = core.paint(site.declaration, row, [width, height])?;
        Some((paint.offset?, paint.translate.unwrap_or_default()))
    }

    /// The mounted boxes and their offsets, in slot order. They stay known in case a publication
    /// is refused.
    pub(crate) fn offset_rows(&self, core: &Reader<'_>) -> Vec<(TextNode, [f32; 2])> {
        let mut held = self.offsets.take();
        held.boxes.small_sort();
        held.boxes.dedup();
        let read = |id| {
            let row = core.reader().get(id)?;
            let (_, now) = self.offset(core, &row)?;
            Some((row, now))
        };
        let rows: Vec<_> = held.boxes.iter().filter_map(|&id| read(id)).collect();
        held.boxes.clear();
        held.boxes.extend(rows.iter().map(|(row, _)| row.id));
        self.offsets.set(held);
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
        for (row, now) in self.offset_rows(core) {
            // A node can have its number before it is published.
            let node = (numbers.held(row.id)).filter(|_| last.rows.index(row.id).is_some());
            if node.is_some_and(|node| shown(&last.tables.sides, node.into()) != now)
                && changed.iter().all(|other| other.id != row.id)
            {
                changed.push(row);
            }
        }
        changed.small_sort_by_key(|row| row.id);
    }

    /// Do not play the `translate` transition of a box that only the viewport or its own size
    /// moved: its calculation gives the offset last published for the sizes at that time.
    pub(crate) fn settle_offsets(
        &self,
        core: &Reader<'_>,
        numbers: &NodeNumbers,
        last: &Projection,
        new: &mut Sides,
    ) {
        let held = self.offsets.take();
        for (&node, (row, _)) in &mut new.transforms {
            let before = shown(&last.tables.sides, node);
            if row.transitions & 4 == 0 || [row.tx, row.ty] == before {
                continue;
            }
            let reader = core.reader();
            let calculated = numbers.resolve(&reader, row.node).and_then(|id| {
                let at = last.rows.index(id)?;
                let size = &last.tables.items[at].node;
                let (offset, _) = self.offset(core, &reader.get(id)?)?;
                offset.at(held.viewport, [size.width, size.height])
            });
            if calculated == Some(before) {
                row.translate_timing = TransitionTiming {
                    curve: u32::MAX,
                    ..Default::default()
                };
            }
        }
        self.offsets.set(held);
    }

    pub(crate) fn publish_offsets(&self, core: &Reader<'_>) {
        let mut held = self.offsets.take();
        held.viewport = core.viewport().unwrap_or_default();
        self.offsets.set(held);
    }
}

#[cfg(exact_native)]
fn shown(sides: &Sides, node: u64) -> [f32; 2] {
    let row = sides.transforms.get(&node);
    row.map_or([0.; 2], |(row, _)| [row.tx, row.ty])
}
