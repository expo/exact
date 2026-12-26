//! The reader of the answers that a document rendered for a request carries (LLP 1153.004 §8).
use crate::control_emission::{choose, pick};
use crate::{census::Census, plan::Plan};
use exact_plan::RenderPolicy;
use std::collections::BTreeSet;

/// Marks the data in the document, and lists the resources that it answers.
pub(crate) const MARK: &str = "data-exact-answers";

/// Whether the app's pages can open from a document with answers. Any other app keeps its script.
pub(crate) fn enabled(plan: &Plan, census: &Census) -> bool {
    plan.routes
        .iter()
        .any(|r| r.render == RenderPolicy::Request)
        && has_data(plan)
        && refusal(plan).is_none()
        && crate::routes::enabled(plan)
        && census.fragment.is_none()
        && census.embed.is_none()
        && !census.development
        && !census.split_regions
}

/// Whether the app has a resource that a server can answer. The browser answers its own sources.
pub(crate) fn has_data(plan: &Plan) -> bool {
    let mut resources = plan.resources.iter();
    resources.any(|row| !crate::resource::sources::platform(plan, row))
}

/// Why the client could not start from the answers of this app's resources.
pub(crate) fn refusal(plan: &Plan) -> Option<&'static str> {
    if !plan.resource_pages.is_empty() {
        return Some("Serve the published shell for a paginated resource");
    }
    if plan.facts.replies.enabled() {
        return Some("Serve the published shell for a live reply");
    }
    if plan.facts.route_options.client_shell || crate::admission::auth::declared(plan) {
        return Some("Serve the published shell for a client shell or a login");
    }
    None
}

/// The resources whose failures the app reads, not only that they failed.
pub(crate) fn failure_reads(plan: &Plan) -> BTreeSet<usize> {
    let mut reads = BTreeSet::new();
    plan.each_code(&mut |body| {
        for op in exact_plan::bytecode::instructions(&plan.code_at(body)).flatten() {
            if op.op == exact_plan::Opcode::FailureResource {
                reads.insert(op.args[0] as usize);
            }
        }
    });
    reads
}

/// Refuses the answers of another plan. The server looks for this text in what it publishes.
pub(crate) fn check(digest: &str) -> String {
    format!("sent?.exactPlan!=={}", crate::resource::quote(digest))
}

/// The reader for a page whose runtime is `js`. It runs before the guards, and again after them
/// for what they held.
pub(crate) fn reader(plan: &Plan, js: &str) -> String {
    let check = check(&crate::web_keep::plan_digest12(plan));
    crate::events::compact_script(include_str!("request-answers.js"))
        .replace("/*plan*/", &check)
        .replace(
            "/*failure*/",
            pick(
                !failure_reads(plan).is_empty(),
                "if(reply.code){answer.failure[0]=reply.code;answer.failure[2]=reply.reason;}",
            ),
        )
        .replace("/*gates*/", crate::resource::sources::gate_call(js))
        .replace(
            "row.value=answer.value;",
            choose(
                js.contains("function keptPersist("),
                "{row.value=answer.value;keptPersist(id,entry.request,reply);}",
                "row.value=answer.value;",
            ),
        )
        .replace(
            "/*guards*/",
            // A guard waits until its source has answered, which only a turn would note.
            pick(
                crate::resource::sources::guards_wait(plan),
                "routeSettled.add(id);",
            ),
        )
        .replace(
            "/*settled*/",
            pick(js.contains("function $settled("), "$settled();"),
        )
}

pub(crate) const READ: &str = "readAnswers();";
