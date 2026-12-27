//! The declarations whose look under a pointer follows a dial.
use crate::{sites::BindingKey, vocab::StyleId};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    vec::Vec,
};
use exact_plan::{ArmsId, BindingsId, NodesId, Plan};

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
            let inside = inside(p);
            let writes = |id: NodesId| {
                let mut bindings = p.node(id).bindings.iter().map(|id| p.binding(id));
                inks.iter().any(|(node, _)| *node == id)
                    || bindings.any(|b| b.is_style(StyleId::TextColor))
            };
            for (node, dials) in inks.iter().filter(|(_, dials)| !dials.is_empty()) {
                let mut seen = BTreeSet::from([*node]);
                let mut pending = Vec::from([*node]);
                while let Some(id) = pending.pop() {
                    reads.extend(dials.iter().map(|dial| (id.0, *dial)));
                    let inner = inside.get(&id).into_iter().flatten();
                    pending.extend(inner.filter(|id| !writes(**id) && seen.insert(**id)));
                }
            }
        }
        Self(reads)
    }

    pub(crate) fn follows(&self, declaration: u32, changed: &dyn Fn(u8) -> bool) -> bool {
        let mut dials = self.0.range((declaration, 0)..=(declaration, u8::MAX));
        dials.any(|(_, dial)| changed(*dial))
    }
}

/// The declarations directly inside each one, in any mount of them. A component's outermost box
/// is inside each element that uses it, and what fills a slot is inside the element around the slot.
fn inside(p: &Plan) -> BTreeMap<NodesId, Vec<NodesId>> {
    let mut outer = BTreeMap::<ArmsId, Vec<(Option<NodesId>, Option<ArmsId>)>>::new();
    for site in &p.component_uses {
        let body = p.component_def(site.def).arm;
        outer.entry(body).or_default().push((site.parent, site.arm));
    }
    for frame in &p.component_use_frames {
        let Some(fill) = frame.slot_arm else { continue };
        let def = p.component_use(frame.use_id).def;
        let slots = p.component_slots.iter().filter(|slot| slot.def == def);
        let slots = slots.map(|slot| (slot.parent, slot.arm));
        outer.entry(fill).or_default().extend(slots);
    }
    let mut inside = BTreeMap::<NodesId, Vec<NodesId>>::new();
    for id in (0..p.nodes.len() as u32).map(NodesId) {
        let node = p.node(id);
        let mut seen = BTreeSet::new();
        let mut pending = Vec::from([(node.parent, node.arm)]);
        while let Some((parent, arm)) = pending.pop() {
            if let Some(parent) = parent {
                inside.entry(parent).or_default().push(id);
            } else if let Some(arm) = arm.filter(|arm| seen.insert(*arm)) {
                match outer.get(&arm) {
                    Some(places) => pending.extend(places),
                    None => {
                        let region = p.region(p.arm(arm).region);
                        pending.push((region.parent, region.arm));
                    }
                }
            }
        }
    }
    inside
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
