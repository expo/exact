//! Where a list whose rows all snap the same way comes to rest, for a host that scrolls it.
use super::*;

impl WindowReader<'_> {
    /// A plain list with one aligned root filling each row can describe its
    /// unmounted targets with the same heights that place the mounted rows.
    pub(crate) fn snap_rows(self, core: &CoreSession, id: SlotId) -> Option<String> {
        use core::fmt::Write;
        use exact_core::style_ir::literal;
        fn inner_target(
            reader: &exact_core::scene_delta::ReaderProjection,
            id: SlotId,
            vertical: bool,
        ) -> bool {
            let children = reader.child_order(id);
            (0..children.len()).any(|i| {
                let child = children.get(i).unwrap();
                reader
                    .extended(child)
                    .is_some_and(|e| literal::scroll_snap_align_along(e.snap >> 4, vertical) != 0)
                    || inner_target(reader, child, vertical)
            })
        }
        let list = self.get(id)?.0;
        let vertical = !list.options.across();
        let edge = usize::from(vertical);
        let index = list.index.borrow();
        let reader = core.reader();
        let mut rule = None;
        for mount in list.mounted.iter() {
            let Child::Row(_) = mount.child else {
                continue;
            };
            let wrapper = mount.slot?;
            let children = reader.child_order(wrapper);
            if children.len() != 1 {
                return None;
            }
            let root = children.get(0)?;
            let frame = core.host_frame(&reader.get(root)?);
            if frame[edge] != 0.
                || frame[edge + 2] != core.host_frame(&reader.get(wrapper)?)[edge + 2]
            {
                return None;
            }
            let snap = reader.extended(root)?.snap;
            let align = literal::scroll_snap_align_along(snap >> 4, vertical);
            if align == 0 || inner_target(&reader, root, vertical) {
                return None;
            }
            let [top, right, bottom, left] = crate::native_tables::scroll_edges(core, root, true);
            let (top, bottom) = if vertical {
                (top, bottom)
            } else {
                (left, right)
            };
            let current = (
                align,
                u8::from(snap & literal::SNAP_STOP_ALWAYS != 0),
                top,
                bottom,
            );
            if rule
                .replace(current)
                .is_some_and(|previous| previous != current)
            {
                return None;
            }
        }
        let (align, stop, top, bottom) = rule?;
        let port = core.scroll_port(id)?;
        let rtl = !vertical && core.computed_style(id).is_some_and(|s| s.scrolls_left());
        let align = crate::native_tables::physical_snap_align(u32::from(align), rtl);
        let origin = if vertical {
            port.top + port.padding[0]
        } else if rtl {
            let right = port.width - port.padding[1];
            port.left + (right - index.total_height() as f32).max(port.padding[3])
        } else {
            port.left + port.padding[3]
        };
        let first = origin - top as f32 / 64.;
        // The stride includes the gap. The snap area ends at the card edge.
        let extra = (top as f32 + bottom as f32) / 64. - index.gap() as f32;
        let mut rows = alloc::format!("{align} {stop} {first} {extra}");
        // Runs advance in physical order, starting with the leftmost clip.
        let stride = |i| index.stride(if rtl { index.len() - 1 - i } else { i });
        let mut start = 0;
        while start < index.len() {
            let height = stride(start)?;
            let mut end = start + 1;
            while end < index.len() && stride(end) == Some(height) {
                end += 1;
            }
            write!(rows, " {} {height}", end - start).unwrap();
            start = end;
        }
        Some(rows)
    }
}
