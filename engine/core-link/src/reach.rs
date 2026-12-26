use crate::DYNAMIC;
use exact_core_plan::AdmissionHost;
use exact_plan::{Opcode, Plan, Stdlib};

/// The code a product links beyond the needs of its own plan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reach {
    /// None: the product holds the steps of its plan's expressions.
    #[default]
    Plan,
    /// The whole evaluator. A signed update can then use an expression that the
    /// build's plan lacks. Everything else stays selected by the plan.
    Expressions,
    /// The whole evaluator and the style parser, for a plan edited in development.
    Development,
}

impl Reach {
    /// The instructions and library functions that [`Reach::Expressions`] links for `plan`,
    /// sorted. An instruction that reads an optional table is left out when the product's
    /// decoder refuses that table.
    pub fn instructions(plan: &Plan) -> Vec<String> {
        let paged = !plan.resource_pages.is_empty();
        let components = plan.uses_components_format();
        let linked = |&op: &Opcode| {
            exact_core_eval::supported_opcode(op)
                && (paged || !op.requires_pages())
                && (components || op != Opcode::CallActionProp)
        };
        let mut names: Vec<_> = Opcode::ALL
            .iter()
            .copied()
            .filter(linked)
            .filter(|&op| op != Opcode::Call)
            .map(|op| instruction(op, None))
            .chain(
                Stdlib::ALL
                    .iter()
                    .copied()
                    .filter(|&f| exact_core_eval::calls::supports(f))
                    .map(|f| instruction(Opcode::Call, Some(f))),
            )
            .collect();
        names.sort_unstable();
        names
    }
}

/// The tables that an expression can add to a plan. Every other table holds declarations.
const EXPRESSION_TABLES: &[&str] = &[
    "actions",
    "args",
    "bindings",
    "date_styles",
    "derives",
    "fields",
    "functions",
    "handlers",
    "list_maxima",
    "nodes",
    "params",
    "scalar_counts",
    "send_keys",
    "slots",
    "time_zones",
    "timer_delays",
    "types",
    "writes",
];

/// What a product links for its own plan even with [`Reach::Expressions`]: the kinds of
/// element, attribute, event, command and declaration in `plan`, sorted. Core admission
/// passes an element that the app has no native view for, so a record names them.
/// Styles are left out, because the record holds each of their values. A first `testId` is
/// left out, because without its reader only UI tests miss it.
pub fn kinds(plan: &Plan) -> Result<Vec<String>, String> {
    let used = DYNAMIC
        .admit_on(AdmissionHost::UIKit, plan, |_, _| {})?
        .used;
    let kept = |key: &String| match key.split_once('.') {
        Some(("table", name)) => !EXPRESSION_TABLES.contains(&name),
        Some(("prop", name)) => name != "testId",
        Some((group, _)) => !matches!(
            group,
            "header"
                | "nodes"
                | "opcode"
                | "pool"
                | "slots"
                | "stdlib"
                | "style"
                | "style-binding"
                | "types"
                | "value"
        ),
        None => true,
    };
    Ok(used
        .into_iter()
        .filter(|(_, count)| *count != 0)
        .map(|(key, _)| key.to_string())
        .filter(kept)
        .collect())
}

/// The name that admission and a build's record give to one instruction.
pub fn instruction(op: Opcode, call: Option<Stdlib>) -> String {
    match call {
        Some(f) => format!("stdlib.{}", f.name()),
        None => format!("opcode.{op:?}"),
    }
}
