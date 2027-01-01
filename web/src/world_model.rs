//! `send shown = loadModel("world", place, url)` and `send shown = unloadModel("world", place)`
//! (LLP 1183.007 L6): the model in a place that a mounted game reserves.
use super::Plan;
use crate::routes::select_template;
use exact_plan::{bytecode::Instruction, Opcode, StrId};
use exact_plan::{LOADED_MODEL, LOAD_MODEL_SEND, UNLOAD_MODEL_SEND};

/// Whether `op` fills or empties a place for a mutation, which hears how it ended.
pub(crate) fn sent(plan: &Plan, op: &Instruction) -> bool {
    op.op == Opcode::Send
        && [LOAD_MODEL_SEND, UNLOAD_MODEL_SEND].contains(&plan.str(StrId(op.args[1] as u32)))
}

/// Refuse a call that no game of this site can answer.
pub(crate) fn check(plan: &Plan, source: &str, args: &[String]) -> Result<(), String> {
    let call = &source[1..];
    let name: String = (args.first())
        .and_then(|text| serde_json::from_str(text).ok())
        .ok_or_else(|| format!("{call} needs the literal name of a canvas"))?;
    match plan.facts.worlds.bundles.get(&name) {
        None => Err(format!(
            "`{call}(\"{name}\", …)` needs a game that `web_worlds` in app.json names"
        )),
        Some(bundle) if !bundle.models => Err(format!(
            "The game `{name}` reserves no place for a model. Add `exact_game_web::export_models!(…);` beside its `export!` and build it again, or remove the call"
        )),
        Some(_) => Ok(()),
    }
}

pub(crate) fn script(plan: &Plan) -> String {
    let account = crate::admission::auth::declared(plan);
    let script = select_template(include_str!("world-model.js"), "account", account);
    // The mutations that hear a model's animations too.
    let types = (plan.mutations.iter()).map(|row| plan.str(plan.type_(row.ty).name));
    let listed: Vec<_> = (types.enumerate())
        .filter(|(_, name)| *name == LOADED_MODEL)
        .map(|(index, _)| index.to_string())
        .collect();
    let script = select_template(&script, "clips", !listed.is_empty());
    let list = format!("[{}]", listed.join(","));
    let script = script.replace("clipMutations", &list);
    let call = match listed.is_empty() {
        true => "moveModel(model,args)".to_owned(),
        false => format!("moveModel(model,args,{list}.includes(entry.mutation))"),
    };
    let answer = crate::test_hooks::source_call(plan, "model", "args", &call, "entry");
    script.replace(&format!("{call}.then"), &format!("{answer}.then"))
}

/// What a send asks of a mounted game. Only a page that moves models asks more than one thing.
pub(crate) fn ask(models: bool) -> String {
    select_template(include_str!("world-ask.js"), "models", models)
}
