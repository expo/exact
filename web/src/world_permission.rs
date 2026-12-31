//! `send answer = requestPermission("accelerometer", "world")` (LLP 1183.000 F5): the browser's
//! question about motion, and the policy of the pages whose game takes a shake.
use super::{Plan, Worlds};
use crate::routes::select_template;
use exact_diag::Diagnostic;
use exact_plan::{bytecode::Instruction, Opcode, StrId, PERMISSION_SEND};
use serde_json::Value;

const ADD_GRANT: &str = "Add \"device.motion purpose.motion\" to `grants` in app.json.";

/// Whether `op` asks a permission for a mutation, which takes the answer.
pub(crate) fn sent(plan: &Plan, op: &Instruction) -> bool {
    op.op == Opcode::Send && plan.str(StrId(op.args[1] as u32)) == PERMISSION_SEND
}

/// Whether app.json lets the app read the motion of the device.
pub(super) fn granted(manifest: &Value) -> bool {
    let lines = manifest["grants"].as_array().into_iter().flatten();
    let lines: Vec<_> = lines.filter_map(Value::as_str).collect();
    exact_plan_analysis::device::granted(&lines.join("\n"), "motion")
}

/// Refuse a question that the named game or the app's grants cannot use.
pub(crate) fn check(plan: &Plan, args: &[String]) -> Result<(), String> {
    let name: String = (args.get(1))
        .and_then(|text| serde_json::from_str(text).ok())
        .ok_or("requestPermission needs the literal name of a canvas")?;
    let worlds = &plan.facts.worlds;
    let Some(bundle) = worlds.bundles.get(&name) else {
        return Err(format!(
            "`requestPermission(\"accelerometer\", \"{name}\")` needs a game that `web_worlds` in app.json names"
        ));
    };
    if !bundle.shake {
        return Err(format!(
            "The game `{name}` takes no shake, so it has no use for motion. Add `exact_game_web::export_shake!();` beside its device rules and build it again, or remove the call"
        ));
    }
    if !worlds.motion {
        return Err(format!(
            "`requestPermission(\"accelerometer\", …)` needs the `device.motion` grant. {ADD_GRANT}"
        ));
    }
    Ok(())
}

impl Worlds {
    /// The `Permissions-Policy` of the site's pages. Only a page whose game takes a shake has one:
    /// a [motion event](https://www.w3.org/TR/orientation-event/#devicemotion) needs both features.
    pub(crate) fn permissions_policy(&self) -> Option<String> {
        let allowed = if self.motion { "self" } else { "" };
        (self.bundles.values().any(|bundle| bundle.shake))
            .then(|| format!("accelerometer=({allowed}), gyroscope=({allowed})"))
    }

    /// Without the grant the policy keeps every shake from the game.
    pub(crate) fn shake_note(&self) -> Option<Diagnostic> {
        let (name, _) = self.bundles.iter().find(|(_, bundle)| bundle.shake)?;
        (!self.motion).then(|| {
            let mut note = Diagnostic::new(
                crate::diagnostic::SHAKE_OFF,
                format!("The game `{name}` takes a shake, but the policy of its page turns motion off without the `device.motion` grant. {ADD_GRANT}"),
            );
            note.doc = "game/guide/WEB.md#ask-from-an-app-written-in-contract".into();
            note
        })
    }
}

pub(crate) fn script(plan: &Plan) -> String {
    let account = crate::admission::auth::declared(plan);
    let script = select_template(include_str!("world-permission.js"), "account", account);
    let ask = "askGame(name)";
    let named = "'@requestPermission'";
    let args = "entry.request.permission";
    let answer = crate::test_hooks::source_call(plan, named, args, ask, "entry");
    script.replace(&format!("{ask}.then"), &format!("{answer}.then"))
}
