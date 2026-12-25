//! Compact optional navigation `entries` tail block for Android hybrid `delta_buf`,
//! per-column occlusion helpers, and selected-tab root-aware Predictive Back logic
//! (`LLP 1212.003` D3).
//!
//! Emits **0 bytes** when `entries` is empty so unrouted apps pay nothing (`P9`).

use exact_route::{ColumnRect, PLACEHOLDER_VISIT_BIT};

/// Little-endian magic tag `"ENTR"` identifying the optional navigation entries tail block.
pub const ENTRIES_TAIL_MAGIC: u32 = 0x454E_5452;
/// Little-endian magic tag `"ZSRC"` identifying the optional navigationSource node table.
pub const ZOOM_SOURCES_TAIL_MAGIC: u32 = 0x5A53_5243;

/// One serialized navigation entry row in Android `delta_buf`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntryDeltaRow {
    pub visit: u64,
    pub node_id: u32,
    pub outlet: u32,
    pub col_x: f32,
    pub col_w: f32,
    pub order: u32,
    pub modal_group: u32,
    pub column: u8,
    pub presentation: u8,
    pub selected: bool,
    pub back_guarded: bool,
    pub is_back_top: bool,
    pub is_back_incoming: bool,
    pub source_node: u32,
}

impl EntryDeltaRow {
    /// True when this row represents an active native `empty=` split placeholder sentinel.
    #[inline]
    pub const fn is_placeholder(self) -> bool {
        self.visit & PLACEHOLDER_VISIT_BIT != 0
    }
}

/// Extract navigation entries from a settled `Snapshot` together with outlet-local split
/// column rectangles and the engine-authoritative `back_top_visit` (`LLP 1212.003` D1, D3).
pub fn extract_entries_with(
    snapshot: &exact_scene::Snapshot,
    col_rects: &[ColumnRect],
    selected_orders: Option<core::ops::Range<u32>>,
    back_top_visit: Option<u64>,
) -> Vec<EntryDeltaRow> {
    let raw = snapshot.entries();
    if raw.is_empty() {
        return Vec::new();
    }
    #[cfg(exact_native)]
    let tabbed = raw.iter().any(|(e, _)| e.stack().is_some());
    let multi_col = col_rects.len() > 1;
    let mut out = Vec::with_capacity(raw.len());
    for (entry, _) in raw {
        #[cfg(exact_native)]
        let selected = {
            let _ = &selected_orders;
            !tabbed || entry.stack().is_some()
        };
        #[cfg(not(exact_native))]
        let selected = selected_orders.as_ref().map_or(entry.node != 0, |range| {
            range.contains(&entry.stack_order())
        });
        let col = u8::try_from(entry.column).unwrap_or(0);
        let (col_x, col_w) = if multi_col && entry.modal_group == 0 {
            col_rects
                .iter()
                .find(|r| r.column == col && r.visible)
                .map_or((0.0, 0.0), |r| (r.x_px as f32, r.width_px as f32))
        } else {
            (0.0, 0.0)
        };
        out.push(EntryDeltaRow {
            visit: entry.visit,
            node_id: entry.node,
            outlet: entry.outlet,
            col_x,
            col_w,
            order: entry.stack_order(),
            modal_group: entry.modal_group,
            column: col,
            presentation: u8::try_from(entry.presentation).unwrap_or(0),
            selected,
            back_guarded: entry.back_guarded(),
            is_back_top: back_top_visit == Some(entry.visit),
            is_back_incoming: false,
            #[cfg(exact_native)]
            source_node: entry.source_node,
            #[cfg(not(exact_native))]
            source_node: 0,
        });
    }
    out
}

fn covered_roots(
    rows: &[EntryDeltaRow],
    popped: &[u64],
    tabbed: bool,
) -> std::collections::BTreeSet<u32> {
    let active = rows
        .iter()
        .filter(|r| !r.is_placeholder() && !popped.contains(&r.visit));
    exact_scene::Snapshot::covered_entry_roots(active.map(|r| {
        #[allow(unused_mut)]
        let mut entry = exact_scene::Entry::new(
            r.visit,
            r.node_id,
            r.outlet,
            r.order,
            u32::from(r.presentation),
            1,
            r.modal_group,
            u32::from(r.column),
        );
        #[cfg(exact_native)]
        {
            entry.presented_stack = u32::from(tabbed && r.selected);
        }
        let _ = tabbed;
        entry
    }))
}

/// Mark entries transitioning from covered to uncovered in `exact_scene::Snapshot` (`EntryIndex`)
/// when `popped` visits are removed by `CoreEngine::back`, applying hidden split exclusion and
/// active guard refusal (`LLP 1212.003` D3, `P11`/`P12`).
pub fn mark_back_incoming(
    rows: &mut [EntryDeltaRow],
    popped: &[u64],
    col_rects: &[ColumnRect],
    tabbed: bool,
) {
    for r in rows.iter_mut() {
        r.is_back_incoming = false;
    }
    if rows.is_empty() || popped.is_empty() {
        return;
    }
    let mut tops = rows.iter().filter(|r| r.is_back_top);
    let Some(top) = tops.next().filter(|r| {
        r.selected && !r.is_placeholder() && !r.back_guarded && popped.contains(&r.visit)
    }) else {
        return;
    };
    if tops.next().is_some() {
        return;
    }
    let top_node = top.node_id;
    let before = covered_roots(rows, &[], tabbed);
    let after = covered_roots(rows, popped, tabbed);
    let mut hidden_cols = 0u8;
    for rect in col_rects {
        if !rect.visible && rect.column < 8 {
            hidden_cols |= 1u8 << rect.column;
        }
    }
    let mut split_outlets = Vec::<u32>::new();
    for r in rows.iter() {
        if r.selected
            && !r.is_placeholder()
            && !popped.contains(&r.visit)
            && r.modal_group == 0
            && r.col_w > 0.0
            && !split_outlets.contains(&r.outlet)
        {
            split_outlets.push(r.outlet);
        }
    }
    for r in rows.iter_mut() {
        let col_hidden = r.modal_group == 0
            && ((r.column < 8 && (hidden_cols & (1u8 << r.column)) != 0)
                || (split_outlets.contains(&r.outlet) && r.col_w <= 0.0));
        if r.selected
            && r.node_id != 0
            && r.node_id != top_node
            && !r.is_placeholder()
            && !popped.contains(&r.visit)
            && before.contains(&r.node_id)
            && !after.contains(&r.node_id)
            && !col_hidden
        {
            r.is_back_incoming = true;
        }
    }
}

/// Append the optional compact `entries` block to `delta_buf`. Writes **0 bytes** when
/// `entries` is empty (`P9`).
pub fn encode_entries_tail(buf: &mut Vec<u8>, entries: &[EntryDeltaRow]) {
    if entries.is_empty() {
        return;
    }
    buf.extend_from_slice(&ENTRIES_TAIL_MAGIC.to_le_bytes());
    buf.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for row in entries {
        let flags = u8::from(row.selected)
            | (u8::from(row.back_guarded) << 1)
            | (u8::from(row.is_placeholder()) << 2)
            | (u8::from(row.is_back_top) << 3)
            | (u8::from(row.is_back_incoming) << 4);
        buf.extend_from_slice(&row.visit.to_le_bytes());
        buf.extend_from_slice(&row.node_id.to_le_bytes());
        buf.extend_from_slice(&row.outlet.to_le_bytes());
        buf.extend_from_slice(&row.col_x.to_le_bytes());
        buf.extend_from_slice(&row.col_w.to_le_bytes());
        buf.extend_from_slice(&row.order.to_le_bytes());
        buf.extend_from_slice(&row.modal_group.to_le_bytes());
        buf.push(row.column);
        buf.push(row.presentation);
        buf.push(flags);
        buf.push(0);
    }
    let zoom_count = entries.iter().filter(|r| r.source_node != 0).count();
    if zoom_count > 0 {
        buf.extend_from_slice(&ZOOM_SOURCES_TAIL_MAGIC.to_le_bytes());
        buf.extend_from_slice(&(zoom_count as u32).to_le_bytes());
        for row in entries.iter().filter(|r| r.source_node != 0) {
            buf.extend_from_slice(&row.visit.to_le_bytes());
            buf.extend_from_slice(&row.source_node.to_le_bytes());
        }
    }
}

/// Decode a previously encoded `entries` tail slice (mirroring `Scene.kt`'s decoder).
pub fn decode_entries_tail(bytes: &[u8]) -> Option<Vec<EntryDeltaRow>> {
    let mut reader = crate::wire::tagged(bytes, ENTRIES_TAIL_MAGIC)?;
    let mut rows = crate::wire::rows(&mut reader, 36, 256, |row| {
        let visit = row.u64().ok()?;
        let node_id = row.u32().ok()?;
        let outlet = row.u32().ok()?;
        let col_x = f32::from_bits(row.u32().ok()?);
        let col_w = f32::from_bits(row.u32().ok()?);
        let order = row.u32().ok()?;
        let modal_group = row.u32().ok()?;
        let column = row.u8().ok()?;
        let presentation = row.u8().ok()?;
        let flags = row.u8().ok()?;
        row.u8().ok()?; // Reserved.
        if (flags & 4 != 0) != (visit & PLACEHOLDER_VISIT_BIT != 0) {
            return None;
        }
        Some(EntryDeltaRow {
            visit,
            node_id,
            outlet,
            col_x,
            col_w,
            order,
            modal_group,
            column,
            presentation,
            selected: flags & 1 != 0,
            back_guarded: flags & 2 != 0,
            is_back_top: flags & 8 != 0,
            is_back_incoming: flags & 16 != 0,
            source_node: 0,
        })
    })?;
    let after_entries = 8 + rows.len() * 36;
    if bytes.len() >= after_entries + 4
        && u32::from_le_bytes(bytes[after_entries..after_entries + 4].try_into().ok()?)
            == ZOOM_SOURCES_TAIL_MAGIC
    {
        let mut zreader = crate::wire::tagged(&bytes[after_entries..], ZOOM_SOURCES_TAIL_MAGIC)?;
        let sources = crate::wire::rows(&mut zreader, 12, 256, |row| {
            Some((row.u64().ok()?, row.u32().ok()?))
        })?;
        for (visit, source_node) in sources {
            if let Some(entry) = rows.iter_mut().find(|r| r.visit == visit) {
                entry.source_node = source_node;
            }
        }
    }
    Some(rows)
}

/// Engine-authoritative API 33+ `OnBackInvokedCallback` enable predicate (`LLP 1212.003` D3, `P12`).
///
/// Returns `true` iff `entries` has a unique `is_back_top` row that is selected and not a split
/// placeholder (`SceneState.backTopVisit()` additionally excludes mounted `FLAG_DIALOG_ROOT` nodes).
pub fn predictive_back_enabled(entries: &[EntryDeltaRow]) -> bool {
    let mut tops = entries.iter().filter(|r| r.is_back_top);
    tops.next()
        .is_some_and(|r| r.selected && !r.is_placeholder())
        && tops.next().is_none()
}

/// True when two sibling entry subtrees belong to the same outlet but distinct split columns
/// so a later sibling in column 1 never falsely occludes a native `EditText` in column 0
/// (`LLP 1212.003` D3).
pub fn columns_disjoint_for_occlusion(
    a: Option<&EntryDeltaRow>,
    b: Option<&EntryDeltaRow>,
) -> bool {
    match (a, b) {
        (Some(ea), Some(eb)) => {
            ea.modal_group == 0
                && eb.modal_group == 0
                && ea.outlet != 0
                && ea.outlet == eb.outlet
                && ea.column != eb.column
        }
        _ => false,
    }
}

#[cfg(test)]
mod zoom_source_tests {
    use super::*;

    #[test]
    fn entries_tail_round_trips_zoom_source_nodes() {
        let rows = vec![
            EntryDeltaRow {
                visit: 1,
                node_id: 10,
                outlet: 1,
                col_x: 0.0,
                col_w: 400.0,
                order: 0,
                modal_group: 0,
                column: 0,
                presentation: 0,
                selected: true,
                back_guarded: false,
                is_back_top: false,
                is_back_incoming: false,
                source_node: 0,
            },
            EntryDeltaRow {
                visit: 2,
                node_id: 20,
                outlet: 1,
                col_x: 0.0,
                col_w: 400.0,
                order: 1,
                modal_group: 0,
                column: 0,
                presentation: 0,
                selected: true,
                back_guarded: false,
                is_back_top: true,
                is_back_incoming: false,
                source_node: 42,
            },
        ];
        let mut buf = Vec::new();
        encode_entries_tail(&mut buf, &rows);
        let decoded = decode_entries_tail(&buf).expect("decode entries + ZSRC tail");
        assert_eq!(decoded, rows);
    }
}
