//! Compiled app-code package bridge over the desktop `Gate` (LLP 1279 step 5c, P11, P12).
//!
//! Routes every compiled-code package call and stream subscription through the exact same
//! `Gate::admit` + `Gate::dispatch` + `ModuleDoor` path as `app.ts`, without linking a JS engine.
use super::{stream::NO_VALUE, Gate};
use crate::{
    answer::{Mail, Mailbox},
    app_code::DesktopPackageHost,
    Answer,
};
use exact_library_session::{
    abi, PackageCallRequest, PackageEvent, PackageReply, PackageSubscribeRequest, Replies,
    ServiceError, ServiceReply, Token,
};
use exact_module_schema::local::provider_interface;
use exact_plan::Value;
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
    thread::{self, JoinHandle},
};

/// Disjoint key namespace for compiled-code package calls (engine uses low integers; script uses
/// bit 63).
const FROM_COMPILED: u64 = 1 << 62;

enum RelayMsg {
    Wake,
    Stop,
}

enum PendingCompiled {
    Call {
        opening: u64,
        req_id: u64,
        token: Token,
        replies: Replies,
    },
    Sub {
        opening: u64,
        sub_id: u64,
        replies: Replies,
    },
}

#[derive(Default)]
struct RelayState {
    by_key: BTreeMap<u64, PendingCompiled>,
    call_keys: BTreeMap<(u64, u64), u64>,
    sub_keys: BTreeMap<(u64, u64), u64>,
}

struct RelayHandle {
    mailbox: Arc<Mailbox>,
    wake: mpsc::Sender<RelayMsg>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for RelayHandle {
    fn drop(&mut self) {
        let _ = self.wake.send(RelayMsg::Stop);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

pub(super) struct GatePackageHost {
    gate: Arc<Gate>,
    next_key: AtomicU64,
    state: Arc<Mutex<RelayState>>,
    relay: Mutex<Option<RelayHandle>>,
}

impl GatePackageHost {
    pub(super) fn new(gate: Arc<Gate>) -> Self {
        Self {
            gate,
            next_key: AtomicU64::new(0),
            state: Arc::default(),
            relay: Mutex::new(None),
        }
    }

    fn ensure_mailbox(&self) -> Result<Arc<Mailbox>, String> {
        let mut slot = self.relay.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(handle) = slot.as_ref() {
            return Ok(handle.mailbox.clone());
        }
        let mailbox = Arc::<Mailbox>::default();
        let (tx, rx) = mpsc::channel();
        let wake = tx.clone();
        mailbox.wake_with(Box::new(move || {
            let _ = wake.send(RelayMsg::Wake);
        }));
        let mb_thread = mailbox.clone();
        let state = self.state.clone();
        let gate = self.gate.clone();
        let handle = thread::Builder::new()
            .name("exact-pkg-relay".into())
            .spawn(move || relay_loop(rx, mb_thread, state, gate))
            .map_err(|e| format!("package relay thread: {e}"))?;
        *slot = Some(RelayHandle {
            mailbox: mailbox.clone(),
            wake: tx,
            thread: Some(handle),
        });
        Ok(mailbox)
    }

    fn decode_args(
        &self,
        raw: &[u8],
        views: &[exact_library_session::Table],
        has_raw_byte_fields: bool,
    ) -> Result<(Vec<Value>, Vec<Vec<u8>>), String> {
        let decoded = Value::from_bytes(raw).map_err(|e| e.to_string())?;
        let raw_views: Vec<Vec<u8>> = views.iter().map(|t| t.bytes().to_vec()).collect();
        let (value, given) = if !raw_views.is_empty() && !has_raw_byte_fields {
            (substitute_views_base64(&decoded, &raw_views), Vec::new())
        } else {
            (decoded, raw_views)
        };
        let args = match value {
            Value::List(items) => items.to_vec(),
            Value::Unit => Vec::new(),
            other => vec![other],
        };
        Ok((args, given))
    }
}

impl Drop for GatePackageHost {
    fn drop(&mut self) {
        let keys: Vec<u64> = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.call_keys.clear();
            state.sub_keys.clear();
            let keys = state.by_key.keys().copied().collect();
            state.by_key.clear();
            keys
        };
        for key in keys {
            self.gate.cancel(key);
        }
        *self.relay.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

impl DesktopPackageHost for GatePackageHost {
    fn call(&self, token: Token, req: PackageCallRequest, replies: &Replies) {
        let interface = provider_interface(&req.package);
        let export = self
            .gate
            .exports
            .values()
            .find(|e| e.package == interface && e.operation == req.operation);
        let Some(export) = export else {
            replies.give_service(
                token,
                ServiceReply::Package(Err(ServiceError::new(
                    "E_UNAVAILABLE",
                    format!(
                        "unknown package operation `{}.{}`",
                        req.package, req.operation
                    ),
                ))),
            );
            return;
        };
        let mailbox = match self.ensure_mailbox() {
            Ok(mb) => mb,
            Err(msg) => {
                replies.give_service(
                    token,
                    ServiceReply::Package(Err(ServiceError::new("E_UNAVAILABLE", msg))),
                );
                return;
            }
        };
        let (args, given) = match self.decode_args(&req.args, &req.views, !export.bytes.is_empty())
        {
            Ok(pair) => pair,
            Err(msg) => {
                replies.give_service(
                    token,
                    ServiceReply::Package(Err(ServiceError::new("E_INVALID", msg))),
                );
                return;
            }
        };
        let key = FROM_COMPILED | (self.next_key.fetch_add(1, Ordering::Relaxed) + 1);
        let opening = token.opening();
        let req_id = token.request_id();
        {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.call_keys.insert((opening, req_id), key);
            state.by_key.insert(
                key,
                PendingCompiled::Call {
                    opening,
                    req_id,
                    token,
                    replies: replies.clone(),
                },
            );
        }
        let answer = Answer::to(key, mailbox);
        if let Some((package, job)) = self.gate.admit(Some(export), &args, given, answer) {
            self.gate.dispatch(package, job);
        }
    }

    fn stop(&self, token: Token) {
        let key = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let key = state
                .call_keys
                .remove(&(token.opening(), token.request_id()));
            if let Some(k) = key {
                state.by_key.remove(&k);
            }
            key
        };
        if let Some(key) = key {
            self.gate.cancel(key);
        }
    }

    fn subscribe(
        &self,
        opening: u64,
        sub_id: u64,
        req: PackageSubscribeRequest,
        replies: &Replies,
    ) {
        let interface = provider_interface(&req.package);
        let export = self
            .gate
            .exports
            .values()
            .find(|e| e.package == interface && e.operation == req.event && e.stream.is_some());
        let Some(export) = export else {
            replies.push_package_event(
                opening,
                PackageEvent {
                    sub_id,
                    kind: abi::pkg_event::ERROR,
                    payload: Vec::new(),
                    views: Vec::new(),
                    error: Some(ServiceError::new(
                        "E_UNAVAILABLE",
                        format!("unknown package stream `{}.{}`", req.package, req.event),
                    )),
                },
            );
            return;
        };
        let mailbox = match self.ensure_mailbox() {
            Ok(mb) => mb,
            Err(msg) => {
                replies.push_package_event(
                    opening,
                    PackageEvent {
                        sub_id,
                        kind: abi::pkg_event::ERROR,
                        payload: Vec::new(),
                        views: Vec::new(),
                        error: Some(ServiceError::new("E_UNAVAILABLE", msg)),
                    },
                );
                return;
            }
        };
        let (args, given) = match self.decode_args(&req.args, &req.views, !export.bytes.is_empty())
        {
            Ok(pair) => pair,
            Err(msg) => {
                replies.push_package_event(
                    opening,
                    PackageEvent {
                        sub_id,
                        kind: abi::pkg_event::ERROR,
                        payload: Vec::new(),
                        views: Vec::new(),
                        error: Some(ServiceError::new("E_INVALID", msg)),
                    },
                );
                return;
            }
        };
        let key = FROM_COMPILED | (self.next_key.fetch_add(1, Ordering::Relaxed) + 1);
        {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.sub_keys.insert((opening, sub_id), key);
            state.by_key.insert(
                key,
                PendingCompiled::Sub {
                    opening,
                    sub_id,
                    replies: replies.clone(),
                },
            );
        }
        let answer = Answer::to(key, mailbox);
        if let Some((package, job)) = self.gate.admit(Some(export), &args, given, answer) {
            self.gate.dispatch(package, job);
        }
    }

    fn unsubscribe(&self, opening: u64, sub_id: u64) {
        let key = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let key = state.sub_keys.remove(&(opening, sub_id));
            if let Some(k) = key {
                state.by_key.remove(&k);
            }
            key
        };
        if let Some(key) = key {
            self.gate.cancel(key);
        }
    }

    fn close_opening(&self, opening: u64) {
        let keys: Vec<u64> = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let mut out = Vec::new();
            state.call_keys.retain(|&(op, _), &mut k| {
                if op == opening {
                    out.push(k);
                    false
                } else {
                    true
                }
            });
            state.sub_keys.retain(|&(op, _), &mut k| {
                if op == opening {
                    out.push(k);
                    false
                } else {
                    true
                }
            });
            for k in &out {
                state.by_key.remove(k);
            }
            out
        };
        for key in keys {
            self.gate.cancel(key);
        }
    }
}

fn relay_loop(
    rx: mpsc::Receiver<RelayMsg>,
    mailbox: Arc<Mailbox>,
    state: Arc<Mutex<RelayState>>,
    gate: Arc<Gate>,
) {
    while let Ok(msg) = rx.recv() {
        if matches!(msg, RelayMsg::Stop) {
            break;
        }
        for mail in mailbox.take(true) {
            match mail {
                Mail::Sent(key, line) => {
                    let target = {
                        let guard = state.lock().unwrap_or_else(|e| e.into_inner());
                        match guard.by_key.get(&key) {
                            Some(PendingCompiled::Sub {
                                opening,
                                sub_id,
                                replies,
                            }) => Some((*opening, *sub_id, replies.clone())),
                            _ => None,
                        }
                    };
                    let Some((opening, sub_id, replies)) = target else {
                        continue;
                    };
                    let (_first, values) = line.take();
                    for item in values {
                        match item {
                            Ok(val) => replies.push_package_event(
                                opening,
                                PackageEvent {
                                    sub_id,
                                    kind: abi::pkg_event::ITEM,
                                    payload: val.to_bytes(),
                                    views: Vec::new(),
                                    error: None,
                                },
                            ),
                            Err(msg) => {
                                {
                                    let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                                    guard.by_key.remove(&key);
                                    guard.sub_keys.remove(&(opening, sub_id));
                                }
                                gate.cancel(key);
                                replies.push_package_event(
                                    opening,
                                    PackageEvent {
                                        sub_id,
                                        kind: abi::pkg_event::ERROR,
                                        payload: Vec::new(),
                                        views: Vec::new(),
                                        error: Some(ServiceError::new("E_UNAVAILABLE", msg)),
                                    },
                                );
                                break;
                            }
                        }
                    }
                }
                Mail::Called(key, result) => {
                    let entry = {
                        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                        let entry = guard.by_key.remove(&key);
                        match &entry {
                            Some(PendingCompiled::Call {
                                opening, req_id, ..
                            }) => {
                                guard.call_keys.remove(&(*opening, *req_id));
                            }
                            Some(PendingCompiled::Sub {
                                opening, sub_id, ..
                            }) => {
                                guard.sub_keys.remove(&(*opening, *sub_id));
                            }
                            None => {}
                        }
                        entry
                    };
                    match entry {
                        Some(PendingCompiled::Call { token, replies, .. }) => {
                            let reply = match result {
                                Ok(bytes) => Ok(PackageReply {
                                    value: bytes,
                                    views: Vec::new(),
                                }),
                                Err(failure) => {
                                    let code = failure
                                        .source_code
                                        .unwrap_or_else(|| "E_UNAVAILABLE".to_owned());
                                    Err(ServiceError::new(code, failure.message))
                                }
                            };
                            replies.give_service(token, ServiceReply::Package(reply));
                        }
                        Some(PendingCompiled::Sub {
                            opening,
                            sub_id,
                            replies,
                        }) => {
                            let event = match result {
                                Ok(_) => PackageEvent {
                                    sub_id,
                                    kind: abi::pkg_event::END,
                                    payload: Vec::new(),
                                    views: Vec::new(),
                                    error: None,
                                },
                                Err(failure) if failure.message == NO_VALUE => PackageEvent {
                                    sub_id,
                                    kind: abi::pkg_event::END,
                                    payload: Vec::new(),
                                    views: Vec::new(),
                                    error: None,
                                },
                                Err(failure) => {
                                    let code = failure
                                        .source_code
                                        .unwrap_or_else(|| "E_UNAVAILABLE".to_owned());
                                    PackageEvent {
                                        sub_id,
                                        kind: abi::pkg_event::ERROR,
                                        payload: Vec::new(),
                                        views: Vec::new(),
                                        error: Some(ServiceError::new(code, failure.message)),
                                    }
                                }
                            };
                            replies.push_package_event(opening, event);
                        }
                        None => {}
                    }
                }
                _ => {}
            }
        }
    }
}

fn substitute_views_base64(value: &Value, views: &[Vec<u8>]) -> Value {
    match value {
        v if v.as_str().is_some() => {
            let s = v.as_str().unwrap_or("");
            if let Some(rest) = s.strip_prefix('@') {
                if let Ok(idx) = rest.parse::<usize>() {
                    if let Some(bytes) = views.get(idx) {
                        return Value::str(&encode_base64(bytes));
                    }
                }
            }
            v.clone()
        }
        Value::Option(Some(inner)) => Value::Option(Some(std::rc::Rc::new(
            substitute_views_base64(inner, views),
        ))),
        Value::List(items) => Value::list(
            items
                .iter()
                .map(|i| substitute_views_base64(i, views))
                .collect(),
        ),
        Value::Record(fields) => Value::record(
            fields
                .iter()
                .map(|f| substitute_views_base64(f, views))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let mut i = 0;
    while i + 3 <= bytes.len() {
        let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8) | (bytes[i + 2] as u32);
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        out.push(TABLE[(n & 0x3f) as usize] as char);
        i += 3;
    }
    match bytes.len() - i {
        1 => {
            let n = (bytes[i] as u32) << 16;
            out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
            out.push('=');
            out.push('=');
        }
        2 => {
            let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8);
            out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}
