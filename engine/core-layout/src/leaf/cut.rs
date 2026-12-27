//! Whether a text shows all its words (`truncationchange`, LLP 1258.003 D4).
use super::{
    super::{slot_key, CoreLayoutDriver},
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

/// Whether each line runs on past its box: `nowrap` and `pre`.
fn unwrapped(rows: &TypographyRows) -> bool {
    matches!(rows.whitespace, 2 | 4)
}

pub(super) fn cuts(leaf: &TypographicLeaf, room: [LayoutUnit; 2]) -> Result<bool, LeafFailure> {
    let Some(rows) = leaf.typography.as_ref() else {
        return Ok(false);
    };
    if rows.clamp == 0 && (rows.overflow == 0 || !unwrapped(rows)) {
        return Ok(false);
    }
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
        if self.is_tier2_text(meta.kind, &meta.style) {
            return self.shaped_text_is_cut(id, meta);
        }
        self.settled_leaf(meta)
            .and_then(|(leaf, room)| leaf.cuts_text(room).ok())
            .unwrap_or(false)
    }
}
