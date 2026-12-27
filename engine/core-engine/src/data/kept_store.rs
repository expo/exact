//! The stored answers of `keep` resources (LLP 1240.004 D2).
use super::*;
use crate::state::KeptStore;

/// Deletes what a reply withdraws. A refused live read, and a body that does not decode or that
/// the screen already shows, change nothing there, so this comes before all of them.
pub(super) fn hear<const DATA: bool, const SELECT: u32>(
    plan: &exact_plan::Plan,
    store: &mut Option<Box<KeptStore>>,
    session: &mut Session<DATA, SELECT>,
    target: WorkTarget,
    reply: Option<&Reply>,
) {
    let (
        WorkTarget::Resource(i),
        Some(Reply::Response {
            status, headers, ..
        }),
    ) = (target, reply)
    else {
        return;
    };
    // The tag can say that the answer on screen still holds.
    #[cfg(exact_live_reads)]
    let holds = {
        let answer = Some((&[][..], super::feeds::tag(headers)));
        session.hearing(target, answer, false) == Some(exact_core_plan::Hearing::Unchanged)
    };
    #[cfg(not(exact_live_reads))]
    let holds = false;
    let withdrawn = (200..=299).contains(status) && kept::forbids_keep(headers) && !holds;
    let refused = matches!(status, 401 | 403);
    let account = matches!(store, Some(s) if s.image.account_key.is_some());
    if refused && !account && kept::kept_declared(plan, i) {
        // A refused request can close the `when` of another, which then never hears for itself
        // that the person is out. The answers of an account end with the account.
        (0..plan.resources.len()).for_each(|i| scrub(plan, store, session, i));
    } else if refused || withdrawn {
        scrub(plan, store, session, i);
    }
}

/// Deletes the stored answer of resource `i`, also for a gate that opens later in this launch.
pub(super) fn scrub<const DATA: bool, const SELECT: u32>(
    plan: &exact_plan::Plan,
    store: &mut Option<Box<KeptStore>>,
    session: &mut Session<DATA, SELECT>,
    i: usize,
) {
    if let Some(store) = store {
        store.sizes.remove(&i);
        store.dirty |= store.image.remove_resource(plan, i);
    }
    session.renew_kept(i, None);
}

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    pub(super) fn attach_validators(
        &mut self,
        cap: &Capability,
        headers: &mut Vec<(String, String)>,
    ) {
        let (Some(session), Some(store)) = (&self.session, &mut self.kept) else {
            return;
        };
        let Some(WorkTarget::Resource(i)) = session.work_target(cap.record) else {
            return;
        };
        let sent = |name: &str| headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(name));
        if session.is_resource_current(i) || sent("if-none-match") || sent("if-modified-since") {
            return;
        }
        let Some(entry) = session
            .resource_asked(i)
            .and_then(|args| store.image.match_entry(&self.plan, i, args))
        else {
            return;
        };
        let before = headers.len();
        let known = [&entry.etag, &entry.last_modified];
        let named = ["If-None-Match", "If-Modified-Since"]
            .into_iter()
            .zip(known);
        headers.extend(named.filter_map(|(name, value)| Some((name.into(), value.clone()?))));
        if headers.len() != before {
            store.conditional.insert(cap.info.ticket, (i, entry.key));
        }
    }
}
