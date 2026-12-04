//! A native body read is its own continuation so a waiting socket never blocks the JS thread.
use crate::HostState;
use exact_runner::{
    response_body::{BodyDelivery, PullMode, ResponseBody},
    Dispatch, Outcome, Reply, Request, Work,
};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Sender};

struct BodyPull;
impl exact_runner::HostWork for BodyPull {}

struct Live {
    reader: ResponseBody,
    worker: Option<Sender<(PullMode, Reply)>>,
}

impl Live {
    // An open transport body reserves this worker before connecting, and the
    // reader keeps it charged until a read returns after an abort.
    fn worker(&mut self) -> std::io::Result<Sender<(PullMode, Reply)>> {
        if let Some(worker) = &self.worker {
            return Ok(worker.clone());
        }
        let (send, receive) = channel::<(PullMode, Reply)>();
        let reader = self.reader.clone();
        std::thread::Builder::new()
            .name("exact-fetch-body".into())
            .spawn(move || {
                while let Ok((mode, reply)) = receive.recv() {
                    let outcome = reader.read(mode);
                    // EOF or a failure ends the body. A later pull's reply is
                    // dropped unsent, which settles it aborted.
                    let more = matches!(
                        &outcome,
                        Outcome::FetchBody(BodyDelivery::Chunk(bytes)) if !bytes.is_empty()
                    );
                    reply.send(outcome);
                    if !more {
                        break;
                    }
                }
            })?;
        self.worker = Some(send.clone());
        Ok(send)
    }
}

#[derive(Default)]
pub(crate) struct Bodies {
    pub opening: Option<ResponseBody>,
    live: HashMap<u64, Live>,
    pulls: HashMap<u64, Pull>,
}
struct Pull {
    id: u64,
    mode: PullMode,
    claimed: bool,
}
impl Bodies {
    pub fn contains(&self, token: u64) -> bool {
        self.pulls.contains_key(&token)
    }
    pub fn close(&mut self, id: u64) {
        if let Some(body) = self.live.remove(&id) {
            body.reader.cancel();
        }
    }
    fn claim(&mut self, token: u64) -> Option<(u64, PullMode)> {
        let pull = self.pulls.get_mut(&token)?;
        if std::mem::replace(&mut pull.claimed, true) {
            return None;
        }
        Some((pull.id, pull.mode))
    }
    pub fn dispatch(&mut self, token: u64) -> Option<Dispatch> {
        let (id, mode) = self.claim(token)?;
        let worker = self.live.get_mut(&id).and_then(|body| body.worker().ok());
        Some(Dispatch::Run(Work::Later(Box::new(move |reply| {
            if let Some(worker) = worker {
                let _ = worker.send((mode, reply));
            }
        }))))
    }
    pub fn take(&mut self, token: u64) -> Option<Box<dyn FnOnce() -> Outcome + Send>> {
        let (id, mode) = self.claim(token)?;
        let body = self.live.get(&id).map(|body| body.reader.clone());
        Some(Box::new(move || match body {
            Some(reader) => reader.read(mode),
            None => Outcome::Failed {
                kind: exact_runner::FailureKind::Aborted,
                message: "response body was cancelled".into(),
            },
        }))
    }
    pub fn landed(&mut self, token: u64) {
        self.pulls.remove(&token);
    }
    pub fn discard(&mut self, token: u64) -> bool {
        if let Some(pull) = self.pulls.remove(&token) {
            self.close(pull.id);
            return true;
        }
        false
    }
}
impl Drop for Bodies {
    fn drop(&mut self) {
        for body in self.live.values() {
            body.reader.cancel();
        }
    }
}
pub(crate) fn door(
    state: &mut HostState,
    action: &str,
    arg: &str,
) -> Result<Option<String>, String> {
    if action == "open" {
        let body = state.bodies.opening.take().ok_or("missing response body")?;
        let id = state.next_key;
        state.next_key += 1;
        state.bodies.live.insert(
            id,
            Live {
                reader: body,
                worker: None,
            },
        );
        return Ok(Some(id.to_string()));
    }
    let id = arg.parse::<u64>().map_err(|_| "invalid response body")?;
    if action == "close" {
        state.bodies.close(id);
    } else {
        let (mode, action) = match action.strip_prefix("collect:") {
            Some(ticket) => (PullMode::Collect, ticket),
            None => (PullMode::Available, action),
        };
        let ticket = action
            .parse::<u64>()
            .map_err(|_| "invalid body read ticket")?;
        if !state.bodies.live.contains_key(&id) {
            return Err("response body is closed".into());
        }
        state.bodies.pulls.insert(
            ticket,
            Pull {
                id,
                mode,
                claimed: false,
            },
        );
        let mut request = Request::continuation::<BodyPull>(ticket).independent(mode.max_bytes());
        request.fetch_body_pull = true;
        state.requests.push((ticket, request));
    }
    Ok(None)
}
