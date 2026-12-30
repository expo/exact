//! A fetch resumes on the login worker. Only the account door can turn a
//! checked hop into a request and retry it after a refresh.
use super::*;
use exact_js_api::ExecutionMode;
use exact_js_ibex::actor::{http::FetchReply, ActorTicket};
use exact_js_ibex::{IbexActorRuntime, JsHttpTransport};
use exact_service_http::{CarrierError, HttpRequest, HttpResponse, HttpTransport};
use std::io::{Cursor, Read};
use std::net::{IpAddr, ToSocketAddrs};

struct Transport(Option<(Weak<Inbox>, DoorCapability)>);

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
        let (inbox, capability) = self.0.as_ref().ok_or_else(stopped)?;
        let queue = inbox.upgrade().ok_or_else(stopped)?;
        let (send, receive) = mpsc::channel();
        queue.owe();
        queue.push(Completion::Fetch(
            capability.clone(),
            Box::new(req.clone()),
            ip,
            send,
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
}

impl Actor {
    pub(super) fn reset(&mut self) {
        self.vm = None;
        for (_, job) in self.pending.drain(..) {
            job.finish(failure("An account dataActor must return one result. Await only fetch from exact:http and leave no timers running."));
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
        match vm.start_local_call(&vm.instance(), carrier, &call.source, &call.args) {
            Ok(ticket) => {
                self.pending.push((ticket.clone(), job));
                self.drain(ticket, worker);
            }
            Err(error) => {
                let reply = Reply::Called(Err(error.to_call_failure(&call.source)));
                job.finish(reply);
            }
        }
    }

    pub(super) fn resume(
        &mut self,
        reply: FetchReply,
        ticket: ActorTicket,
        worker: &Weak<mpsc::Sender<Work>>,
    ) {
        if let Some(vm) = self
            .vm
            .as_mut()
            .filter(|vm| vm.instance() == ticket.instance)
        {
            vm.complete_fetch(reply);
            self.drain(ticket, worker);
        }
    }

    fn drain(&mut self, ticket: ActorTicket, worker: &Weak<mpsc::Sender<Work>>) {
        let vm = self.vm.as_mut().unwrap();
        if vm.next_timer_ms().is_some()
            || !vm.take_requests().is_empty()
            || !vm.take_sockets().is_empty()
            || !vm.take_reads().is_empty()
        {
            return self.reset();
        }
        let replies = vm.take_replies();
        while let Some(fetch) = vm.take_fetch() {
            let Some((_, job)) = self.pending.iter().find(|(id, _)| *id == ticket) else {
                return self.reset();
            };
            if replies.iter().any(|(id, _)| *id == ticket) {
                return self.reset();
            }
            let ticket = ticket.clone();
            let sender = worker.clone();
            let transport = Transport(Some((
                job.reply.clone(),
                job.call.as_ref().unwrap().capability.clone(),
            )));
            if std::thread::Builder::new()
                .spawn(move || {
                    let reply = fetch.send(Arc::new(transport));
                    if let Some(sender) = sender.upgrade() {
                        let _ = sender.send(Work::Fetched(reply, ticket));
                    }
                })
                .is_err()
            {
                return self.reset();
            }
        }
        for (ticket, reply) in replies {
            if matches!(&reply, Reply::Called(Err(error)) if error.message.starts_with("[js:unsettled-microtask]"))
            {
                return self.reset();
            }
            if let Some(index) = self.pending.iter().position(|(id, _)| *id == ticket) {
                self.pending.swap_remove(index).1.finish(reply);
            }
        }
    }
}
