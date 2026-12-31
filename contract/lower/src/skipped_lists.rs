//! The lists marked `skip invalid` (LLP 1016.005 D5).
use crate::Lowerer;
use exact_plan::{SourcesId, TypesId};

impl Lowerer<'_> {
    pub(crate) fn mark_skipped_fields(&mut self, record: &str, id: TypesId) {
        let vnext = self.file.names.vnext();
        let Some(marked) = vnext.map(|v| &v.skipped_fields).filter(|m| !m.is_empty()) else {
            return;
        };
        for field in self.b.plan().type_(id).fields.iter() {
            let plan = self.b.plan();
            let key = (
                record.to_owned(),
                plan.str(plan.field(field).name).to_owned(),
            );
            if marked.contains_key(&key) {
                self.b.skip_invalid(Some(field), None);
            }
        }
    }

    pub(crate) fn mark_skipped_answer(&mut self, name: &str, id: SourcesId) {
        let mut sources = self.file.sources.iter();
        if sources.any(|decl| decl.name == name && decl.skips.is_some()) {
            self.b.skip_invalid(None, Some(id));
        }
    }
}
