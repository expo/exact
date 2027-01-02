//! The native default (`defaultValue`, `defaultChecked`) of a field whose first value comes late.
use super::Hooks;
use crate::{control_emission::select, events::compact_script, plan::Plan, projection::props};
use exact_kernel_style::PropId;
use exact_plan::Opcode;

/// Whether an answer or the address decides the value a control starts with. A request page
/// has both in its markup.
pub(super) fn late(plan: &Plan, site: usize) -> bool {
    let inputs = [PropId::Value, PropId::Checked]
        .into_iter()
        .filter_map(|id| props::binding(plan, site, id).map(|b| b.expr))
        .collect();
    let mut late = false;
    crate::active::view_inputs(plan, inputs, false, |op, id| {
        late |= crate::active::reads_resource(op)
            || op == Opcode::LoadSlot && plan.router.is_some_and(|nav| nav.0 == id);
    });
    late
}

impl Hooks {
    /// Keeps a field's native default equal on a request page and on one that gets the
    /// answer or the address later.
    pub(super) fn follow_defaults(&self, script: String) -> String {
        const REPAIR: &str = "function controlRepair(";
        if self.defaults.is_empty() || !script.contains(REPAIR) {
            return script;
        }
        let sites: Vec<_> = self.defaults.iter().map(usize::to_string).collect();
        let follow = select(
            include_str!("default.js"),
            &[
                ("select", self.select),
                ("checked", self.checked),
                ("range", self.range),
            ],
        );
        script.replace(REPAIR, "function controlPaint(")
            + &compact_script(&follow).replace("/*sites*/", &sites.join("|"))
    }
}
