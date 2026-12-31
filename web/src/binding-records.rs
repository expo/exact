//! Retained subtrees compare only the record fields they observe.
use super::{Plan, Scope, Version};
use exact_plan::TypesId;
use std::collections::BTreeSet;

pub(super) struct Fields(Option<BTreeSet<u64>>);

impl Fields {
    pub(super) fn new(field: Option<u64>) -> Self {
        Self(field.map(|key| BTreeSet::from([key])))
    }

    // A whole read overrides any projection. A wide or complete projection
    // costs more to print than the record itself.
    pub(super) fn read(&mut self, plan: &Plan, ty: TypesId, field: Option<u64>, multiple: bool) {
        if let (Some(fields), Some(key)) = (&mut self.0, field) {
            fields.insert(key);
            if fields.len() == 1
                || multiple
                    && fields.len() <= 3
                    && fields.len() < plan.type_(ty).fields.len as usize
            {
                return;
            }
        }
        self.0 = None;
    }

    pub(super) fn project(
        self,
        slot: String,
        scope: &Scope,
        kind: Version,
        derived: bool,
        values: &mut BTreeSet<String>,
    ) {
        if let Some(fields) = self.0 {
            if derived && fields.len() > 1 {
                // Call the checked derive once for the entire tuple.
                let reads = crate::resource::comma(fields.iter().map(|key| format!("v[{key}]")));
                values.insert(format!("(v=>[{reads}])({slot})"));
                return;
            }
            let narrow = fields.iter().map(|key| format!("{slot}?.[{key}]"));
            // Keep the covered inputs a suffix of the visible ones. A text
            // leaf can share its parent's cache if the projections match.
            let project = match kind {
                Version::Membership(view) => !view.contains(&slot),
                Version::Text | Version::Visit { text: true } => scope
                    .enclosing_kept
                    .as_deref()
                    .is_some_and(|parent| narrow.clone().all(|field| parent.contains(&field))),
                Version::Resource => {
                    // A visit can read another field of the same derived record.
                    values.insert(slot.clone());
                    true
                }
                Version::Full | Version::Visit { text: false } => true,
            };
            if project {
                values.extend(narrow);
                return;
            }
        }
        values.insert(slot);
    }
}
