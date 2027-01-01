//! The elements that `aria-details`, `aria-actions` and `aria-activedescendant` name, for a presenter
//! without native side tables (LLP 1114.008, LLP 1166.001).
use super::*;
use exact_core_plan::native_tables::invocation_scope;

/// An element that keeps the focus while it says which other is active.
pub struct ActiveDescendant {
    pub owner: u32,
    pub active: Option<u32>,
    /// What its `aria-controls` names, such as the list of the options.
    pub controls: Vec<u32>,
}

impl TerminalCompanion {
    /// Those of `nodes` that have `aria-activedescendant`. An id means the mounted element
    /// nearest to the one that names it, which can be in a row.
    pub fn active_descendants(
        &self,
        scene: &exact_scene::Snapshot,
        nodes: impl Iterator<Item = u32>,
    ) -> Vec<ActiveDescendant> {
        let ids = |text: &Option<String>| -> Vec<String> {
            let ids = text.as_deref().unwrap_or_default();
            ids.split_ascii_whitespace().map(String::from).collect()
        };
        let read = |node| {
            let meta = self.node(node)?;
            meta.active_descendant.as_ref()?;
            Some((node, ids(&meta.active_descendant), ids(&meta.controls)))
        };
        let owners: Vec<_> = nodes.filter_map(read).collect();
        let wanted = |id: &str| {
            let mut all = owners
                .iter()
                .flat_map(|(_, active, lists)| active.iter().chain(lists));
            all.any(|one| one == id)
        };
        let named = self.nearest(scene, wanted);
        let read = |(owner, active, lists): &(u32, Vec<String>, Vec<String>)| {
            let find = |id: &String| named.find(scene, *owner, id);
            ActiveDescendant {
                owner: *owner,
                active: active.first().and_then(find),
                controls: lists.iter().filter_map(find).collect(),
            }
        };
        owners.iter().map(read).collect()
    }

    /// Those of the mounted `nodes` that have details, with their mounted lists in the authored
    /// order. A row whose own list is not mounted offers no other row's.
    pub fn details(
        &self,
        engine: &CoreEngine,
        nodes: impl Iterator<Item = u32>,
    ) -> Vec<(u32, Vec<u32>)> {
        self.named_by(engine, nodes, PropId::AccessibilityDetails)
    }

    /// As [`Self::details`], with the mounted buttons that each element offers.
    pub fn access_actions<
        const DATA: bool,
        const EDITS: bool,
        const ROUTES: bool,
        const SELECT: u32,
    >(
        &self,
        engine: &CoreEngine<DATA, EDITS, ROUTES, SELECT>,
        nodes: impl Iterator<Item = u32>,
    ) -> Vec<(u32, Vec<u32>)> {
        self.named_by(engine, nodes, PropId::AccessibilityActions)
    }

    /// Whether an element has `aria-actions`, also while none of the buttons is mounted.
    pub fn names_actions<
        const DATA: bool,
        const EDITS: bool,
        const ROUTES: bool,
        const SELECT: u32,
    >(
        &self,
        engine: &CoreEngine<DATA, EDITS, ROUTES, SELECT>,
        node: u32,
    ) -> bool {
        let written = || {
            let reader = engine.session.as_ref()?.reader();
            let record = reader.get(engine.view.numbers.resolve(&reader, node)?)?;
            carried_str(&record, PropId::AccessibilityActions).map(|_| ())
        };
        written().is_some()
    }

    fn named_by<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>(
        &self,
        engine: &CoreEngine<DATA, EDITS, ROUTES, SELECT>,
        nodes: impl Iterator<Item = u32>,
        prop: PropId,
    ) -> Vec<(u32, Vec<u32>)> {
        let Some(session) = engine.session.as_ref() else {
            return Vec::new();
        };
        let reader = session.reader();
        let slot = |node| engine.view.numbers.resolve(&reader, node);
        let scope = |slot| invocation_scope(session.core(), slot);
        let owners: Vec<_> = nodes
            .filter_map(|node| {
                let slot = slot(node)?;
                let ids = carried_str(&reader.get(slot)?, prop)?;
                Some((node, scope(slot), ids))
            })
            .collect();
        let mut named = std::collections::HashMap::<_, Vec<_>>::new();
        for (&node, meta) in self.nodes.iter().filter(|_| !owners.is_empty()) {
            if let Some((id, slot)) = meta.id.as_deref().zip(slot(node)) {
                named.entry(id).or_default().push((scope(slot), node));
            }
        }
        let targets = |row: &[&str], ids: &str| -> Vec<u32> {
            ids.split_ascii_whitespace()
                .filter_map(|id| {
                    let around = named.get(id)?.iter().filter(|(at, _)| row.starts_with(at));
                    Some(around.max_by_key(|(at, _)| at.len())?.1)
                })
                .collect()
        };
        (owners.iter())
            .map(|(node, row, ids)| (*node, targets(row, ids)))
            .filter(|(_, targets)| !targets.is_empty())
            .collect()
    }
}
