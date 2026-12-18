//! Transport for the Contract tests. One HTTP request can outlive the app call that started it.
use super::*;
use exact_core_plan::WorkTarget;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Requests {
    pending: Vec<PendingRequest>,
    live: BTreeMap<Ticket, InFlight>,
    pub(super) journal: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct PendingRequest {
    pub ticket: Ticket,
    pub target: String,
    pub request: Request,
    pub forced: bool,
}

struct SourceCall {
    owner: Option<WorkTarget>,
    forced: bool,
    target: String,
    source: String,
    args: Items,
}

struct InFlight {
    cap: EngineCapability,
    call: Option<(SourceCall, Request)>,
}

type Resource = (usize, Option<usize>);

impl SourceCall {
    fn resource(&self) -> Option<Resource> {
        match self.owner? {
            WorkTarget::Resource(index) => Some((index, None)),
            WorkTarget::Member { family, id } => Some((family, Some(id))),
            WorkTarget::Mutation { .. } => None,
        }
    }
}

impl Requests {
    // An argument change retires the old capability. Keep its transport available
    // for the same resource or member until this batch has asked its sources.
    fn cancel(&mut self, tickets: Vec<Ticket>) -> BTreeMap<Resource, (Ticket, Request)> {
        if tickets.is_empty() {
            return BTreeMap::new();
        }
        let cancelled: BTreeSet<_> = tickets.into_iter().collect();
        self.live
            .extract_if(.., |_, old| cancelled.contains(&old.cap.ticket()))
            .filter_map(|(ticket, old)| {
                let (call, request) = old.call?;
                Some((call.resource()?, (ticket, request)))
            })
            .collect()
    }
}

impl<D: DataSource> Runner<D> {
    pub(super) fn pump_data(&mut self) {
        for _ in 0..32 {
            let mut replaced = self.requests.cancel(self.engine.take_cancelled());
            for work in self.engine.take_work() {
                let ticket = work.capability.ticket();
                self.requests.live.insert(
                    ticket,
                    InFlight {
                        cap: work.capability,
                        call: None,
                    },
                );
                let mut req = Request::get(&work.url);
                req.method = work.method;
                req.headers = work.headers;
                req.body = work.body;
                self.requests.pending.push(PendingRequest {
                    ticket,
                    target: work.target,
                    request: req,
                    forced: work.forced,
                });
            }
            let calls = self.engine.take_source_calls();
            if calls.is_empty() {
                break;
            }
            for (call, forced, owner) in calls {
                let Ok(Value::List(items)) = Value::from_bytes(&call.args) else {
                    panic!("invalid arguments for {}", call.source);
                };
                let answer = self.data.answer(&mut self.store, &call.source, &items);
                let source = SourceCall {
                    owner,
                    forced,
                    target: call.target,
                    source: call.source,
                    args: items,
                };
                let prior = source.resource().and_then(|row| replaced.remove(&row));
                self.answer_call(call.capability, source, answer, prior);
            }
        }
    }

    // A source may ask for more than one request before returning its typed reply.
    fn answer_call(
        &mut self,
        cap: EngineCapability,
        call: SourceCall,
        answer: Result<Answer, DataError>,
        prior: Option<(Ticket, Request)>,
    ) -> Option<Verdict> {
        let result = match answer {
            Ok(Answer::Now(value)) => Ok(value.to_bytes()),
            Ok(Answer::Later(request)) => {
                let ticket = match prior {
                    Some((ticket, old)) if !call.forced && old == request => {
                        self.requests
                            .journal
                            .push(format!("keep request {ticket} ({})", call.target));
                        ticket
                    }
                    _ => {
                        self.requests.pending.push(PendingRequest {
                            ticket: cap.ticket(),
                            target: call.target.clone(),
                            request: request.clone(),
                            forced: call.forced,
                        });
                        cap.ticket()
                    }
                };
                self.requests.live.insert(
                    ticket,
                    InFlight {
                        cap,
                        call: Some((call, request)),
                    },
                );
                return None;
            }
            Err(error) => {
                let kind = match error {
                    DataError::UnknownSource(_) => CallFailureKind::UnknownSource,
                    DataError::BadArguments(_) => CallFailureKind::BadArguments,
                    _ => CallFailureKind::Unavailable,
                };
                Err(CallFailure::new(kind, format!("{error:?}")))
            }
        };
        Some(self.engine.deliver(&cap, EngineReply::Called(result)))
    }

    pub fn take_requests(&mut self) -> Vec<PendingRequest> {
        self.pump_data();
        std::mem::take(&mut self.requests.pending)
    }

    pub fn pending(&self) -> Vec<(String, Ticket)> {
        self.requests
            .pending
            .iter()
            .map(|r| (r.request.url.clone(), r.ticket))
            .collect()
    }

    pub fn holds(&self, ticket: Ticket) -> bool {
        self.requests
            .live
            .get(&ticket)
            .is_some_and(|pending| self.engine.admits_reply(&pending.cap).is_ok())
    }

    pub fn fulfill(&mut self, ticket: Ticket, outcome: Outcome) -> Result<Option<()>, String> {
        let Some(InFlight { cap, call }) = self.requests.live.remove(&ticket) else {
            return Ok(None);
        };
        let verdict = if let Some((call, _)) = call {
            if self.engine.admits_reply(&cap).is_err() {
                return Ok(None);
            }
            let answer = self
                .data
                .parse(&mut self.store, &call.source, &call.args, outcome);
            let Some(verdict) = self.answer_call(cap, call, answer, None) else {
                return Ok(None);
            };
            verdict
        } else {
            let reply = match outcome {
                Outcome::Response(Response {
                    status,
                    headers,
                    body,
                }) => EngineReply::Response {
                    status,
                    headers,
                    body,
                },
                Outcome::Failed { kind, message } => EngineReply::Failed {
                    kind: match kind {
                        FailureKind::Network => exact_engine_api::FailureKind::Network,
                        FailureKind::Timeout => exact_engine_api::FailureKind::Timeout,
                        FailureKind::Refused => exact_engine_api::FailureKind::Refused,
                        _ => exact_engine_api::FailureKind::Status,
                    },
                    message,
                },
                other => return Err(format!("unsupported outcome: {other:?}")),
            };
            self.engine.deliver(&cap, reply)
        };
        self.refresh();
        if verdict == Verdict::Accepted {
            Ok(Some(()))
        } else {
            Err(format!("{verdict:?}"))
        }
    }
}
