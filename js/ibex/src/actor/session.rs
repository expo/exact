//! Keep caller capabilities on the native worker. Each provider operation
//! belongs to the instance, even when navigation revokes the first caller.
use super::{ActorInstance, ActorOperation, ActorTicket, IbexActorRuntime};
use crate::{IbexAppCarrier, LocalCall, LocalRequest};
use exact_engine_api::{Call, CallFailure, CallFailureKind, Engine, Reply};
use exact_js_api::{ActorIdentity, EngineConfig, ExecutionMode};
use std::collections::BTreeMap;
use std::sync::mpsc::Sender;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

type Answers<E> = Vec<(<E as Engine>::Capability, Reply)>;
type ProviderResult = Option<Result<Vec<u8>, String>>;

fn unavailable(message: &str) -> Reply {
    Reply::Called(Err(CallFailure::new(CallFailureKind::Unavailable, message)))
}

/// Retain only the epoch of outgoing actor calls. A reply can already be in
/// the receiver when the host resets navigation or another reply triggers a reset.
pub struct Issued {
    source: &'static str,
    epochs: BTreeMap<u64, u64>,
}

impl Issued {
    pub fn new(source: &'static str) -> Self {
        Self {
            source,
            epochs: BTreeMap::new(),
        }
    }

    pub fn record<E: Engine>(&mut self, calls: &[Call<E::Capability>], epoch: u64) {
        for call in calls.iter().filter(|c| c.source == self.source) {
            self.epochs.insert(E::info(&call.capability).ticket, epoch);
        }
    }

    pub fn settle(&mut self, ticket: u64, epoch: u64, reply: Reply) -> Reply {
        match self.epochs.remove(&ticket) {
            Some(issued) if issued != epoch => {
                unavailable(&format!("{}: [js:retired]", self.source))
            }
            _ => reply,
        }
    }
}

#[derive(Default, Clone)]
pub struct Scope {
    pub epoch: u64,
    generation: Arc<AtomicU64>,
}

impl Scope {
    pub fn advance(&mut self, epoch: u64) {
        self.invalidate();
        *self = Self {
            epoch,
            ..Self::default()
        };
    }

    pub fn invalidate(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
    }

    pub fn capture(&self) -> Lease {
        Lease(self.clone(), self.generation.load(Ordering::Acquire))
    }
}

#[derive(Clone)]
pub struct Lease(Scope, u64);

impl Lease {
    pub fn live(&self, epoch: u64) -> bool {
        self.0.epoch == epoch && self.current()
    }

    pub fn current(&self) -> bool {
        self.0.generation.load(Ordering::Acquire) == self.1
    }
}

/// A host with only ordinary sources uses the uninhabited type for A.
/// This keeps the request and completion as small as the ordinary operation.
pub struct Dispatch<C, A> {
    pub capability: C,
    pub request: LocalRequest,
    pub actor: Option<A>,
}

pub struct Completion<A> {
    pub actor: Option<A>,
    pub ticket: u64,
    pub id: u64,
    pub result: ProviderResult,
}

pub type Shared<C> = (ActorOperation, Lease, C);
type Provider<C> = Sender<Dispatch<C, Shared<C>>>;

/// Each ordinary async call owns its own realm. Only an actor operation
/// can complete more than one call.
pub struct Jobs<E: Engine, A> {
    pub dispatch: Sender<Dispatch<E::Capability, A>>,
    live: BTreeMap<u64, (E::Capability, LocalCall)>,
}

impl<E: Engine, A> Jobs<E, A> {
    pub fn new(dispatch: Sender<Dispatch<E::Capability, A>>) -> Self {
        Self {
            dispatch,
            live: BTreeMap::new(),
        }
    }

    pub fn complete(&mut self, done: Completion<A>) -> Answers<E> {
        let Some((capability, mut job)) = self.live.remove(&done.ticket) else {
            return Vec::new();
        };
        if done
            .result
            .is_some_and(|result| job.complete(done.id, result).is_ok())
        {
            self.resume(capability, job).into_iter().collect()
        } else {
            vec![(capability, unavailable("module call retired"))]
        }
    }

    pub fn resume(
        &mut self,
        capability: E::Capability,
        mut job: LocalCall,
    ) -> Option<(E::Capability, Reply)> {
        if let Some(reply) = job.take_reply() {
            return Some((capability, reply));
        }
        for request in job.take_requests() {
            let work = Dispatch {
                actor: None,
                capability: capability.clone(),
                request,
            };
            if self.dispatch.send(work).is_err() {
                return Some((capability, unavailable("module worker closed")));
            }
        }
        self.live
            .insert(E::info(&capability).ticket, (capability, job));
        None
    }
}

/// One declared source in a session. No VM is allocated until the first call.
pub struct Actor<E: Engine> {
    pub name: &'static str,
    scope: Scope,
    pub vm: IbexActorRuntime,
    digest: [u8; 32],
    calls: BTreeMap<u64, (ActorTicket, E::Capability)>,
}

impl<E: Engine> Actor<E> {
    pub fn new(name: &'static str, scope: Scope, bytes: &[u8]) -> Result<Self, String> {
        let vm = IbexActorRuntime::new(
            EngineConfig::default(),
            scope.epoch,
            ExecutionMode::StatefulActor,
            [],
        )
        .map_err(|e| e.to_string())?;
        Ok(Self {
            name,
            scope,
            vm,
            digest: exact_data_crypto::digest(exact_data_crypto::Sha::Sha256, bytes)
                .try_into()
                .map_err(|_| "invalid bytecode digest")?,
            calls: BTreeMap::new(),
        })
    }

    pub fn reset(&mut self, scope: Scope) -> Answers<E> {
        self.vm.retire();
        self.scope = scope;
        self.answers()
    }

    pub fn start(
        &mut self,
        app: &IbexAppCarrier,
        call: Call<E::Capability>,
        lease: &Lease,
        dispatch: &Provider<E::Capability>,
    ) -> Answers<E> {
        let cap = call.capability;
        if !lease.current() || !Arc::ptr_eq(&lease.0.generation, &self.scope.generation) {
            return vec![(cap, unavailable(&format!("{}: [js:retired]", self.name)))];
        }
        let info = E::info(&cap);
        self.vm.bind(ActorIdentity {
            session: info.session,
            account_partition_epoch: self.scope.epoch,
            bytecode_digest: self.digest,
            runtime_generation: info.generation,
        });
        let token = self.vm.instance();
        let result = self.vm.start_local_call(&token, app, self.name, &call.args);
        match result {
            Ok(ticket) => {
                self.calls.insert(ticket.id, (ticket, cap.clone()));
            }
            Err(error) => {
                let mut answers = self.drain(token, cap.clone(), lease, dispatch);
                answers.push((cap, Reply::Called(Err(error.to_call_failure(self.name)))));
                return answers;
            }
        }
        self.drain(token, cap, lease, dispatch)
    }

    pub fn complete(
        &mut self,
        (op, lease, cap): Shared<E::Capability>,
        result: ProviderResult,
        dispatch: &Provider<E::Capability>,
    ) -> Answers<E> {
        if !lease.current() {
            return vec![];
        }
        let token = self.vm.instance();
        self.vm.complete(
            &op,
            result.unwrap_or_else(|| Err("module operation cancelled".into())),
        );
        self.drain(token, cap, &lease, dispatch)
    }

    fn drain(
        &mut self,
        token: ActorInstance,
        cap: E::Capability,
        lease: &Lease,
        dispatch: &Provider<E::Capability>,
    ) -> Answers<E> {
        for (op, request) in self.vm.take_requests() {
            if dispatch
                .send(Dispatch {
                    capability: cap.clone(),
                    request,
                    actor: Some((op, lease.clone(), cap.clone())),
                })
                .is_err()
            {
                self.vm.retire();
                break;
            }
        }
        if self.vm.instance() != token {
            self.scope.invalidate();
        }
        self.answers()
    }

    pub fn answers(&mut self) -> Answers<E> {
        for (instance, error) in self.vm.take_diagnostics() {
            eprintln!("{} {:?}: {error}", self.name, instance.identity());
        }
        let mut answers = Vec::new();
        for (ticket, reply) in self.vm.take_replies() {
            let accepted = self.calls.entry(ticket.id);
            if let std::collections::btree_map::Entry::Occupied(entry) = accepted {
                if entry.get().0 == ticket {
                    answers.push((entry.remove().1, reply));
                    continue;
                }
            }
            self.scope.invalidate();
            self.vm.retire();
            self.vm.take_replies();
            let failure = unavailable(&format!("{}: invalid actor ticket", self.name));
            answers.extend(
                std::mem::take(&mut self.calls)
                    .into_values()
                    .map(|(_, cap)| (cap, failure.clone())),
            );
            break;
        }
        answers
    }
}
