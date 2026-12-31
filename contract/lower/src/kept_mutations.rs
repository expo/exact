use crate::{LowerError, Lowerer};
use contract_syntax::{Component, Expr};
use contract_types::Scope;
use exact_plan::{KeptMutationsRow, SourcesId};

impl Lowerer<'_> {
    pub(crate) fn kept_mutations(
        &mut self,
        root: &Component,
        scope: &Scope,
    ) -> Result<(), LowerError> {
        for (i, m) in root.mutations.iter().enumerate() {
            let Some(keep) = &m.keep else { continue };
            let name = contract_syntax::operation_slot(&m.name);
            let index = root
                .states
                .iter()
                .position(|s| s.name == name)
                .expect("operation slot");
            let owner = self.expr_code(
                keep.owner
                    .as_ref()
                    .unwrap_or(&Expr::Str(String::new(), keep.span)),
                scope,
                0,
            )?;
            let closes = m.closes.as_ref().map(|close| {
                SourcesId(
                    self.b
                        .plan()
                        .sources
                        .iter()
                        .position(|s| self.b.plan().str(s.name) == close.source)
                        .expect("closing source") as u32,
                )
            });
            self.b.kept_mutation(KeptMutationsRow {
                mutation: self.mutations[i],
                keep_ms: keep.ms,
                operation: self.slots[index],
                owner,
                closes,
                within_ms: m.closes.as_ref().map_or(0.0, |c| c.ms),
            });
        }
        Ok(())
    }
}
