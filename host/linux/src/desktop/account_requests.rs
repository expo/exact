//! The declared requests of an account's window, apart from pictures and streams
//! (LLP 1231.000 D24).
use super::*;
use exact_auth_door::DoorWork;
use exact_core_engine::HttpOwner;
use std::collections::VecDeque;

/// How many reads are on the wire at once. Writes go one at a time, in the order of the app.
const READS: usize = 4;

/// What one login has on the wire, and what waits for its turn with its token still sealed.
/// Work that waits when the person signs out is never sent.
#[derive(Default)]
pub(super) struct Lanes {
    generation: u64,
    reads: usize,
    writing: bool,
    waiting: VecDeque<DoorWork>,
    /// The writes that have left, also those of an earlier login.
    writes: Vec<std::thread::JoinHandle<()>>,
}

impl Lanes {
    fn follow(&mut self, generation: u64) {
        if self.generation != generation {
            *self = Self {
                generation,
                writes: std::mem::take(&mut self.writes),
                ..Self::default()
            };
        }
    }

    /// Let each write that has left end before the app does.
    pub(super) fn finish(self) {
        for write in self.writes {
            let _ = write.join();
        }
    }

    pub(super) fn push(&mut self, work: DoorWork) {
        self.waiting.push_back(work);
    }

    fn has_room(&self, writes: bool) -> bool {
        if writes {
            !self.writing
        } else {
            self.reads < READS
        }
    }

    pub(super) fn landed(&mut self, capability: &DoorCapability, wrote: bool) {
        if capability.generation() != self.generation {
            return;
        }
        if wrote {
            self.writing = false;
        } else {
            self.reads -= 1;
        }
    }
}

/// A request on its way to its thread.
struct Outbound {
    request: ureq::http::request::Builder,
    body: Vec<u8>,
    limit: Option<u32>,
}

impl Outbound {
    fn send(self, agent: &ureq::Agent) -> Result<Reply, ureq::Error> {
        let Self {
            request,
            body,
            limit,
        } = self;
        let reads = request.method_ref() == Some(&ureq::http::Method::GET);
        let sent = match reads {
            true => request
                .body(())
                .map(|request| agent.run(reads::within(agent, request, limit))),
            false => request
                .body(body)
                .map(|request| agent.run(reads::within(agent, request, limit))),
        };
        match sent {
            Ok(reply) => reply.and_then(reads::response),
            Err(_) => Ok(reads::unsent("the request cannot be sent")),
        }
    }
}

/// Why `work` may not leave. A parameter can have made another address than the declared one.
fn refusal(work: &DoorWork, issuer: &str) -> Option<&'static str> {
    if work.url().len() > 8192 || !api::read_url(work.url()) {
        return Some("a request needs its declared address");
    }
    if work.body().len() > 1024 * 1024 || work.method() == "GET" && !work.body().is_empty() {
        return Some("a request sends at most 1 MiB, and a GET sends no body");
    }
    may_sign(work, issuer)
}

/// Why the token may not go to the address of `work`.
pub(super) fn may_sign(work: &DoorWork, issuer: &str) -> Option<&'static str> {
    (work.sealed() && !api::account::at_issuer(issuer, work.url()))
        .then_some("auth.secret goes only to the declared issuer")
}

impl<B: LeasedBackend + 'static> Session<'_, B> {
    /// Hand over what has room. True means the door has more to hand out.
    pub(super) fn send_waiting(&mut self) -> bool {
        self.lanes.follow(self.door.generation());
        let mut again = false;
        let mut kept = VecDeque::new();
        while let Some(work) = self.lanes.waiting.pop_front() {
            let engine = self.door.engine_ref().map(|engine| engine.engine());
            let owner = match (engine, work.engine_capability()) {
                (Some(engine), Some(capability)) => engine.http_owner(capability),
                _ => None,
            };
            // The app has cancelled it, or its page has ended.
            let Some(owner) = owner else { continue };
            let wrote = matches!(owner, HttpOwner::Mutation(_));
            if !self.lanes.has_room(wrote) {
                kept.push_back(work);
                continue;
            }
            let (HttpOwner::Resource(name) | HttpOwner::Mutation(name)) = owner;
            let engine = engine.expect("the engine named the owner");
            let asks = api::account::asks_profile(engine.plan(), name);
            let limit = engine.request_limit(work.engine_capability().unwrap());
            if let Some(why) = refusal(&work, &self.issuer) {
                self.door.deliver(work.capability(), reads::refused(why));
                again = true;
                continue;
            }
            let sent = self.door.dispatch(&work, |out| {
                let mut request = ureq::http::Request::builder()
                    .method(out.method)
                    .uri(out.url);
                for (name, value) in out.headers {
                    request = request.header(name, value);
                }
                Outbound {
                    request,
                    body: out.body.to_vec(),
                    limit,
                }
            });
            match sent {
                // The door hands it out again.
                Err(exact_engine_api::Verdict::Delayed) => {}
                Err(_) => again = true,
                Ok(outbound) => {
                    if wrote {
                        self.lanes.writing = true;
                    } else {
                        self.lanes.reads += 1;
                    }
                    let subject = asks.then(|| self.door.snapshot().subject.clone());
                    // A write makes one attempt on a connection of its own.
                    let agent = match wrote {
                        true => reads::agent(),
                        false => self.agent.clone(),
                    };
                    let task = self.task(move || {
                        let reply = outbound.send(&agent).unwrap_or_else(reads::failure);
                        let reply = match subject {
                            Some(subject) => profile(reply, &subject),
                            None => reply,
                        };
                        Answer::Reply(work.capability().clone(), wrote, reply)
                    });
                    self.lanes.writes.retain(|write| !write.is_finished());
                    self.lanes.writes.extend(wrote.then_some(task));
                }
            }
        }
        self.lanes.waiting = kept;
        again
    }
}
