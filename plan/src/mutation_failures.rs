use super::*;

impl Plan {
    /// Repeated declarations reserve the next two local slots for their status.
    pub fn mutation_status(&self, index: usize) -> Option<[SlotsId; 2]> {
        let id = self.mutations[index].slot.0;
        let pending = self.slots.get(id as usize + 1)?;
        self.str(pending.name)
            .starts_with("@pending:")
            .then_some([SlotsId(id + 1), SlotsId(id + 2)])
    }

    /// Check the local status slots before admitting a repeated owner. Reject
    /// cycles in decoded arm chains before following them at run time.
    pub(crate) fn valid_mutation_owner(&self, index: usize, mut owner: Option<ArmsId>) -> bool {
        let status = self.mutation_status(index);
        if let Some([p, f]) = status {
            let Some(failure) = self.slots.get(f.0 as usize) else {
                return false;
            };
            let name = self.str(self.mutations[index].name);
            if self.str(self.slot(p).name).strip_prefix("@pending:") != Some(name)
                || self.str(failure.name).strip_prefix("@failure:") != Some(name)
                || owner.is_none()
                || self.slot(p).owner != owner
                || failure.owner != owner
                || self.type_(self.slot(p).ty).kind != TypeKind::Bool
                || self.type_(failure.ty).kind != TypeKind::Option
                || !self
                    .type_(failure.ty)
                    .elem
                    .is_some_and(|ty| self.is_failure_record(ty))
            {
                return false;
            }
        }
        for _ in 0..=MAX_SITE_DEPTH {
            let Some(id) = owner else { break };
            let parent = self.arm(id).region;
            let region = self.region(parent);
            if (region.kind == RegionKind::Each && status.is_none())
                || self.is_component_region(parent)
            {
                return false;
            }
            owner = region.arm;
        }
        owner.is_none()
    }

    /// Text fields in the value published by resource and mutation failures.
    pub const FAILURE_FIELDS: [&str; 3] = ["code", "message", "reason"];

    /// Whether the declared type matches every field of the built-in failure record.
    pub fn is_failure_record(&self, id: TypesId) -> bool {
        let failure = self.type_(id);
        self.failure_shape(failure, true) && self.str(failure.name) == "Failure"
    }

    fn failure_shape(&self, ty: &TypesRow, require_plain_text: bool) -> bool {
        ty.kind == TypeKind::Record
            && ty.fields.len as usize == Self::FAILURE_FIELDS.len()
            && ty
                .fields
                .iter()
                .zip(Self::FAILURE_FIELDS)
                .all(|(id, name)| {
                    let field = self.field(id);
                    let ty = self.type_(field.ty);
                    self.str(field.name) == name
                        && ty.kind == TypeKind::String
                        && (!require_plain_text || ty.fields.is_empty())
                })
    }

    /// The private action for an accepted failure (LLP 1172.013 E11).
    pub fn failure_action(&self, index: usize) -> Option<ActionsId> {
        self.mutation_failures
            .binary_search_by_key(&index, |row| row.mutation.0 as usize)
            .ok()
            .map(|i| self.mutation_failures[i].action)
    }

    pub(crate) fn validate_mutation_failures(&self) -> Result<(), PlanError> {
        let mut previous = None;
        for (i, row) in self.mutation_failures.iter().enumerate() {
            let bad = |field| PlanError::BadReference {
                table: "mutation_failures",
                row: i as u32,
                field,
            };
            if previous.is_some_and(|id| id >= row.mutation.0) {
                return Err(bad("mutation"));
            }
            previous = Some(row.mutation.0);
            let params = self.action(row.action).params;
            if params.len != 1 {
                return Err(bad("action"));
            }
            let ty = self.type_(self.param(ParamsId(params.start)).ty);
            if !self.failure_shape(ty, false) {
                return Err(bad("action"));
            }
        }
        Ok(())
    }
}
