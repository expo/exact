//! Lists that leave out the items an answer spells wrong (LLP 1016.005).
use crate::{FieldsId, Plan, SourcesRow};
#[cfg(exact_skipped_lists)]
use crate::{PlanError, SkippedListsRow, TypeKind, TypesId};

impl Plan {
    /// Whether an answer can leave items out.
    #[inline]
    pub fn has_skipped_lists(&self) -> bool {
        #[cfg(exact_skipped_lists)]
        return !self.skipped_lists.is_empty();
        #[cfg(not(exact_skipped_lists))]
        false
    }

    /// Whether the list of this field leaves items out.
    #[inline]
    pub fn skips_field(&self, field: FieldsId) -> bool {
        #[cfg(exact_skipped_lists)]
        return self.skipped_lists.iter().any(|r| r.field == Some(field));
        #[cfg(not(exact_skipped_lists))]
        {
            let _ = field;
            false
        }
    }

    /// Whether the answer of this source is such a list.
    #[inline]
    pub fn skips_answer(&self, source: &SourcesRow) -> bool {
        #[cfg(exact_skipped_lists)]
        return (self.skipped_lists.iter())
            .filter_map(|row| row.source)
            .any(|id| self.source(id).name == source.name);
        #[cfg(not(exact_skipped_lists))]
        {
            let _ = source;
            false
        }
    }

    #[cfg(exact_skipped_lists)]
    fn is_list(&self, ty: TypesId) -> bool {
        let row = self.type_(ty);
        let row = match (row.kind, row.elem) {
            (TypeKind::Option, Some(inner)) => self.type_(inner),
            _ => row,
        };
        row.kind == TypeKind::List && row.elem.is_some()
    }

    #[cfg(exact_skipped_lists)]
    pub(crate) fn validate_skipped_lists(&self) -> Result<(), PlanError> {
        let mut previous = None;
        for (i, row) in self.skipped_lists.iter().enumerate() {
            let (order, ty) = match *row {
                SkippedListsRow {
                    field: Some(id),
                    source: None,
                } => ((0, id.0), self.field(id).ty),
                SkippedListsRow {
                    field: None,
                    source: Some(id),
                } => ((1, id.0), self.source(id).ty),
                _ => ((0, 0), TypesId(u32::MAX)),
            };
            if previous >= Some(order) || ty.0 == u32::MAX || !self.is_list(ty) {
                return Err(PlanError::BadReference {
                    table: "skipped_lists",
                    row: i as u32,
                    field: "field",
                });
            }
            previous = Some(order);
        }
        Ok(())
    }
}
