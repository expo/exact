//! The server's side of the actor's WebSockets, which `answer socket` steps play on the clock of
//! the test.
mod convex;
use super::Faults;
use crate::request_json::{matches_request, parse_expected};
use contract_syntax::{SocketAnswer, SocketCheck, Span, StreamEvent};
use convex::Deployment;
use exact_js_ibex::actor::sockets::{SocketEvent, SocketMessage, SocketRequest};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

pub(crate) struct Schedule {
    pub events: Vec<(u32, StreamEvent)>,
    pub code: u16,
    pub deployment: Option<String>,
}

/// The `answer socket` steps so far, and what the app sent.
#[derive(Default)]
pub(crate) struct Servers {
    deployments: BTreeMap<String, Deployment>,
    schedules: BTreeMap<String, Arc<Schedule>>,
    /// Each message, after the address of its socket.
    pub(crate) sent: Vec<(String, SocketMessage)>,
}

impl Servers {
    pub fn arm(&mut self, prefix: &str, answer: &SocketAnswer, at: Span) -> Result<(), String> {
        let schedule = match answer {
            SocketAnswer::Schedule { events, code } => {
                if self.deployments.contains_key(prefix) {
                    return Err(
                        "Use a different prefix for a fixed schedule and a Convex deployment"
                            .into(),
                    );
                }
                Schedule {
                    events: events.clone(),
                    code: *code,
                    deployment: None,
                }
            }
            SocketAnswer::Convex(json) => {
                if let Some(server) = self.deployments.get_mut(prefix) {
                    return server.change(json, at);
                }
                if self.schedules.contains_key(prefix) {
                    return Err("Declare the Convex deployment before opening its sockets".into());
                }
                self.deployments
                    .insert(prefix.into(), Deployment::new(json, at)?);
                Schedule {
                    events: Vec::new(),
                    code: 1000,
                    deployment: Some(prefix.into()),
                }
            }
        };
        self.schedules.insert(prefix.into(), Arc::new(schedule));
        Ok(())
    }

    pub fn unmet(&self) -> impl Iterator<Item = (Span, String)> + '_ {
        self.deployments.values().filter_map(Deployment::unmet)
    }

    pub fn reset(&mut self) {
        for server in self.deployments.values_mut() {
            server.reset();
        }
    }

    pub fn open(&mut self, id: u64, url: &str) -> Option<Arc<Schedule>> {
        let schedule = self.schedule(url)?.clone();
        if let Some(name) = &schedule.deployment {
            self.deployments.get_mut(name)?.open(id);
        }
        Some(schedule)
    }

    pub fn close(&mut self, id: u64) {
        for server in self.deployments.values_mut() {
            server.close(id);
        }
    }

    pub fn send(&mut self, id: u64, message: &SocketMessage) -> Result<(), String> {
        let Some(server) = self.deployments.values_mut().find(|s| s.connected(id)) else {
            return Ok(());
        };
        let SocketMessage::Text(text) = message else {
            return Err("Convex expects a text frame".into());
        };
        server.send(id, text)
    }

    pub fn replies(&mut self) -> impl Iterator<Item = (u64, Option<String>)> + '_ {
        self.deployments
            .values_mut()
            .flat_map(|server| server.out.drain(..))
    }

    pub(crate) fn schedule(&self, url: &str) -> Option<&Arc<Schedule>> {
        let matching = self.schedules.iter().filter(|(p, _)| url.starts_with(*p));
        matching.max_by_key(|(p, _)| p.len()).map(|(_, s)| s)
    }

    pub(crate) fn record_sent(&mut self, url: String, message: SocketMessage) {
        self.sent.push((url, message));
    }

    /// Why the messages under `prefix` are not what the step expects.
    pub fn mismatch(&self, prefix: &str, check: &SocketCheck) -> Result<Option<String>, String> {
        let mut sent = self.sent.iter().filter(|(url, _)| url.starts_with(prefix));
        if let SocketCheck::Times(times) = check {
            let count = sent.count();
            return Ok((count != *times as usize)
                .then(|| format!("expected {times} messages to {prefix:?}, got {count}")));
        }
        let last = sent.next_back().map(|(_, message)| message);
        let (matches, expected) = match (check, last) {
            (SocketCheck::Json(json), Some(SocketMessage::Text(text))) => {
                let body = [Default::default()].map(|(m, u)| (m, u, text.clone().into_bytes()));
                (
                    matches_request("", "", parse_expected(Some(json))?.as_ref(), &body)?,
                    json,
                )
            }
            (SocketCheck::Text(expected), Some(SocketMessage::Text(text))) => {
                (text == expected, expected)
            }
            (SocketCheck::Json(expected) | SocketCheck::Text(expected), _) => (false, expected),
            (SocketCheck::Times(_), _) => unreachable!("counted above"),
        };
        let got = match last {
            None => "the app sent none".into(),
            Some(SocketMessage::Text(text)) => format!("the last one was {text}"),
            Some(SocketMessage::Binary(bytes)) => format!("the last one had {} bytes", bytes.len()),
        };
        Ok((!matches).then(|| format!("expected the message {expected} to {prefix:?}, but {got}")))
    }
}

struct Connection {
    url: String,
    schedule: Arc<Schedule>,
    start: f64,
    next: usize,
}

/// The connections that one actor can open while the clock stands still.
const MAX_STARTS: u32 = 1000;

/// The connections of one actor.
#[derive(Default)]
pub(super) struct Sockets {
    /// A time of the test, and the connections that opened at it.
    starts: (f64, u32),
    open: BTreeMap<u64, Connection>,
    /// What the actor hears next.
    heard: VecDeque<(u64, SocketEvent)>,
}

impl Sockets {
    pub fn request(
        &mut self,
        (id, request): (u64, SocketRequest),
        now: f64,
        faults: Option<&Faults>,
    ) {
        let mut table = faults.map(|faults| faults.lock());
        let event = match request {
            SocketRequest::Open { url, protocols } => {
                if self.starts.0 != now {
                    self.starts = (now, 0);
                }
                self.starts.1 += 1;
                if self.starts.1 > MAX_STARTS {
                    if let Some(table) = &mut table {
                        table.error(format!("app.ts opened more than {MAX_STARTS} WebSockets without the clock moving, the last one to {url}. Wait before you connect again."));
                    }
                    // It stays in its opening, so the loop ends.
                    return;
                }
                let found = table.as_mut().and_then(|t| t.servers.open(id, &url));
                let Some(schedule) = found else {
                    let why = format!("No server for {url}. Add `answer socket`.");
                    if let Some(table) = &mut table {
                        table.error(why.clone());
                    }
                    return self.heard.push_back((id, SocketEvent::Failed(why)));
                };
                let (start, next) = (now, 0);
                let connection = Connection {
                    url,
                    schedule,
                    start,
                    next,
                };
                self.open.insert(id, connection);
                SocketEvent::Open(protocols.into_iter().next().unwrap_or_default())
            }
            SocketRequest::Send(message) => {
                let Some(connection) = self.open.get(&id) else {
                    return;
                };
                let bytes = message.len();
                if let Some(table) = &mut table {
                    if let Err(why) = table.servers.send(id, &message) {
                        table.error(why);
                    }
                    table.servers.record_sent(connection.url.clone(), message);
                }
                SocketEvent::Sent(bytes)
            }
            SocketRequest::Close { code, reason } => {
                self.open.remove(&id);
                if let Some(table) = &mut table {
                    table.servers.close(id);
                }
                SocketEvent::Closed { code, reason }
            }
        };
        self.heard.push_back((id, event));
    }

    /// The next event that is due. A socket hears a new schedule from the time it was given.
    pub fn next(
        &mut self,
        now: f64,
        faults: Option<&Faults>,
        budget: &mut usize,
    ) -> Option<(u64, SocketEvent)> {
        if let Some(faults) = faults {
            let mut table = faults.lock();
            // A reply can cause the actor to send another frame in this same turn.
            let mut exhausted = false;
            for (id, reply) in table.servers.replies() {
                if !self.open.contains_key(&id) {
                    continue;
                }
                if *budget == 0 {
                    exhausted = true;
                    break;
                }
                *budget -= 1;
                let event = match reply {
                    Some(text) => SocketEvent::Message(SocketMessage::Text(text)),
                    None => {
                        self.open.remove(&id);
                        SocketEvent::Failed("The server dropped the connection".into())
                    }
                };
                self.heard.push_back((id, event));
            }
            if exhausted {
                table.error("The actor kept sending Convex requests without waiting. Wait for an input before sending another request.".into());
            }
            for connection in self.open.values_mut() {
                let Some(given) = table.servers.schedule(&connection.url) else {
                    continue;
                };
                if !Arc::ptr_eq(given, &connection.schedule) {
                    connection.schedule = given.clone();
                    (connection.start, connection.next) = (now, 0);
                }
            }
        }
        if let Some(event) = self.heard.pop_front() {
            return Some(event);
        }
        let (_, id) = self.first().filter(|(due, _)| *due <= now)?;
        let connection = self.open.get_mut(&id).expect("an open socket");
        let (_, event) = &connection.schedule.events[connection.next];
        connection.next += 1;
        let event = match event {
            StreamEvent::Value(text) => SocketEvent::Message(SocketMessage::Text(text.clone())),
            StreamEvent::Close => SocketEvent::Closed {
                code: connection.schedule.code,
                reason: String::new(),
            },
            StreamEvent::Error => SocketEvent::Failed("The server dropped the connection".into()),
        };
        if !matches!(event, SocketEvent::Message(_)) {
            self.open.remove(&id);
        }
        Some((id, event))
    }

    fn first(&self) -> Option<(f64, u64)> {
        let next = self.open.iter().filter_map(|(id, c)| {
            let (at, _) = c.schedule.events.get(c.next)?;
            Some((c.start + f64::from(*at), *id))
        });
        next.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
    }

    /// The time of the test at which a server speaks next.
    pub fn due(&self) -> Option<f64> {
        self.first().map(|(due, _)| due)
    }
}
