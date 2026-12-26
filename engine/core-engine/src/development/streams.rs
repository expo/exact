//! Test deliveries use the resource's live capability through the terminal turn.
use super::*;
use exact_core_plan::WorkFailure;
use exact_engine_api::Ticket;
use exact_plan::{ActionsId, Value};

/// What a stream event wrote, and the callback that it refused.
type Streamed = Result<(Vec<SlotsId>, Option<ActionError>), ActionError>;

#[derive(Clone, Debug)]
pub enum TestStream {
    /// The arguments may have changed since the last event.
    Subscribe,
    Open(ActionsId),
    Event(String, ActionsId),
    /// A value for every resource that reads the call.
    Sample(Value),
    /// The latest value of the call, for the resources that joined it.
    Join,
    /// The connection dropped and another one will open.
    Lost,
    End(Option<&'static str>, Option<ActionsId>),
}

impl CoreEngine {
    /// `ReplyRefused` leaves no turn. A refused callback leaves one, and a stream whose end
    /// callback refuses has still ended, as failed.
    pub fn test_stream(&mut self, cap: &Capability, event: &TestStream) -> Verdict {
        if let Err(verdict) = self.check_reply_admitted(cap) {
            return verdict;
        }
        let shared = self.calls.streams.answered_by(cap);
        let session = self.session.as_mut().expect("admitted stream");
        let (action, result) = match event {
            TestStream::Subscribe => match session.clear_stream(cap.record) {
                Ok(None) => return Verdict::Accepted,
                turn => (
                    None,
                    turn.map(|changed| (changed.unwrap_or_default(), None)),
                ),
            },
            TestStream::Open(action) => {
                let turn = session.stream_event(cap.record, None, *action);
                (Some(*action), turn.map(|changed| (changed, None)))
            }
            TestStream::Sample(value) => {
                let readers = self.readers(shared, cap);
                let sampled = self.sample(&readers, value, false);
                if let Some(at) = shared.filter(|_| sampled.is_ok()) {
                    let stream = &mut self.calls.streams.shared[at];
                    stream.latest = Some(value.clone());
                    stream.joined.clear();
                }
                (None, sampled)
            }
            TestStream::Join => {
                let stream = shared.map(|at| &mut self.calls.streams.shared[at]);
                let Some((joined, value)) = stream
                    .and_then(|s| Some((core::mem::take(&mut s.joined), s.latest.clone()?)))
                    .filter(|(joined, _)| !joined.is_empty())
                else {
                    return Verdict::Dropped;
                };
                (None, self.sample(&joined, &value, true))
            }
            TestStream::Event(json, action) => {
                let Some(value) = session.decode_http(cap.record, json.as_bytes()) else {
                    return Verdict::ReplyRefused;
                };
                let turn = session.stream_event(cap.record, Some(value), *action);
                (Some(*action), turn.map(|changed| (changed, None)))
            }
            TestStream::Lost => {
                let turn = session.lose_stream(cap.record);
                (None, turn.map(|changed| (changed, None)))
            }
            TestStream::End(why, action) => {
                let failure = why.map(|why| WorkFailure::new("error", why, ""));
                let readers = self.readers(shared, cap);
                if let Some(at) = shared {
                    self.calls.streams.shared.remove(at);
                }
                (*action, self.end(&readers, failure, *action))
            }
        };
        let (changed, refused) = result.unwrap_or_else(|error| (Vec::new(), Some(error)));
        let mut writes = Vec::new();
        self.append_writes(&changed, &mut writes);
        let windows = self.project_changes(&changed, false);
        self.apply_changes(windows);
        let verdict = refused.map_or(Verdict::Accepted, |error| {
            let (reason, verdict) = refusal::Reason::delivery(action, error);
            self.log.refused.push((self.recorded(), reason));
            verdict
        });
        self.record(Cause::Deliver(cap.ticket()), verdict, writes)
    }

    fn readers(&self, shared: Option<usize>, cap: &Capability) -> Vec<Capability> {
        let readers = shared.map(|at| &self.calls.streams.shared[at].readers);
        readers.map_or_else(
            || vec![cap.clone()],
            |readers| readers.iter().map(|(_, reader)| reader.clone()).collect(),
        )
    }

    /// A reader that cannot take the value fails alone. When none can, the call fails, unless
    /// these readers have only `joined` it.
    fn sample(&mut self, readers: &[Capability], value: &Value, joined: bool) -> Streamed {
        let mut changed = Vec::new();
        let (verdict, mut refused) = self.take_sample(readers, value, None, &mut changed);
        if verdict != Verdict::Accepted && !joined {
            return Err(refused
                .pop()
                .map_or(ActionError::MissingRouter, |(_, error)| error));
        }
        for (reader, _) in refused {
            let failure = WorkFailure::new("error", "the value was refused", "");
            let reader = core::slice::from_ref(reader);
            changed.extend(self.end(reader, Some(failure), None)?.0);
        }
        Ok((changed, None))
    }

    fn end(
        &mut self,
        readers: &[Capability],
        failure: Option<WorkFailure>,
        action: Option<ActionsId>,
    ) -> Streamed {
        let (mut changed, mut refused) = (Vec::new(), None);
        for reader in readers {
            // The turn of one reader can close the next.
            if self.admit(reader, None).is_ok() {
                let session = self.session.as_mut().expect("admitted stream");
                let (writes, error) = session.end_stream(reader.record, failure.clone(), action)?;
                changed.extend(writes);
                refused = refused.or(error);
            }
        }
        Ok((changed, refused))
    }

    /// The names of the resources that read the call `ticket`, if resources can share it.
    pub fn stream_readers(&self, ticket: Ticket) -> Vec<&str> {
        let mut shared = self.calls.streams.shared.iter();
        let readers = shared
            .find(|stream| stream.call.ticket() == ticket)
            .map_or(&[][..], |stream| &stream.readers);
        let live = readers.iter().filter(|(_, r)| self.admit(r, None).is_ok());
        live.map(|(index, _)| self.plan.str(self.plan.resources[*index].name))
            .collect()
    }

    /// A call whose latest value waits for `TestStream::Join`.
    pub fn joined_stream(&self) -> Option<Ticket> {
        let mut shared = self.calls.streams.shared.iter();
        let stream = shared.find(|stream| {
            let mut joined = stream.joined.iter();
            joined.any(|reader| self.admit(reader, None).is_ok())
        });
        Some(stream?.call.ticket())
    }
}
