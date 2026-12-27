//! What a page reads from a failure, and the words that its replies are refused in.
use crate::control_emission::pick;
use crate::plan::Plan;

#[derive(Default)]
pub(crate) struct Failures {
    pub(super) payload: bool,
    /// Whether an expression may read the message of a failure.
    pub(crate) message: bool,
    pub(super) head: std::collections::BTreeSet<usize>,
    /// Resources that `current` reads.
    pub(crate) current: std::collections::BTreeSet<usize>,
    pub(super) tail: std::collections::BTreeSet<usize>,
}

// A status check observes a failure without requesting its payload.
// Initial requests and later pages have independent observers.
pub(crate) fn failures<'a>(plan: &'a Plan) -> &'a Failures {
    use exact_plan::Opcode::*;
    plan.facts.view.failures.get_or_init(|| {
        let mut readers = Failures {
            payload: plan.handles_failures() || plan.reads_local_failure(),
            ..Default::default()
        };
        let failure = |op| matches!(op, FailureResource | FailureMoreResource | FailureMutation);
        plan.each_code(&mut |body| {
            for op in exact_plan::bytecode::instructions(&plan.code_at(body)).flatten() {
                readers.payload |= failure(op.op);
                let set = match op.op {
                    FailedResource | FailureResource => &mut readers.head,
                    CurrentResource => &mut readers.current,
                    FailedMoreResource | FailureMoreResource => &mut readers.tail,
                    _ => continue,
                };
                set.insert(op.args[0] as usize);
            }
        });
        readers.message = reads_message(plan);
        readers
    })
}

/// Whether an expression reads the message, the second field, of a value that can be a failure.
fn reads_message(plan: &Plan) -> bool {
    use exact_plan::Opcode as Op;
    let steps = |code| exact_plan::bytecode::instructions(plan.code(code)).flatten();
    let typed = |derive: u64| {
        let ty = plan.derives[derive as usize].ty;
        plan.is_failure_record(plan.type_(ty).elem.unwrap_or(ty))
    };
    let fails = |code| {
        steps(code).any(|op| match op.op {
            Op::FailureResource | Op::FailureMoreResource | Op::FailureMutation => true,
            Op::LoadDerive => typed(op.args[0]),
            _ => false,
        })
    };
    // Code of the view reads what the matches around it bind.
    let mut codes = Vec::new();
    plan.each_code(&mut |code| codes.push((code, None)));
    let arg = |id| plan.arg(id).expr;
    for node in plan.nodes.iter() {
        let handlers = node.handlers.iter().map(|id| plan.handler(id).args);
        let surface = node.surface.map(|id| plan.surface(id).args);
        let shown = (node.bindings.iter().map(|id| plan.binding(id).expr))
            .chain(handlers.flat_map(|args| args.iter()).map(arg))
            .chain(
                (surface.iter().flat_map(|args| args.iter())).map(|id| plan.surface_arg(id).expr),
            );
        codes.extend(shown.map(|code| (code, node.arm)));
    }
    for call in plan.component_uses.iter() {
        let arm = plan.caller_arm(call);
        codes.extend(call.args.iter().map(|id| (arg(id), arm)));
    }
    codes.extend(plan.regions.iter().map(|row| (row.subject, row.arm)));
    codes.extend(plan.derives.iter().map(|row| (row.body, row.owner)));
    codes.extend(plan.slots.iter().map(|row| (row.init, row.owner)));
    codes.into_iter().any(|(code, arm)| {
        steps(code).zip(steps(code).skip(1)).any(|(from, op)| {
            op.op == Op::Field
                && op.args[0] == 1
                && match from.op {
                    Op::LoadBound => {
                        let bound = plan.lexical_arm(arm, from.args[0] as usize);
                        bound.is_some_and(|(_, id)| fails(plan.region(id).subject))
                    }
                    Op::LoadDerive => typed(from.args[0]),
                    Op::LoadItem | Op::LoadSlot | Op::LoadResource | Op::LoadParam => false,
                    Op::Field => false,
                    // An inline match or a condition gives the record.
                    _ => fails(code),
                }
        })
    })
}

/// Whether the page's script gives failures a message. The resource script gives none, so a page
/// that reads one takes the transactional script.
pub(crate) fn has_messages(plan: &Plan) -> bool {
    failures(plan).message
        || !plan.mutations.is_empty()
        || !plan.resource_pages.is_empty()
        || plan.facts.replies.has_streams()
}

/// What the engine says before it names the place where an answer leaves its declared type.
/// A page that reads no failure has no use for the words.
pub(crate) fn misfit(plan: &Plan) -> &'static str {
    let read = failures(plan).payload && has_messages(plan);
    pick(read, "the answer does not fit its type: ")
}

/// The small validator names types in short. Give it the engine's words on a page that shows them.
pub(crate) fn engine_words(plan: &Plan, script: String) -> String {
    let shown = failures(plan).message || plan.handles_failures() || plan.reads_local_failure();
    if !shown {
        return script;
    }
    const KIND: &str = "(value===null?'null':Array.isArray(value)?'an array':({boolean:'a bool',object:'an object',undefined:'undefined'})[typeof value]||'a '+typeof value)";
    script
        .replace(
            "'expected '+type+', got '+(value===null?'null':typeof value)",
            &format!(
                "typeof value===type?'a number out of range':'expected a '+type+', got '+{KIND}"
            ),
        )
        .replace(
            "'expected list, got '+typeof value",
            &format!("'expected an array, got '+{KIND}"),
        )
        .replace(
            "(Array.isArray(value)?'an array':value===null?'null':typeof value)",
            KIND,
        )
}
