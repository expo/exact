//! Whether a text shows all its words (`truncationchange`, LLP 1258.003 D4).
use super::{
    super::{slot_key, CoreLayoutDriver, NodeMeta},
    text_at_width, TypographicLeaf,
};
use exact_core::{
    layout_seam::{LayoutKind, MeasureFont},
    style_ir::TypographyRows,
    SlotId,
};
use exact_layout::*;
use exact_scene::text::line_offer;

/// Rounding moves a height by less than this, 1 px. No line is as low.
const ROUNDING: i32 = 64;

/// Both `nowrap` and `pre` can lose words at the end of a line.
fn unwrapped(rows: &TypographyRows) -> bool {
    matches!(rows.whitespace, 2 | 4)
}

pub(super) fn cuts(leaf: &TypographicLeaf, room: [LayoutUnit; 2]) -> Result<bool, LeafFailure> {
    let Some(rows) = leaf.typography.as_ref() else {
        return Ok(false);
    };
    let [width, height] = room.map(LayoutUnit::raw);
    let text = &leaf.base;
    let measurer = text.measurer.borrow();
    let font = |rows| MeasureFont {
        size: text.font,
        typography: Some(rows),
        runs: leaf.runs.as_deref(),
    };
    if unwrapped(rows) && text.words(&measurer, font(rows))?.width > line_offer(width) {
        return Ok(true);
    }
    if rows.clamp == 0 {
        return Ok(false);
    }
    let lines = |rows| {
        text_at_width(&text.text, &measurer, font(rows), width, || Ok(None)).map(|m| m.height)
    };
    let shown = lines(rows)?.min(height);
    let all = lines(&TypographyRows { clamp: 0, ..*rows })?;
    Ok(all > shown.saturating_add(ROUNDING))
}

impl CoreLayoutDriver {
    pub(crate) fn text_is_cut(&self, id: SlotId) -> bool {
        let label = |kind| matches!(kind, LayoutKind::Text | LayoutKind::AbsentText);
        let meta = self.nodes.find(&slot_key(id));
        let Some(meta) = meta.filter(|meta| meta.participates && label(meta.kind)) else {
            return false;
        };
        let rows = meta.style.typography();
        let ellipsis = rows.overflow != 0 && meta.style.overflow[0] != 0;
        if rows.clamp == 0 && !(ellipsis && unwrapped(&rows)) {
            return false;
        }
        let Some(key) = meta.key else {
            return false;
        };
        let Some(room) = self.content_room(key) else {
            return false;
        };
        if self.is_tier2_text(meta.kind, &meta.style) {
            return self.shaped_text_is_cut(id, meta, &rows, room);
        }
        // Changing the words of a fixed box can leave its old leaf in the solver.
        if meta.leaf_stale {
            let leaf = self.make_leaf(id, meta.kind, &meta.style, &meta.text, meta.markdown);
            return leaf.cuts_text(room).unwrap_or(false);
        }
        self.job
            .tree()
            .measured_leaf(key)
            .is_some_and(|leaf| leaf.cuts_text(room).unwrap_or(false))
    }

    fn shaped_text_is_cut(
        &self,
        id: SlotId,
        meta: &NodeMeta,
        rows: &TypographyRows,
        room: [LayoutUnit; 2],
    ) -> bool {
        let Some(&lines) = self
            .inline
            .as_ref()
            .and_then(|inline| inline.lines.get(&id))
        else {
            return false;
        };
        let [width, height] = room.map(LayoutUnit::raw);
        self.job.with_lines(lines, |lines| {
            if unwrapped(rows)
                && width > 0
                && lines.iter().any(|l| l.used.raw() > line_offer(width))
            {
                return true;
            }
            let Some(last) = lines.last().filter(|_| rows.clamp > 0) else {
                return false;
            };
            let used = last.origin.y - lines[0].origin.y + last.height;
            if used.raw() > height.saturating_add(ROUNDING) {
                return true;
            }
            crate::inline::clamped(lines, rows.clamp as usize, || {
                match self.text_runs.get(&id).filter(|runs| !runs.is_empty()) {
                    Some(runs) => runs.iter().map(|run| run.text.len()).sum(),
                    None => {
                        let transform = meta.style.text_transform();
                        exact_core::style_ir::apply_text_transform(&meta.text, transform).len()
                    }
                }
            })
        })
    }
}
