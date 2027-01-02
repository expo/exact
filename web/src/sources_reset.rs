//! What a page drops when it or another tab calls `reset`.
use super::*;

/// The first value of each resource that a `reset` starts again. The host owns some, and the fence
/// asks for the sources of the guards (`note_answers`).
fn first_values(plan: &Plan) -> Checked<String> {
    let (mut first, guards) = (String::new(), guard_sources(plan));
    for (index, row) in plan.resources.iter().enumerate() {
        let other =
            exact_plan::host_owned_source(plan.str(row.source)) || guards.contains(&(index as u32));
        if !other && !platform(plan, row) && !crate::world::resource(plan, row) {
            first += &format!("{index}:{},", resource(plan, &family_member(plan, row)?)?);
        }
    }
    Ok(first)
}

/// Whether the app calls `reset` or a guard starts one. Development can move the router in ways that
/// the app does not call.
pub(crate) fn may_reset(plan: &Plan) -> bool {
    crate::routes::declared(plan).reset || crate::routes::refusable_tabs(plan)
}

/// Whether the sends of this tab end when another tab calls `reset` (LLP 1212.000).
pub(crate) fn fences_sends(plan: &Plan) -> bool {
    !plan.route_guards.is_empty() && !plan.mutations.is_empty() && may_reset(plan)
}

/// Whether this tab drops its answers in the turn of its own `reset`, or a field that takes the
/// `reset` back has to restore those that the fence dropped.
pub(crate) fn resets_rows(plan: &Plan) -> Checked<bool> {
    let fenced = |&id: &u32| plan.str(plan.resources[id as usize].source) != "exactAccount";
    let restores = plan.facts.blur_redirects() && guard_sources(plan).iter().any(fenced);
    Ok(plan.router.is_some()
        && may_reset(plan)
        && (restores
            || !first_values(plan)?.is_empty()
            || plan.has_waiting_sends()
            || !plan.request_drafts().is_empty()))
}

/// The writes run before gates and timer keys are read. The enclosing
/// transaction can still restore both the fields and the queue on refusal.
fn end_inputs(plan: &Plan) -> Checked<String> {
    let mut code = String::new();
    let blur = plan.facts.blur_redirects();
    let drafts = plan.request_drafts();
    let mut owned = Vec::new();
    for (i, &id) in crate::resource::slots(plan).iter().enumerate() {
        if drafts.contains(&exact_plan::SlotsId(id)) {
            let slot = &plan.slots[id as usize];
            if slot.owner.is_some() {
                owned.push(i);
                continue;
            }
            if blur {
                code += &format!("{{const value=s{i};$dropped?.undo.push(()=>s{i}=value);}}");
            }
            let initial = request_expr(plan, slot.init)?;
            code += &format!("s{i}={initial};");
        }
    }
    if !owned.is_empty() {
        let locals = select_template(include_str!("reset-locals.js"), "blur", blur);
        code += &locals.replace("/*slots*/", &format!("{owned:?}"));
    }
    if plan.has_waiting_sends() {
        let queue = select_template(include_str!("reset-queue.js"), "blur", blur);
        code += &select_template(&queue, "refresh", !plan.mutation_refreshes.is_empty());
    }
    Ok(code)
}

/// Whether a `reset` ends answers or the client of `app.ts`, so the page tells one apart from
/// another move.
fn notes_reset(plan: &Plan) -> Checked<bool> {
    let client = plan.facts.app_module.client.is_some();
    Ok(client && crate::app_data::client::resets(plan) || resets_rows(plan)?)
}

/// Whether this tab takes the `reset` of another tab in a turn, which it can refuse.
fn hears_reset(plan: &Plan) -> Checked<bool> {
    let fresh = plan.facts.route_options.fresh.is_some();
    let takes = || crate::web_persist::fences(plan) || plan.facts.route_options.restored.is_some();
    Ok(!plan.route_guards.is_empty() || fresh && (takes() || !first_values(plan)?.is_empty()))
}

/// Mark the `reset` in the route session. There a tab also ends its sends and the answers that
/// resources share, and leaves its document when it refuses the `reset` of another tab.
pub(crate) fn mark_reset(plan: &Plan, source: &str) -> Checked<String> {
    let source = select_template(source, "answers", drops_answers(plan));
    let source = select_template(&source, "fence-sends", fences_sends(plan));
    let (confirms, embed) = (crate::leave::selected(plan), plan.facts.embed_non_doc.get());
    let leave = select_template(include_str!("reset-leave.js"), "confirms-leave", confirms);
    let leave = select_template(&leave, "embed", embed);
    let source = source.replace("/*hears-reset*/", choose(hears_reset(plan)?, &leave, ""));
    Ok(select_template(&source, "reset-rows", notes_reset(plan)?))
}

/// Let a page drop its answers when it or another tab calls `reset`, since they can be the last
/// person's. The other tab may still tell its server of the sign-out. An answer that is asked for
/// now is therefore not stored.
pub(super) fn hear_resets(plan: &Plan, mut runtime: String) -> Checked<String> {
    let mut code = String::new();
    let queues = plan.has_waiting_sends();
    let inputs = if may_reset(plan) {
        end_inputs(plan)?
    } else {
        String::new()
    };
    if notes_reset(plan)? {
        let source = include_str!("reset-rows.js");
        // Select the inner blocks before removing their enclosing blocks.
        let paged = !plan.resource_pages.is_empty();
        let source = select_template(source, "fade", crate::page_motion::fades_with_drafts(plan));
        let source = select_template(&source, "snapshot", queues || plan.facts.blur_redirects());
        let source = select_template(&source, "queues", queues);
        let source = select_template(&source, "undo", !inputs.is_empty());
        let source = select_template(&source, "pages", paged);
        let source = select_template(&source, "blur", plan.facts.blur_redirects());
        let source = select_template(&source, "rows", resets_rows(plan)?);
        let copy = choose(
            paged,
            "r=>r.pageLimit?pageResource({...r}):({...r})",
            "r=>({...r})",
        );
        code += &source.replace("/*copy*/", copy);
        let dropped = resets_rows(plan)? && plan.facts.blur_redirects();
        runtime.after("function release(){", "$resetEnd();")?;
        runtime.after(
            "function snapshot(){return {",
            choose(
                dropped,
                "reset:$didReset,dropped:$dropped,",
                "reset:$didReset,",
            ),
        )?;
        runtime.after(
            "function putBack(saved){",
            choose(
                dropped,
                "$didReset=saved.reset;$dropped=saved.dropped;",
                "$didReset=saved.reset;",
            ),
        )?;
    }
    let first = first_values(plan)?;
    let hears = plan.facts.route_options.fresh.is_some();
    if resets_rows(plan)? || hears && !first.is_empty() {
        let mut source = if first.is_empty() {
            "function $dropRows(){}\n".into()
        } else {
            include_str!("drop-rows.js").replace("/*first*/", &first)
        };
        source.after("function $dropRows(){", &inputs)?;
        if queues && !inputs.is_empty() {
            source.patch(
                "function $dropRows()",
                "function $dropRows(before=sequence)",
            )?;
        }
        let source = source.replace("/*gates*/", gate_call(&runtime));
        let source = select_template(&source, "drops", drops_answers(plan));
        let refreshes = crate::routes::requests::refreshable(plan);
        code += &select_template(&source, "refresh", refreshes);
        if hears {
            // The first accepted turn has shown the answers that the page started from.
            runtime.after(
                "function release(){",
                "if(!$started){$started=true;queueMicrotask($hearReset);}",
            )?;
            let saves = crate::web_persist::fences(plan);
            code += &select_template(include_str!("reset-answers.js"), "saves", saves);
        }
    }
    Ok(runtime + &crate::events::compact_script(&code))
}
