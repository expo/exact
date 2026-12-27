//! The declarations whose look under a pointer follows a dial.
use crate::{sites::BindingKey, vocab::StyleId};
use alloc::{collections::BTreeSet, vec::Vec};
use exact_plan::{BindingsId, NodesId, Plan};

/// Each declaration with a dial that its look can read.
#[derive(Default)]
pub(crate) struct Hovers(BTreeSet<(u32, u8)>);

impl Hovers {
    pub(crate) fn of(p: &Plan) -> Self {
        let mut reads = BTreeSet::new();
        // The nodes with a text colour under a pointer, and the dials of each.
        let mut inks = Vec::new();
        for look in p.looks.iter().filter(|look| look.held() == 1) {
            for id in look.bindings.iter() {
                let dials = dials(p, id);
                if p.binding(id).is_style(StyleId::TextColor) {
                    inks.push((look.node, dials));
                } else {
                    reads.extend(dials.into_iter().map(|dial| (look.node.0, dial)));
                }
            }
        }
        if inks.iter().any(|(_, dials)| !dials.is_empty()) {
            let above = p.node_above();
            for id in (0..p.nodes.len() as u32).map(NodesId) {
                let boxes = core::iter::successors(Some(id), |id| above(*id));
                let found = ink(p, &inks, boxes);
                reads.extend(found.into_iter().map(|dial| (id.0, dial)));
            }
        }
        Self(reads)
    }

    pub(crate) fn follows(&self, declaration: u32, changed: &dyn Fn(u8) -> bool) -> bool {
        let mut dials = self.0.range((declaration, 0)..=(declaration, u8::MAX));
        dials.any(|(_, dial)| changed(*dial))
    }
}

/// The dials of the text colour that the innermost of `boxes` takes under a pointer. Around a
/// component's outermost box can be any element that uses it.
fn ink(p: &Plan, inks: &[(NodesId, Vec<u8>)], boxes: impl Iterator<Item = NodesId>) -> Vec<u8> {
    for id in boxes {
        let mut own = inks.iter().filter(|(node, _)| *node == id).peekable();
        if own.peek().is_some() {
            return own.flat_map(|(_, dials)| dials).copied().collect();
        }
        let mut bindings = p.node(id).bindings.iter().map(|id| p.binding(id));
        if bindings.any(|b| b.is_style(StyleId::TextColor)) {
            return Vec::new();
        }
    }
    if p.component_uses.is_empty() {
        return Vec::new();
    }
    inks.iter().flat_map(|(_, dials)| dials).copied().collect()
}

/// The dials that the tokens of a literal follow, in any mode.
fn dials(p: &Plan, id: BindingsId) -> Vec<u8> {
    let mut dials = Vec::new();
    let value = crate::literal_value(p, &p.binding(id));
    let Some(text) = value.as_ref().and_then(|value| value.as_str()) else {
        return dials;
    };
    let named = |row: &&exact_plan::ThemeRow| row.kind == 0 && text.contains(p.str(row.name));
    for row in p.theme.iter().filter(named) {
        for slice in crate::modes::slices(p, row) {
            exact_color::dial::replaced(slice, |_, _, name| {
                let dial = p.dials.iter().position(|dial| p.str(dial.name) == name);
                dials.extend(dial.and_then(|dial| u8::try_from(dial).ok()));
                None
            });
        }
    }
    dials
}
