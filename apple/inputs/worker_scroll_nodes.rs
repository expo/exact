//! The nodes that scroll, in order.
use super::*;

impl WorkerCore {
    pub(super) fn record_scroll_nodes_from(live: &mut Vec<u32>, rev: &Revision) -> bool {
        let mut changed = rev.header.whole != 0;
        let remove = |live: &mut Vec<u32>, id: u32| -> bool {
            if !live.is_empty() && id >= live[0] && id <= live[live.len() - 1] {
                if let Ok(pos) = live.binary_search(&id) {
                    live.remove(pos);
                    return true;
                }
            }
            false
        };
        if changed {
            live.clear();
        } else if !live.is_empty() {
            for rem in &rev.removals {
                if rem.table == exact_scene::Table::Node as u32 {
                    changed |= remove(live, rem.key as u32);
                }
            }
        }
        for n in &rev.nodes {
            if n.flags & exact_scene::flag::SCROLLS != 0 {
                if let Err(pos) = live.binary_search(&n.node) {
                    live.insert(pos, n.node);
                    changed = true;
                }
            } else {
                changed |= remove(live, n.node);
            }
        }
        if live.capacity() > 32 && live.len() * 4 <= live.capacity() {
            live.shrink_to(live.len().max(16));
        }
        changed
    }
}
