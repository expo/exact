//! A login owns its provider work, even when navigation revokes the caller.
use super::{modules::Dispatch, Answers, Call, CoreEngine, Engine, Reply, Runtime, Ticket};
use exact_js_api::{ActorIdentity, EngineConfig, ExecutionMode};
use exact_js_ibex::{
    actor::{ActorOperation, ActorTicket},
    IbexActorRuntime, IbexAppCarrier,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    mpsc, Arc,
};

#[derive(Default, Clone)]
pub(crate) struct Login {
    pub(super) epoch: u64,
    generation: Arc<AtomicU64>,
}

impl Login {
    pub(super) fn advance(&mut self, epoch: u64) {
        self.invalidate();
        *self = Self {
            epoch,
            ..Self::default()
        };
    }

    pub(super) fn invalidate(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
    }

    pub(super) fn capture(&self) -> Lease {
        Lease(self.clone(), self.generation.load(Ordering::Acquire))
    }
}

#[derive(Clone)]
pub(crate) struct Lease(Login, u64);

impl Lease {
    pub(crate) fn live(&self, engine: &CoreEngine) -> bool {
        self.0.epoch == engine.current_auth_epoch() && self.current()
    }

    pub(super) fn current(&self) -> bool {
        self.0.generation.load(Ordering::Acquire) == self.1
    }
}

pub(super) struct Actor {
    pub name: &'static str,
    pub login: Login,
    pub vm: IbexActorRuntime,
    digest: [u8; 32],
    calls: BTreeMap<u64, (ActorTicket, Ticket)>,
}

impl Actor {
    pub fn new(name: &'static str, login: Login, bytes: &[u8]) -> Result<Self, String> {
        let vm = IbexActorRuntime::new(
            EngineConfig::default(),
            login.epoch,
            ExecutionMode::StatefulActor,
            [],
        )
        .map_err(|e| e.to_string())?;
        Ok(Self {
            name,
            login,
            vm,
            digest: Sha256::digest(bytes).into(),
            calls: BTreeMap::new(),
        })
    }

    pub fn reset(&mut self, login: Login) -> Answers {
        self.vm.retire();
        self.login = login;
        self.answers()
    }

    pub fn start(
        &mut self,
        app: &IbexAppCarrier,
        call: Call<Ticket>,
        lease: &Lease,
        dispatch: &mpsc::Sender<Dispatch>,
    ) -> Answers {
        let cap = call.capability;
        if !lease.current() || !Arc::ptr_eq(&lease.0.generation, &self.login.generation) {
            return vec![(
                cap,
                Runtime::unavailable(&format!("{}: [js:retired]", self.name)),
            )];
        }
        let info = CoreEngine::info(&cap);
        self.vm.bind(ActorIdentity {
            session: info.session,
            account_partition_epoch: self.login.epoch,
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
                let mut answers = self.answers();
                answers.push((cap, Reply::Called(Err(error.to_call_failure(self.name)))));
                if self.vm.instance() != token {
                    self.login.invalidate();
                }
                return answers;
            }
        }
        self.drain(token, cap, lease, dispatch)
    }

    pub fn complete(
        &mut self,
        (op, lease, cap): (ActorOperation, Lease, Ticket),
        result: Option<Result<Vec<u8>, String>>,
        dispatch: &mpsc::Sender<Dispatch>,
    ) -> Answers {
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
        token: exact_js_ibex::actor::ActorInstance,
        cap: Ticket,
        lease: &Lease,
        dispatch: &mpsc::Sender<Dispatch>,
    ) -> Answers {
        for (op, request) in self.vm.take_requests() {
            if dispatch
                .send(Dispatch {
                    capability: cap.clone(),
                    request,
                    actor: Some((op, lease.clone())),
                })
                .is_err()
            {
                self.vm.retire();
                break;
            }
        }
        if self.vm.instance() != token {
            self.login.invalidate();
        }
        self.answers()
    }

    pub fn answers(&mut self) -> Answers {
        for (instance, error) in self.vm.take_diagnostics() {
            eprintln!("{} {:?}: {error}", self.name, instance.identity());
        }
        self.vm
            .take_replies()
            .into_iter()
            .map(|(ticket, reply)| {
                let (accepted, cap) = self
                    .calls
                    .remove(&ticket.id)
                    .expect("accepted actor ticket");
                assert_eq!(accepted, ticket);
                (cap, reply)
            })
            .collect()
    }
}
