//! Leaves a link out of a page when its address is refused, and keeps the rest (LLP 1212 D1).

use crate::control_emission::pick;
use crate::plan::Plan;
use crate::routes::{opens_unmatched, refused_link, unmatched_link};
use exact_plan::Opcode;

/// Whether the address can be refused, by its expression or by the check of its scheme.
pub(crate) fn may_refuse(plan: &Plan, code: exact_plan::Code, value: &str) -> bool {
    if refused_link(plan, code) {
        return true;
    }
    crate::active::walk(plan, vec![code])
        .iter()
        .any(|op| match op.op {
            // Only the checked lowering throws. Other bindings can import the same helper.
            Opcode::Concat => value.contains("$concat("),
            _ => crate::expr::can_refuse(plan, op),
        })
}

pub(crate) fn guard(
    plan: &Plan,
    site: usize,
    code: exact_plan::Code,
    routed: bool,
    attrs: String,
) -> String {
    let report = if plan.facts.development {
        format!("console.warn('Unset href on node {site}',String(e.reason??e));")
    } else {
        String::new()
    };
    let mut clear = String::from("href:null");
    if routed {
        if opens_unmatched(plan) && unmatched_link(plan, code) {
            clear.push_str(",'data-exact-away':null");
        }
        if !plan.facts.route_options.external_paths.is_empty() {
            clear.push_str(",'data-exact-local':null");
        }
    }
    let trap = trap(refused_link(plan, code));
    format!("...(()=>{{try{{return {{{attrs}}}}}catch(e){{if({trap})throw e;{report}return {{{clear}}}}}}})()")
}

/// Whether the error `e` still cancels the turn. The others mirror `Trap::refused`. With `address`,
/// they include an address that the browser's check refuses, as it can come from a person.
pub(crate) fn trap(address: bool) -> String {
    let names = pick(address, "|Unsafe href$|href needs ");
    let known = format!(
        "/^(PathParameter:|StringTooLong$|ValueToo(Large|Deep)$|RangeCount$|IterationLimit${names})/.test(e.message)"
    );
    if address {
        format!("!(e.reason||{known})")
    } else {
        format!("!{known}")
    }
}
