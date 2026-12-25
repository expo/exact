//! Test deliveries use the resource's live capability through the terminal turn.
use super::*;
use exact_core_plan::{ActionError, WorkFailure};
use exact_plan::{ActionsId, SlotsId, Value};

#[derive(Clone, Debug)]
pub enum TestStream {
    Open(ActionsId),
    Event(String, ActionsId),
    Sample(Value),
    End(Option<&'static str>, Option<ActionsId>),
}

impl CoreEngine {
    /// `ReplyRefused` leaves no turn. A refused callback leaves one, and a stream whose end
    /// callback refuses has still ended, as failed.
    pub fn test_stream(&mut self, cap: &Capability, event: &TestStream) -> Verdict {
        if let Err(verdict) = self.check_reply_admitted(cap) {
            return verdict;
        }
        let session = self.session.as_mut().expect("admitted stream");
        let (action, result) = match event {
            TestStream::Open(action) => (
                Some(*action),
                session.stream_event(cap.record, None, *action),
            ),
            TestStream::Sample(value) => (
                None,
                session.publish_module_value(cap.record, value.clone(), None),
            ),
            TestStream::Event(json, action) => {
                let Some(value) = session.decode_http(cap.record, json.as_bytes()) else {
                    return Verdict::ReplyRefused;
                };
                (
                    Some(*action),
                    session.stream_event(cap.record, Some(value), *action),
                )
            }
            TestStream::End(why, action) => {
                let failure = why.map(|why| WorkFailure::new("error", why, ""));
                match session.end_stream(cap.record, failure, *action) {
                    Ok(receipt) => {
                        return self.record_stream(cap, receipt.writes, receipt.refused);
                    }
                    Err(error) => (*action, Err(error)),
                }
            }
        };
        match result {
            Ok(changed) => self.record_stream(cap, changed, None),
            Err(error) => self.record_stream(cap, Vec::new(), Some((action, error))),
        }
    }

    fn record_stream(
        &mut self,
        cap: &Capability,
        changed: Vec<SlotsId>,
        refused: Option<(Option<ActionsId>, ActionError)>,
    ) -> Verdict {
        let mut writes = Vec::new();
        self.append_writes(&changed, &mut writes);
        let windows = self.project_changes(&changed, false);
        self.apply_changes(windows);
        let verdict = refused.map_or(Verdict::Accepted, |(action, error)| {
            let (reason, verdict) = refusal::Reason::delivery(action, error);
            self.log.refused.push((self.recorded(), reason));
            verdict
        });
        self.record(Cause::Deliver(cap.ticket()), verdict, writes)
    }
}
