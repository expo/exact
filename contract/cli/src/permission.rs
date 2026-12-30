//! A permission that a game's canvas asks for, whose answer a mutation takes (LLP 1183.000 F5).
use crate::share::{each_send, refused_at};
use crate::{CompileError, SourceMap};
use contract_syntax::{Expr, File};
use exact_plan::{ActionsId, Opcode, Plan, StrId, PERMISSION_SEND};
use exact_plan_analysis::page::skips_command;

/// Tell the built-in `send answer = requestPermission("accelerometer", "world")` from an app's own
/// `requestPermission`, which is declared or asks for something else. A function that only app.ts
/// exports is not known here, so it cannot take `"accelerometer"` first.
pub(crate) fn name_sends(file: &mut File) {
    const NAME: &str = "requestPermission";
    if file.modules.iter().any(|m| m.name == NAME) || file.sources.iter().any(|s| s.name == NAME) {
        return;
    }
    for action in file.components.iter_mut().flat_map(|c| &mut c.actions) {
        each_send(&mut action.body, &mut |source, args, _| {
            if source == NAME
                && matches!(args.first(), Some(Expr::Str(what, _)) if what == "accelerometer")
            {
                *source = PERMISSION_SEND.into();
            }
        });
    }
}

/// One refusal for each such `send` that can run on a host other than the web.
pub(crate) fn refusals(plan: &Plan, target: &str, map: Option<&SourceMap>) -> Vec<CompileError> {
    let asks = plan
        .sources
        .iter()
        .any(|s| plan.str(s.name) == PERMISSION_SEND);
    if target == "web" || !asks {
        return Vec::new();
    }
    let mut calls = Vec::new();
    for (id, action) in plan.actions.iter().enumerate() {
        let body = plan.code_at(action.body);
        let ops: Vec<_> = exact_plan::bytecode::instructions_of(body)
            .flatten()
            .collect();
        calls.extend(ops.iter().enumerate().filter_map(|(at, op)| {
            let sends =
                op.op == Opcode::Send && plan.str(StrId(op.args[1] as u32)) == PERMISSION_SEND;
            (sends && !skips_command(plan, &ops, at, target))
                .then_some((ActionsId(id as u32), op.pc))
        }));
    }
    if calls.is_empty() {
        return Vec::new();
    }
    let sites = calls.iter().filter_map(|&(id, pc)| map?.command(id, pc));
    let message = format!(
        "`{target}` does not answer `requestPermission(\"accelerometer\", …)`, which a browser needs before a game can take a shake. Call it only where the `platform` field of `exactPage()` is `\"web\"`."
    );
    refused_at(sites, "permission-target", &message)
}
