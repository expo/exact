//! The declared requests of an account's windows, apart from pictures and streams
//! (LLP 1231.000 D24).
use super::*;
use exact_auth_door::DoorWork;
use exact_core_engine::{Capability, CoreEngine, HttpOwner};
use std::collections::VecDeque;
use std::thread::JoinHandle;

/// How many reads are on the wire at once. Writes go one at a time, in the order of the app.
/// All windows of a login count together.
const READS: usize = 4;

/// The write whose turn it is. The turn lasts from its first attempt to leave until the app has
/// its answer, through a 401, the renewal and the retry.
struct Turn {
    window: u64,
    write: Capability,
    out: bool,
}

/// A request that waits, and the window that hears the answer.
struct Waiting {
    work: DoorWork,
    hears: Hears,
}

/// Where a window hears what a thread has done for it.
#[derive(Clone)]
pub(super) struct Hears {
    pub(super) send: Sender<Answer>,
    pub(super) input: Sender<Action>,
}

impl Hears {
    fn wake(&self) {
        let _ = self.input.send(Action::Wake);
    }

    /// Run `work` on a thread, tell the window its answer, and then call `after`.
    pub(super) fn task(
        self,
        work: impl FnOnce() -> Answer + Send + 'static,
        after: impl FnOnce() + Send + 'static,
    ) -> JoinHandle<()> {
        std::thread::spawn(move || {
            if self.send.send(work()).is_ok() {
                self.wake();
            }
            after();
        })
    }
}

/// What one login has on the wire, and what waits for its turn with its token still sealed.
/// Work that waits when the person signs out or its window closes is never sent.
#[derive(Default)]
pub(super) struct Lanes {
    generation: u64,
    reads: usize,
    turn: Option<Turn>,
    waiting: VecDeque<Waiting>,
    /// The writes that have left and their windows, also those of an earlier login.
    writes: Vec<(u64, JoinHandle<()>)>,
    /// Hears when a closing window begins to wait for `writes`.
    #[cfg(test)]
    pub(super) finishes: Option<Sender<()>>,
}

impl Lanes {
    /// Begin again for a new login. What waited for the last one is never sent.
    pub(super) fn follow(&mut self, generation: u64) {
        if self.generation != generation {
            *self = Self {
                generation,
                writes: std::mem::take(&mut self.writes),
                ..Self::default()
            };
        }
    }

    /// The writes of `window` that have left, which end although it has closed.
    #[cfg(feature = "collection-windows")]
    pub(super) fn take_writes(&mut self, window: u64) -> Vec<JoinHandle<()>> {
        let writes = std::mem::take(&mut self.writes).into_iter();
        let (own, others): (Vec<_>, _) = writes.partition(|(of, _)| *of == window);
        self.writes = others;
        own.into_iter().map(|(_, write)| write).collect()
    }

    /// Whether a request waits that the next window to run can send.
    #[cfg(feature = "collection-windows")]
    pub(super) fn waits(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Let each write that has left end before the app does.
    pub(super) fn finish(self) {
        #[cfg(test)]
        self.finishes.iter().for_each(|test| test.send(()).unwrap());
        for (_, write) in self.writes {
            let _ = write.join();
        }
    }

    pub(super) fn push(&mut self, work: DoorWork, hears: Hears) {
        // The login can have changed since the door handed this out.
        if work.capability().generation() == self.generation {
            self.waiting.push_back(Waiting { work, hears });
        }
    }

    /// Whether `write` of `window` may leave: it has the turn, or the app has the answer to the one
    /// that had. `engine` finds the engine of a window that is open.
    fn may_write<'e>(
        &self,
        engine: impl FnOnce(u64) -> Option<&'e CoreEngine>,
        window: u64,
        write: &Capability,
    ) -> bool {
        self.turn.as_ref().is_none_or(|turn| {
            let same = turn.window == window && turn.write.ticket() == write.ticket();
            let owner = || engine(turn.window)?.http_owner(&turn.write);
            !turn.out && (same || owner().is_none())
        })
    }

    /// The reads and the writes of this login that are on the wire.
    #[cfg(test)]
    pub(super) fn out(&self) -> (usize, usize) {
        (self.reads, self.turn.iter().filter(|turn| turn.out).count())
    }

    #[cfg(test)]
    pub(super) fn waiting(&self) -> usize {
        self.waiting.len()
    }

    pub(super) fn landed(&mut self, capability: &DoorCapability, wrote: bool) {
        if capability.generation() != self.generation {
            return;
        }
        if wrote {
            self.turn.iter_mut().for_each(|turn| turn.out = false);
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
                .map(|request| agent.run(reads::allowed(agent, request, limit))),
            false => request
                .body(body)
                .map(|request| agent.run(reads::allowed(agent, request, limit))),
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

impl<'a, B: LeasedBackend + 'static, S: Seat<'a, B>> Session<'a, B, S> {
    pub(super) fn hears(&self) -> Hears {
        Hears {
            send: self.send.clone(),
            input: self.input.clone(),
        }
    }

    /// Send what has room, also for the other windows.
    pub(super) fn send_waiting(&mut self) {
        let mut lanes = std::mem::take(self.door.lanes());
        let mut kept = VecDeque::new();
        while let Some(Waiting { work, hears }) = lanes.waiting.pop_front() {
            let window = work.capability().window();
            let find = |id| self.door.engine_of(id).map(|engine| engine.engine());
            let engine = find(window);
            let (Some(engine), Some(capability)) = (engine, work.engine_capability()) else {
                continue;
            };
            // The app has cancelled it, or its page or its window has ended.
            let Some(owner) = engine.http_owner(capability) else {
                continue;
            };
            let wrote = matches!(owner, HttpOwner::Mutation(_));
            let room = match wrote {
                true => lanes.may_write(find, window, capability),
                false => lanes.reads < READS,
            };
            if !room {
                kept.push_back(Waiting { work, hears });
                continue;
            }
            let limit = engine.request_limit(capability);
            let turn = wrote.then(|| Turn {
                window,
                write: capability.clone(),
                out: false,
            });
            if let Some(why) = refusal(&work, &self.issuer) {
                // A busy store keeps the refusal from the app for now.
                lanes.turn = turn.or(lanes.turn);
                self.door.deliver(work.capability(), reads::refused(why));
                hears.wake();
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
            // The door hands out again what the store or a renewal holds up.
            use exact_engine_api::Verdict::{Delayed, Queued};
            if let (Some(turn), Ok(_) | Err(Delayed | Queued)) = (turn, &sent) {
                let out = sent.is_ok();
                lanes.turn = Some(Turn { out, ..turn });
            }
            match sent {
                // A busy store already has its own retry deadline.
                Err(Delayed) => {}
                // This can start a refresh or deliver a refusal.
                Err(_) => hears.wake(),
                Ok(outbound) => {
                    lanes.reads += usize::from(!wrote);
                    // A write makes one attempt on a connection of its own.
                    let agent = match wrote {
                        true => reads::agent(),
                        false => self.agent.clone(),
                    };
                    let after = self.door.when_landed(work.capability(), wrote);
                    let run = move || {
                        let reply = outbound.send(&agent).unwrap_or_else(reads::failure);
                        Answer::Reply(work.capability().clone(), wrote, reply)
                    };
                    let task = hears.task(run, after);
                    lanes.writes.retain(|(_, write)| !write.is_finished());
                    lanes.writes.extend(wrote.then_some((window, task)));
                }
            }
        }
        lanes.waiting = kept;
        *self.door.lanes() = lanes;
    }
}
