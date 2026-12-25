//! Test deliveries use the resource's live capability through the terminal turn.
use super::*;
use exact_core_plan::{WorkFailure, WorkTarget};
use exact_plan::{ActionsId, Value};

#[derive(Clone, Debug)]
pub enum TestStream {
    Open(ActionsId),
    Event(String, ActionsId),
    Sample(Value),
    End(Option<&'static str>, Option<ActionsId>),
}

impl CoreEngine {
    pub fn test_stream(&mut self, cap: &Capability, event: &TestStream) -> Verdict {
        if let Err(verdict) = self.check_reply_admitted(cap) {
            return verdict;
        }
        let session = self.session.as_mut().expect("admitted stream");
        let Some(WorkTarget::Resource(index)) = session.work_target(cap.record) else {
            return Verdict::AppRefused;
        };
        let result = match event {
            TestStream::Open(action) => session.stream_turn(cap.record, None, Some(*action), false),
            TestStream::Sample(value) => {
                session.publish_module_value(cap.record, value.clone(), None)
            }
            TestStream::Event(json, action) => {
                let Some(value) = session.decode_http(cap.record, json.as_bytes()) else {
                    return Verdict::ReplyRefused;
                };
                session.stream_turn(cap.record, Some(Ok(value)), Some(*action), false)
            }
            TestStream::End(error, action) => {
                let answer = match error {
                    Some(why) => Err(WorkFailure::new("error", *why, "")),
                    None => Ok(session
                        .resource_value(index)
                        .expect("live resource")
                        .clone()),
                };
                session.stream_turn(cap.record, Some(answer), *action, true)
            }
        };
        let Ok(changed) = result else {
            return Verdict::CommitRefused;
        };
        let mut writes = Vec::new();
        self.append_writes(&changed, &mut writes);
        let windows = self.project_changes(&changed, false);
        self.apply_changes(windows);
        self.record(Cause::Deliver(cap.ticket()), Verdict::Accepted, writes)
    }
}
