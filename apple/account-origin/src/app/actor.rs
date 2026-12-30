//! A fetch resumes on the login worker. Only the account door can turn a
//! checked hop into a request and retry it after a refresh.
use super::*;
use exact_js_api::ExecutionMode;
use exact_js_ibex::actor::ActorRead;
use exact_js_ibex::{IbexActorRuntime, JsHttpTransport};
use exact_service_http::{CarrierError, HttpRequest, HttpResponse, HttpTransport};
use std::io::{Cursor, Read};
use std::net::{IpAddr, ToSocketAddrs};

struct Transport(Option<(Weak<Inbox>, DoorCapability, Weak<()>)>);

impl JsHttpTransport for Transport {}

impl HttpTransport for Transport {
    fn resolve_ips(&self, host: &str) -> Result<Vec<IpAddr>, String> {
        if self.0.is_none() {
            return Err("Use fetch in a source listed in dataActor.sources".into());
        }
        (host.trim_matches(['[', ']']), 0)
            .to_socket_addrs()
            .map(|addrs| addrs.map(|a| a.ip()).collect())
            .map_err(|e| e.to_string())
    }

    fn send_hop(
        &self,
        req: &HttpRequest,
        ip: IpAddr,
        reserve: &mut dyn FnMut(usize) -> Result<(), CarrierError>,
    ) -> Result<HttpResponse<Box<dyn Read>>, CarrierError> {
        let stopped = || CarrierError::Transport("Account request cancelled".into());
        let (inbox, capability, owner) = self.0.as_ref().ok_or_else(stopped)?;
        if owner.strong_count() == 0 {
            return Err(stopped());
        }
        let queue = inbox.upgrade().ok_or_else(stopped)?;
        let (send, receive) = mpsc::channel();
        queue.owe();
        queue.push(Completion::Fetch(
            capability.clone(),
            Box::new(req.clone()),
            exact_auth_door::ActorFetch {
                peer: std::net::SocketAddr::new(ip, req.origin.port),
                answer: send,
                owner: owner.clone(),
            },
        ));
        drop(queue);
        match receive.recv() {
            Ok(Reply::Response {
                status,
                headers,
                body,
            }) => {
                reserve(
                    3 + headers
                        .iter()
                        .map(|(k, v)| k.len() + v.len())
                        .sum::<usize>(),
                )?;
                Ok(HttpResponse {
                    status,
                    headers,
                    body: Box::new(Cursor::new(body)),
                })
            }
            Ok(Reply::Failed { message, .. }) => Err(CarrierError::Transport(message)),
            _ => Err(stopped()),
        }
    }
}

pub(super) fn install(carrier: IbexAppCarrier) -> Result<IbexAppCarrier, String> {
    carrier.with_http_transport(Arc::new(Transport(None)))
}

#[derive(Default)]
pub(super) struct Actor {
    vm: Option<IbexActorRuntime>,
    pending: Vec<(ActorTicket, Job)>,
    owner: Arc<()>,
    #[cfg(feature = "account-sockets")]
    pub(super) sockets: sockets::Connections,
    ran_timer: bool,
    caller: Option<(Weak<Inbox>, DoorCapability)>,
}

impl Actor {
    pub(super) fn next(&mut self, receiver: &mpsc::Receiver<Work>) -> Option<Work> {
        // Alternate while both queues have work. A zero timeout still prefers
        // an already queued message, and a busy feed can keep one waiting.
        let ran_timer = std::mem::take(&mut self.ran_timer);
        let Some(wait) = self.vm.as_ref().and_then(IbexActorRuntime::next_timer_ms) else {
            return receiver.recv().ok();
        };
        if wait > 0. || ran_timer {
            match receiver.recv_timeout(std::time::Duration::from_secs_f64(wait / 1000.)) {
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                event => return event.ok(),
            }
        }
        self.ran_timer = true;
        Some(Work::Timer)
    }

    fn reset(&mut self) {
        self.owner = Arc::default();
        self.caller = None;
        #[cfg(feature = "account-sockets")]
        self.sockets.clear();
        if let Some(mut vm) = self.vm.take() {
            vm.retire();
        }
        for (_, job) in self.pending.drain(..) {
            let source = &job.call.as_ref().unwrap().source;
            let reply = failure(&format!("{source}: [js:retired]"));
            job.finish(reply);
        }
    }

    pub(super) fn start(
        &mut self,
        carrier: &IbexAppCarrier,
        job: Job,
        worker: &Weak<mpsc::Sender<Work>>,
    ) {
        let call = job.call.as_ref().unwrap();
        let vm = match &mut self.vm {
            Some(vm) => vm,
            None => match IbexActorRuntime::new(
                Default::default(),
                call.capability.login(),
                ExecutionMode::StatefulActor,
                [],
            ) {
                Ok(mut vm) => {
                    vm.enable_http();
                    self.vm.insert(vm)
                }
                Err(error) => {
                    let reply = Reply::Called(Err(error.to_call_failure(&call.source)));
                    return job.finish(reply);
                }
            },
        };
        self.caller = Some((job.reply.clone(), call.capability.clone()));
        let instance = vm.instance();
        match vm.start_local_call(&instance, carrier, &call.source, &call.args) {
            Ok(ticket) => {
                self.pending.push((ticket, job));
                self.drain(instance, worker);
            }
            Err(error) => {
                if vm.instance() != instance {
                    self.reset();
                }
                let reply = Reply::Called(Err(error.to_call_failure(&call.source)));
                job.finish(reply);
            }
        }
    }

    pub(super) fn turn(&mut self, event: Work, worker: &Weak<mpsc::Sender<Work>>) {
        let Some(vm) = &mut self.vm else { return };
        let instance = vm.instance();
        match event {
            Work::Reset => return self.reset(),
            Work::Timer => {
                if vm.run_timer().is_none() {
                    return;
                }
            }
            #[cfg(feature = "account-sockets")]
            Work::Socket(issued, id, event) if issued == instance => {
                self.sockets.hear(vm, id, event);
            }
            Work::Fetched(reply, issued) if issued == instance => vm.complete_fetch(reply),
            Work::Pull(ticket, more) if ticket.instance == instance => {
                vm.resume_read(&ticket, !more);
                if !more {
                    if let Some(i) = self.pending.iter().position(|(id, _)| *id == ticket) {
                        self.pending
                            .swap_remove(i)
                            .1
                            .finish(failure("Actor read cancelled"));
                    }
                }
            }
            _ => return,
        }
        self.drain(instance, worker);
    }

    fn drain(&mut self, instance: ActorInstance, worker: &Weak<mpsc::Sender<Work>>) {
        let vm = self.vm.as_mut().unwrap();
        if vm.instance() != instance {
            self.owner = Arc::default();
            #[cfg(feature = "account-sockets")]
            self.sockets.clear();
        }
        #[cfg(feature = "account-sockets")]
        self.sockets
            .drain(vm, self.caller.as_ref().unwrap(), worker);
        if !vm.take_requests().is_empty() || !vm.take_sockets().is_empty() {
            return self.reset();
        }
        for (_, error) in vm.take_diagnostics() {
            eprintln!("dataActor: {error}");
        }
        while let Some(fetch) = vm.take_fetch() {
            // A timer or a shared promise can issue a request after its caller has returned.
            let (inbox, cap) = self.caller.clone().unwrap();
            let transport = Transport(Some((inbox, cap, Arc::downgrade(&self.owner))));
            let sender = worker.clone();
            let issued = instance.clone();
            if std::thread::Builder::new()
                .spawn(move || {
                    let reply = fetch.send(Arc::new(transport));
                    if let Some(sender) = sender.upgrade() {
                        let _ = sender.send(Work::Fetched(reply, issued));
                    }
                })
                .is_err()
            {
                return self.reset();
            }
        }
        for (ticket, read) in vm.take_reads() {
            use exact_auth_door::ActorRead as Step;
            let Some(i) = self.pending.iter().position(|(id, _)| *id == ticket) else {
                continue;
            };
            let job = &mut self.pending[i].1;
            let Some(queue) = job.queue() else { continue };
            let cap = job.call.as_ref().unwrap().capability.clone();
            let step = match read {
                ActorRead::Open => {
                    queue.owe();
                    Step::Open
                }
                ActorRead::Value(bytes) => {
                    job.sequence += 1;
                    Step::Value(job.sequence, bytes)
                }
                ActorRead::End => {
                    self.pending.swap_remove(i).1.call.take();
                    Step::End
                }
            };
            queue.push(Completion::Read(cap, ticket, step));
        }
        for (ticket, reply) in vm.take_replies() {
            if let Some(index) = self.pending.iter().position(|(id, _)| *id == ticket) {
                self.pending.swap_remove(index).1.finish(reply);
            }
        }
    }
}

impl Drop for Actor {
    fn drop(&mut self) {
        self.reset();
    }
}

#[cfg(all(test, feature = "account-sockets"))]
#[test]
fn due_timers_and_queued_socket_events_both_get_turns() {
    use exact_js_ibex::actor::sockets::{SocketEvent, SocketMessage};
    use exact_plan::{builder::PlanBuilder, TypeKind, Value};
    let mut plan = PlanBuilder::new(0, 0);
    let number = plan.primitive(TypeKind::Number);
    plan.source("start", &[], number);
    let code = exact_js_ibex_compile::compile_module(
        "app.ts",
        r#"
export function start() {
  for (let i = 0; i < 2; i++) __exact_turn_host("@actor.set", 0, false, () => {});
  return 0;
}
export function __exactLocalPump() { return false; }
"#,
    )
    .unwrap();
    let carrier =
        IbexAppCarrier::from_plan(plan.finish().unwrap(), code.bytes, Default::default()).unwrap();
    let mut actor = Actor::default();
    let mut vm =
        IbexActorRuntime::new(Default::default(), 1, ExecutionMode::StatefulActor, []).unwrap();
    vm.drive_timers(0.);
    let instance = vm.instance();
    vm.start_local_call(
        &instance,
        &carrier,
        "start",
        &Value::list(vec![]).to_bytes(),
    )
    .unwrap();
    assert_eq!(vm.next_timer_ms(), Some(0.));
    actor.vm = Some(vm);
    let (send, receive) = mpsc::channel();
    for _ in 0..8 {
        let message = SocketEvent::Message(SocketMessage::Text("update".into()));
        send.send(Work::Socket(instance.clone(), 1, message))
            .unwrap();
    }
    let mut timers = 0;
    for turn in 1..=4 {
        if matches!(actor.next(&receive), Some(Work::Timer)) {
            actor.vm.as_mut().unwrap().run_timer().unwrap();
            timers += 1;
        }
        if turn % 2 == 0 {
            assert_eq!(timers, turn / 2);
        }
    }
}
