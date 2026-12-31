use crate::{code_pool::CodeReader, Plan, PlanError, TypeKind};

impl Plan {
    pub(crate) fn validate_kept_mutations(
        &self,
        code: &mut CodeReader<'_>,
    ) -> Result<(), PlanError> {
        if self.kept_mutations.is_empty() {
            return Ok(());
        }
        for (i, row) in self.kept_mutations.iter().enumerate() {
            let bad = |field| PlanError::BadReference {
                table: "kept_mutations",
                row: i as u32,
                field,
            };
            let mutation = &self.mutations[row.mutation.0 as usize];
            if mutation.mode == crate::MutationMode::Parallel
                || self.slot(mutation.slot).owner.is_some()
                || (i > 0 && self.kept_mutations[i - 1].mutation.0 >= row.mutation.0)
                || self.has_send_keys() && self.send_key_type(row.mutation).is_some()
            {
                return Err(bad("mutation"));
            }
            let duration = |ms: f64| {
                ms.is_finite()
                    && ms > 0.0
                    && ms == (ms as u64) as f64
                    && ms <= 9_007_199_254_740_991.0
            };
            if !duration(row.keep_ms) || row.keep_ms > 30.0 * 86_400_000.0 {
                return Err(bad("keep_ms"));
            }
            let slot = self.slot(row.operation);
            let ty = self.type_(slot.ty);
            let record = ty.elem.map(|id| self.type_(id));
            if slot.owner.is_some()
                || slot.persist
                || self.str(slot.name) != alloc::format!("@operation:{}", self.str(mutation.name))
                || ty.kind != TypeKind::Option
                || !record.is_some_and(|t| {
                    t.kind == TypeKind::Record
                        && self.str(t.name) == "@Operation"
                        && t.fields.len == 4
                        && t.fields
                            .iter()
                            .zip([
                                ("id", TypeKind::String),
                                ("since", TypeKind::Number),
                                ("attempts", TypeKind::Number),
                                ("state", TypeKind::String),
                            ])
                            .all(|(f, (name, kind))| {
                                let f = self.field(f);
                                self.str(f.name) == name && self.type_(f.ty).kind == kind
                            })
                })
            {
                return Err(bad("operation"));
            }
            if row.owner.len == 0 {
                return Err(bad("owner"));
            }
            if let Some(source) = row.closes {
                let s = &self.sources[source.0 as usize];
                let ty = self.type_(s.ty);
                let fetch = self.fetches.iter().find(|f| f.source == source);
                if !s.params.is_empty()
                    || ty.kind != TypeKind::Option
                    || ty.elem != Some(mutation.ty)
                    || !self.source_uses_operation(source)
                    || !fetch.is_some_and(|f| {
                        !matches!(self.str(f.method), "GET" | "HEAD" | "OPTIONS" | "socket")
                            && !self.str(f.method).is_empty()
                            && (self.str(f.body) != "graphql"
                                || crate::launch_set::is_mutation_graphql_document(
                                    self.str(f.document),
                                ))
                    })
                {
                    return Err(bad("closes"));
                }
                if !duration(row.within_ms) || row.within_ms <= row.keep_ms {
                    return Err(bad("within_ms"));
                }
            } else if row.within_ms != 0.0 {
                return Err(bad("within_ms"));
            }
        }
        let bad = |field| PlanError::BadReference {
            table: "kept_mutations",
            row: 0,
            field,
        };
        let claimed: alloc::collections::BTreeSet<_> =
            self.kept_mutations.iter().map(|r| r.operation).collect();
        if self.slots.iter().enumerate().any(|(i, slot)| {
            self.str(slot.name).starts_with("@operation:")
                && !claimed.contains(&crate::SlotsId(i as u32))
        }) {
            return Err(bad("operation"));
        }
        let mut markers = alloc::collections::BTreeMap::new();
        for fetch in &self.fetches {
            markers
                .entry(self.str(self.sources[fetch.source.0 as usize].name))
                .or_insert(self.fetch_uses_operation(fetch));
        }
        if self
            .resources
            .iter()
            .any(|r| markers.get(self.str(r.source)) == Some(&true))
        {
            return Err(bad("source"));
        }
        let mut checked = alloc::collections::BTreeSet::new();
        let mut result = Ok(());
        self.each_code(&mut |body| {
            if result.is_err() || !checked.insert((body.offset, body.len)) {
                return;
            }
            let Some(bytes) = code.get(body) else {
                result = Err(bad("source"));
                return;
            };
            for step in crate::bytecode::instructions(bytes.as_slice()).flatten() {
                if step.op != crate::Opcode::Send {
                    continue;
                }
                let kept = self
                    .kept_mutations
                    .binary_search_by_key(&crate::MutationsId(step.args[0] as u32), |r| r.mutation)
                    .is_ok();
                let marker = markers
                    .get(self.str(crate::StrId(step.args[1] as u32)))
                    .copied()
                    .unwrap_or(false);
                if kept != marker {
                    result = Err(bad("source"));
                    break;
                }
            }
        });
        result?;
        Ok(())
    }
}
