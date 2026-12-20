//! Bind the native operation to the session that requested it.
use super::{Answers, Batch, CoreEngine, Request, Runtime, Ticket};
use crate::app_modules::Nested;
use exact_js_ibex::actor::session;
use std::sync::mpsc;

#[cfg(feature = "data-actor")]
type Shared = session::Shared<Ticket>;
#[cfg(not(feature = "data-actor"))]
type Shared = std::convert::Infallible;
pub(super) type Dispatch = session::Dispatch<Ticket, Shared>;
pub(super) type Completion = session::Completion<Shared>;

pub(super) fn bind(work: Dispatch, worker: mpsc::Sender<Request>) -> Nested<Ticket> {
    let ticket = work.capability.info().ticket;
    let id = work.request.id;
    Nested {
        capability: work.capability,
        request: work.request,
        complete: crate::app_modules::Completion {
            #[cfg(feature = "data-actor")]
            actor: work.actor.as_ref().map(|(_, lease, _)| lease.clone()),
            send: Box::new(move |result| {
                let done = Completion {
                    ticket,
                    id,
                    result,
                    actor: work.actor,
                };
                let _ = worker.send(Request::Complete(done));
            }),
        },
    }
}

pub(super) struct Jobs {
    #[cfg(feature = "data-actor")]
    pub(super) actor: session::Actor<CoreEngine>,
    local: session::Jobs<CoreEngine, Shared>,
}

impl Jobs {
    pub(super) fn new(
        dispatch: mpsc::Sender<Dispatch>,
        #[cfg(feature = "data-actor")] actor: session::Actor<CoreEngine>,
    ) -> Self {
        Self {
            #[cfg(feature = "data-actor")]
            actor,
            local: session::Jobs::new(dispatch),
        }
    }

    pub(super) fn start(
        &mut self,
        runtime: &mut Runtime,
        batch: Batch,
        #[cfg(feature = "data-actor")] lease: session::Lease,
    ) -> Answers {
        let mut answers = Vec::new();
        for call in batch {
            #[cfg(exact_mac_store)]
            if env!("EXACT_MAC_STORE_SOURCES")
                .lines()
                .any(|n| n == call.source)
            {
                answers.push((call.capability, runtime.call(&call.source, &call.args)));
                continue;
            }
            let Some(ibex) = runtime.ibex.as_ref().ok().and_then(|vm| vm.carrier()) else {
                answers.push((
                    call.capability,
                    Runtime::unavailable("app worker did not start"),
                ));
                continue;
            };
            #[cfg(feature = "data-actor")]
            if self.actor.name == call.source {
                answers.extend(self.actor.start(ibex, call, &lease, &self.local.dispatch));
                continue;
            }
            let job = ibex.start_local_call(&call.source, &call.args);
            answers.extend(self.local.resume(call.capability, job));
        }
        answers
    }

    pub(super) fn complete(&mut self, done: Completion) -> Answers {
        #[cfg(feature = "data-actor")]
        if let Some(actor) = done.actor {
            return self
                .actor
                .complete(actor, done.result, &self.local.dispatch);
        }
        self.local.complete(done)
    }
}
