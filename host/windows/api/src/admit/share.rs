//! What `share` can offer in the panel of Windows (LLP 1069.003).
use exact_plan::{bytecode, Opcode, Plan, StrId};

pub(super) const PREVIEW: &str = "The share panel of Windows shows no other picture. Remove `preview=` from `share`, or call it only where the `platform` field of `exactPage()` is `\"ios\"` or `\"macos\"`.";

/// Whether an action can reach a `share` with `preview=`, its sixth argument, on Windows.
pub(super) fn previews(plan: &Plan, files: bool) -> bool {
    plan.actions.iter().any(|action| {
        let ops = bytecode::instructions_of(plan.code_at(action.body));
        let ops: Vec<_> = ops.flatten().collect();
        ops.iter().enumerate().any(|(at, op)| {
            op.op == Opcode::Command
                && op.args[1] == 6
                && plan.str(StrId(op.args[0] as u32)) == "share"
                && !exact_plan_analysis::page::skips_with_file_sharing(
                    plan, &ops, at, "windows", files,
                )
        })
    })
}
