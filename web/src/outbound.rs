//! `share`, and the script that hands a link, a text or a file to the browser.
use crate::plan::Plan;
use crate::routes::select_template;
use exact_plan::{bytecode::Instruction, Opcode, SHARE_SEND};

/// Whether `op` hands a `share` to a mutation, which takes its outcome.
pub(crate) fn sent(plan: &Plan, op: &Instruction) -> bool {
    op.op == Opcode::Send && plan.str(exact_plan::StrId(op.args[1] as u32)) == SHARE_SEND
}

/// Whether an action can run `share` with `files=` on the web.
pub(crate) fn shares_files(plan: &Plan) -> bool {
    let mut shares = false;
    crate::active::visit(plan, crate::commands::command_roots(plan), |ops, _| {
        // For each value on the stack, whether it is an argument that the call leaves out.
        let join = |omitted: &mut Vec<bool>, other: Vec<bool>| {
            (omitted.len() == other.len()).then_some(())?;
            omitted.iter_mut().zip(other).for_each(|(a, b)| *a &= b);
            Some(())
        };
        crate::routes::forward(ops.iter().copied().map(Some), join, |omitted, op| {
            let (taken, left) = plan.stack_effect(op)?;
            let first = omitted.len().checked_sub(taken)?;
            let shares_here = sent(plan, op)
                || op.op == Opcode::Command
                    && plan.str(exact_plan::StrId(op.args[0] as u32)) == "share";
            if shares_here && omitted.get(first + 3) == Some(&false) {
                let at = ops.partition_point(|other| other.pc < op.pc);
                shares |= !exact_plan_analysis::page::skips_command(plan, ops, at, "web");
            }
            omitted.truncate(first);
            omitted.extend(left.then_some(op.op == Opcode::None));
            Some(())
        });
    });
    shares
}

pub(crate) fn share(plan: &Plan, args: &[String]) -> Result<String, String> {
    let data = data(plan, args)?;
    Ok(format!(
        "browserCommands.push([outbound,['share',{data}]]);"
    ))
}

/// What a page passes on of the arguments of `share`.
pub(crate) fn data(plan: &Plan, args: &[String]) -> Result<String, String> {
    match args {
        // The Web Share API has no HTML. Its receivers get the text.
        [title, text, url, files] | [title, text, url, files, _] if files == "null" => {
            Ok(format!("{title},{text},{url}"))
        }
        [_, _, _, files, ..]
            if serde_json::from_str::<Vec<String>>(files)
                .is_ok_and(|files| files.iter().any(|file| file.starts_with('#'))) =>
        {
            Err(
                "The web cannot share a picture of an element. Share one only where the \
                 `canSharePictures` field of `exactPage()` is true. It is false on the web."
                    .into(),
            )
        }
        [title, text, url, files, ..] if plan.facts.modules.shares_files => {
            Ok(format!("{title},{text},{url},{files}"))
        }
        _ => Err(
            "Web share gets its files from the app. Add `\"modules\": [\"app-sources\"]` to \
                 app.json and export `shareFiles(paths)` from app.ts, which returns a `File` for \
                 each path."
                .into(),
        ),
    }
}

pub(crate) fn script(plan: &Plan) -> String {
    let modules = &plan.facts.modules;
    // The login choices stand inside the file choice, so they go first.
    let script = select_template(
        include_str!("outbound.js"),
        "login",
        modules.account_sources,
    );
    let script = select_template(&script, "files", modules.shares_files);
    let account = crate::admission::auth::declared(plan);
    let script = select_template(&script, "account", account);
    let start = "new Promise((done,refuse)=>outbound(['share',...share],refuse,done))";
    let answer = crate::test_hooks::source_call(plan, "'@share'", "share", start, "entry");
    select_template(&script, "send", crate::commands::sends_share(plan)).replace(start, &answer)
}

#[cfg(test)]
#[path = "outbound_tests.rs"]
mod tests;
