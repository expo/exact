//! The derives that an app reads at the start, as the engine reads them. A settled derive has a
//! value from the start. The body of an unsettled one runs only where something reads it, so a
//! guard in front of every read keeps it from running.
use super::{BakeEval, BakeRunError};
use exact_plan::{Code, Plan, TimersId, Value};

impl BakeEval {
    /// Refuses a settled root derive that fails.
    pub(super) fn check_settled(&self, plan: &Plan) -> Result<(), BakeRunError> {
        for (i, row) in plan.derives.iter().enumerate() {
            if !row.unsettled {
                self.check_derive(plan, i)?;
            }
        }
        Ok(())
    }

    /// Refuses an unsettled root derive that fails and whose body has run, and a timer that fails.
    pub(super) fn check_read(&self, plan: &Plan) -> Result<(), BakeRunError> {
        self.check_timers(plan)?;
        let read = self.read.take();
        for i in read {
            if plan.derives[i].owner.is_none() {
                self.check_derive(plan, i)?;
            }
        }
        Ok(())
    }

    fn check_derive(&self, plan: &Plan, index: usize) -> Result<(), BakeRunError> {
        let value = self.eval_derive(plan, index).map_err(BakeRunError::Trap)?;
        let row = &plan.derives[index];
        if value.conforms(plan, row.ty) {
            return Ok(());
        }
        Err(BakeRunError::Shape {
            resource: plan.str(row.name).to_string(),
            why: exact_plan::mismatch(plan, &value, row.ty),
        })
    }

    /// Refuses a root timer whose gate, key or delay fails when the app starts, as the engine does.
    fn check_timers(&self, plan: &Plan) -> Result<(), BakeRunError> {
        let read = |code: Code| self.eval_in(plan, code, &[]).map_err(BakeRunError::Trap);
        for (i, row) in plan.timers[..plan.root_timers()].iter().enumerate() {
            if row.gated && read(row.gate)? != Value::Bool(true) {
                continue;
            }
            if row.keyed {
                read(row.key)?;
            }
            if let Some(delay) = plan.delay_for_timer(TimersId(i as u32)) {
                read(delay)?;
            }
        }
        Ok(())
    }
}
