//! The native view stays a measured leaf. Each assigned node has a separate
//! solver viewport and keeps its place in the session's tree.
use super::*;

impl CoreLayoutDriver {
    pub(super) fn slot_space(mut space: ConstraintSpace, width: LayoutUnit) -> ConstraintSpace {
        space.available = [Available::Definite(width), Available::MaxContent];
        space.percent_basis = [Some(width), None];
        space
    }

    pub(super) fn fit_slots(
        &mut self,
        specs: &mut [(NodeKey, ConstraintSpace, Solver)],
        dirty: &mut Vec<SlotId>,
        seen: &mut FlushMarks,
    ) -> bool {
        let mut resized = false;
        let mut columns = BTreeMap::new();
        for (i, (viewport, space, _)) in specs.iter_mut().enumerate() {
            let id = self.roots[i];
            let key = slot_key(id);
            let Some(node) = self.nodes.find(&key) else {
                continue;
            };
            let Some(old) = node.root.as_ref().and_then(|r| r.slot_top) else {
                continue;
            };
            let Some(parent) = node.parent else { continue };
            let Some(card) = self.nodes.find(&slot_key(parent)) else {
                continue;
            };
            let offer = self.pane_size(id);
            let width = offer.map_or(card.size.width, |(w, _)| LayoutUnit::from_raw(w));
            let y = columns.entry(parent).or_insert(LayoutUnit::ZERO);
            let top = if offer.is_some() {
                LayoutUnit::ZERO
            } else {
                *y
            };
            *y = *y + node.size.height;
            let resize = node.root_space().is_none_or(|s| s.width != width.raw());
            if !resize && old == top {
                continue;
            }
            self.save_meta(id);
            let root = self.nodes.find_mut(&key).unwrap().root_mut();
            root.slot_top = Some(top);
            seen.push(dirty, id);
            if resize {
                let size = Constraints {
                    width: width.raw(),
                    height: 0,
                };
                root.space = Some(size);
                let mut style = viewport_style(size);
                style.size[1] = LengthValue::Auto;
                self.job.txn_set_shared_style(*viewport, Rc::new(style));
                *space = Self::slot_space(*space, width);
                resized = true;
            }
        }
        // A host measurement wins. Until then, an auto-sized container
        // reserves the height of the fallback column, including on removal.
        columns.retain(|&id, _| {
            self.nodes.find(&slot_key(id)).is_some_and(|n| {
                n.style.height == exact_core::style_ir::StyleValue::Auto
                    && !self.intrinsic.contains_key(&id)
            })
        });
        if self
            .observations
            .as_ref()
            .map_or(columns.is_empty(), |s| s.slot_heights == columns)
        {
            return resized;
        }
        let state = Rc::make_mut(self.observations.get_or_insert_with(Default::default));
        let mut changed = Vec::new();
        for (&id, &height) in &columns {
            if state.slot_heights.get(&id) != Some(&height) {
                changed.push(id);
            }
        }
        changed.extend(
            state
                .slot_heights
                .keys()
                .filter(|id| !columns.contains_key(id))
                .copied(),
        );
        state.slot_heights = columns;
        for id in changed {
            if let Some(key) = self.nodes.find(&slot_key(id)).and_then(|n| n.key) {
                self.refresh_leaf(id, key);
                resized = true;
            }
        }
        for id in self.releafed.drain(..) {
            seen.push(dirty, id);
        }
        resized
    }
}
