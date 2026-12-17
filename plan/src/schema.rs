use crate::{pool::Strings, FieldsRow, Plan, PlanError, TypesRow};
use alloc::{vec, vec::Vec};

/// The strings and checked type graph of a plan, in wire order.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeSchema {
    /// Interned strings indexed by string id.
    pub strings: Strings,
    /// Types indexed by type id.
    pub types: Vec<TypesRow>,
    /// Record fields indexed by field id.
    pub fields: Vec<FieldsRow>,
}

impl Plan {
    /// No type reaches itself through an element or a field.
    pub(crate) fn validate_acyclic_types(&self) -> Result<(), PlanError> {
        // 0 unvisited, 1 on the path, 2 done; an explicit stack of (type, next edge).
        let mut state = vec![0u8; self.types.len()];
        let mut stack = Vec::new();
        for start in 0..self.types.len() {
            if state[start] != 0 {
                continue;
            }
            stack.push((start, 0usize));
            state[start] = 1;
            while let Some((ty, edge)) = stack.last_mut() {
                let row = &self.types[*ty];
                let edges = row.elem.map_or(0, |_| 1) + row.fields.len as usize;
                if *edge == edges {
                    state[*ty] = 2;
                    stack.pop();
                    continue;
                }
                let next = match (row.elem, *edge) {
                    (Some(elem), 0) => elem.0 as usize,
                    (elem, e) => {
                        let field = row.fields.start as usize + e - usize::from(elem.is_some());
                        self.fields[field].ty.0 as usize
                    }
                };
                *edge += 1;
                match state[next] {
                    0 => {
                        state[next] = 1;
                        stack.push((next, 0));
                    }
                    1 => return Err(PlanError::TypeCycle { ty: next as u32 }),
                    _ => {}
                }
            }
        }
        Ok(())
    }
}
