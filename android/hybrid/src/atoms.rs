//! Send the runs and the pills of each Markdown text to the canvas (LLP 1045.000).

use crate::delta::{push_str, MASK_ALL, MASK_PAINT};
use exact_scene::{MarkdownRuns, Revision, Table};
use std::collections::BTreeMap;

const ATOM_TAIL_MAGIC: u32 = u32::from_le_bytes(*b"ATOM");

impl crate::Session {
    pub(crate) fn encode_atom_tail(
        &mut self,
        buf: &mut Vec<u8>,
        whole: bool,
        rev: Option<&Revision>,
        node_entries: &[(u32, u8)],
        ignore_colour_scope: bool,
    ) {
        let snapshot = &self.snapshot;
        let schemes = &mut self.atom_schemes;
        let mut removals = Vec::new();
        if whole {
            schemes.clear();
        }
        for removal in rev.filter(|_| !whole).iter().flat_map(|r| &r.removals) {
            let id = removal.key as u32;
            if matches!(
                Table::of(removal.table),
                Some(Table::MarkdownRuns | Table::Node)
            ) && snapshot.row::<MarkdownRuns>(id).is_none()
                && schemes.remove(&id).is_some()
            {
                removals.push(id);
            }
        }

        let mut upserts = BTreeMap::new();
        let mut consider = |id, force: bool| {
            let Some((_, wire)) = snapshot.row::<MarkdownRuns>(id) else {
                return;
            };
            let dark =
                crate::material::effective_dark(snapshot, id, self.dark, ignore_colour_scope);
            if schemes.insert(id, dark) != Some(dark) || force {
                upserts.insert(id, (dark, wire));
            }
        };
        for row in rev.iter().flat_map(|r| &r.markdown_runs) {
            consider(row.node, true);
        }
        for &(id, mask) in node_entries {
            if mask & MASK_PAINT != 0 {
                consider(id, mask == MASK_ALL);
            }
        }
        if upserts.is_empty() && removals.is_empty() {
            return;
        }

        buf.extend_from_slice(&ATOM_TAIL_MAGIC.to_le_bytes());
        buf.extend_from_slice(&(removals.len() as u32).to_le_bytes());
        for id in removals {
            buf.extend_from_slice(&id.to_le_bytes());
        }
        buf.extend_from_slice(&(upserts.len() as u32).to_le_bytes());
        for (id, (dark, wire)) in upserts {
            buf.extend_from_slice(&id.to_le_bytes());
            buf.push(u8::from(dark));
            push_str(buf, &with_symbol_paths(wire));
        }
    }
}

/// Put each symbol's paths in the place of its name. An icon's kind follows the room's closing
/// quote, and a quote inside a JSON string is escaped, so nothing else reads `",2,"`.
fn with_symbol_paths(wire: &str) -> String {
    const SYMBOL: &str = "\",2,\"";
    let mut parts = wire.split(SYMBOL);
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (name, rest) = part.split_once('"').unwrap_or((part, ""));
        out.push_str(SYMBOL);
        out.push_str(&crate::symbols::encode_symbol(name).unwrap_or_default());
        out.push('"');
        out.push_str(rest);
    }
    out
}
