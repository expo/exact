//! Event-driven pooled streaming HTTP and background transfers for compiled app libraries
//! (LLP 1279, LLP 1279.000 D4, step 5b).
//!
//! No concurrency cap and no thread per request: both whole-reply `EXACT_SEND` and streaming
//! `EXACT_HTTP_OPEN` run through the same [`exact_service_http::HttpExchange`] state machine over
//! one platform [`AsyncHttpClient`] per opened library, closed when that opening or the session
//! ends (P12). Replies on native hosts have no 16 MB cap.

use exact_library_carrier::{
    abi, HttpBodySpec, HttpOpenRequest, HttpResponseSpec, HttpStreamEvent, Replies, Reply, Request,
    ServiceError, ServiceOp, ServiceReply, Services, Table, Timeout, Token, TransferEventWire,
    TransferReply, TransferRequest,
};
use exact_plan::Value;
use exact_service_authority::CapSecSession;
use exact_service_http::{
    admit_transfer, AdmittedHop, AsyncHttpClient, BackgroundTransferBackend, CarrierError,
    HeadOutcome, HopBody, HopDest, HopEvent, HopRequest, HopTimeout, HttpExchange,
    TransferDirection, TransferEventKind, TransferInfo, TransferSpec, TransferUpdate,
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};

/// Creates one pooled asynchronous streaming HTTP client for one opened library.
pub type MakeClient = dyn Fn() -> Result<Arc<dyn AsyncHttpClient>, String> + Send + Sync;

pub struct Network(Arc<Shared>);

struct Shared {
    session: CapSecSession,
    make_client: Arc<MakeClient>,
    replies: Replies,
    file_root: Option<PathBuf>,
    transfers: Option<Arc<dyn BackgroundTransferBackend>>,
    next_transfer_id: AtomicU64,
    state: Arc<Mutex<State>>,
}

struct ActiveRequest {
    token: Token,
    hop_id: u64,
    client: Arc<dyn AsyncHttpClient>,
    hop_url: String,
    exchange: HttpExchange,
    admitted: AdmittedHop,
    mode: DeliveryMode,
    head_accepted: bool,
}

enum DeliveryMode {
    /// Legacy `EXACT_SEND` (whole reply assembled from the same streaming chunks).
    Buffered {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
        has_body: bool,
    },
    /// Pull-based `EXACT_HTTP_OPEN` streaming response.
    Stream,
    /// Direct file download `EXACT_HTTP_OPEN` with `HopDest::File`.
    File,
}

#[derive(Default)]
struct State {
    closed: bool,
    next_hop: u64,
    /// One platform connection pool per library opening, dropped when the opening closes (P12).
    clients: BTreeMap<u64, Arc<dyn AsyncHttpClient>>,
    /// Live requests keyed by `(opening, request_id)` for streaming reads, body pushes, and cancel.
    active: BTreeMap<(u64, u64), ActiveRequest>,
}

/// Cancels all in-flight requests and drops every per-opening connection pool when the session
/// closes, even if a library's own thread is still inside a turn.
pub struct Closes(Arc<Mutex<State>>);

impl Drop for Closes {
    fn drop(&mut self) {
        let (active, clients) = {
            let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
            state.closed = true;
            (
                std::mem::take(&mut state.active),
                std::mem::take(&mut state.clients),
            )
        };
        for (_, req) in active {
            req.client.cancel(req.hop_id);
        }
        drop(clients);
    }
}

fn map_timeout(timeout: Timeout) -> HopTimeout {
    match timeout {
        Timeout::Idle => HopTimeout::Idle,
        Timeout::None => HopTimeout::None,
        Timeout::LimitMs(ms) => HopTimeout::LimitMs(ms),
    }
}

fn format_error(url: &str, why: CarrierError) -> String {
    match why {
        CarrierError::Denied(denial) => {
            format!(
                "{url} is outside grants in app.json: {}",
                denial.operation_summary
            )
        }
        CarrierError::InvalidInput(why)
        | CarrierError::HeapBudgetExceeded(why)
        | CarrierError::Transport(why) => why,
    }
}

/// Resolves a file path for `body_file`, `save_to_file`, or background transfers.
/// Relative paths resolve under `file_root` (matching `files::private`) while rejecting `..`.
pub fn resolve_transfer_path(file_root: Option<&Path>, raw: &str) -> Result<String, String> {
    if raw.is_empty() || raw.contains('\0') {
        return Err("file path must not be empty".into());
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        return Ok(raw.to_owned());
    }
    let Some(root) = file_root else {
        return Ok(raw.to_owned());
    };
    let mut resolved = root.to_path_buf();
    for part in raw.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains('\\') {
            return Err(format!("path escapes app private directory: {raw}"));
        }
        resolved.push(part);
    }
    Ok(resolved.to_string_lossy().into_owned())
}

impl Network {
    pub fn new(
        grants: &str,
        make_client: Arc<MakeClient>,
    ) -> Result<(impl FnOnce(Replies) -> Self, Closes), String> {
        Self::new_with_options(grants, make_client, None, None)
    }

    pub fn new_with_options(
        grants: &str,
        make_client: Arc<MakeClient>,
        file_root: Option<PathBuf>,
        transfers: Option<Arc<dyn BackgroundTransferBackend>>,
    ) -> Result<(impl FnOnce(Replies) -> Self, Closes), String> {
        let fetch: Vec<_> = grants
            .lines()
            .filter(|line| line.split_whitespace().next() == Some("net.fetch"))
            .collect();
        let policy = exact_grants::policy::AppGrantPolicy {
            app: exact_grants::GrantSet::parse(&fetch.join("\n"))?,
            ..exact_grants::policy::AppGrantPolicy::empty()
        };
        let policy = policy.resolve(&Default::default());
        let session = CapSecSession::new(Arc::new(policy.map_err(|why| why.join("; "))?));
        let state = Arc::<Mutex<State>>::default();
        let closes = Closes(state.clone());
        let network = move |replies: Replies| {
            if let Some(backend) = &transfers {
                let r = replies.clone();
                backend.set_listener(Arc::new(move |update: TransferUpdate| {
                    r.push_transfer_event(None, wire_transfer_update(update));
                }));
            }
            Self(Arc::new(Shared {
                session,
                make_client,
                replies,
                file_root,
                transfers,
                next_transfer_id: AtomicU64::new(1),
                state,
            }))
        };
        Ok((network, closes))
    }
}

impl Services for Network {
    fn send(&mut self, token: Token, request: Request) {
        let url = request.url.clone();
        let body = match request.body {
            Some(table) if !table.is_empty() => HopBody::from_bytes(table.bytes().to_vec()),
            _ => HopBody::Empty,
        };
        let exchange = match HttpExchange::new(
            self.0.session.clone(),
            exact_grants::policy::APP_PRINCIPAL,
            request.url,
            &request.method,
            request.headers,
            body,
            HopDest::Stream,
            None,
            map_timeout(request.timeout),
        ) {
            Ok(exchange) => exchange.with_tag(token.call_id()),
            Err(why) => {
                self.0.replies.give(token, Err(format_error(&url, why)));
                return;
            }
        };
        self.0.start_hop(
            token,
            None,
            exchange,
            DeliveryMode::Buffered {
                status: 0,
                headers: Vec::new(),
                body: Vec::new(),
                has_body: false,
            },
            &url,
        );
    }

    fn stop(&mut self, token: Token) {
        let cancelled = self
            .0
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .active
            .remove(&(token.opening(), token.request_id()));
        if let Some(req) = cancelled {
            req.client.cancel(req.hop_id);
        }
    }

    fn close_opening(&mut self, opening: u64) {
        let (cancelled, client) = {
            let mut state = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
            let cancelled: Vec<_> = state
                .active
                .extract_if(.., |(op, _), _| *op == opening)
                .map(|(_, req)| (req.hop_id, req.client))
                .collect();
            let client = state.clients.remove(&opening);
            (cancelled, client)
        };
        for (hop_id, client) in cancelled {
            client.cancel(hop_id);
        }
        drop(client);
    }

    fn clock(&mut self) -> Option<exact_library_carrier::ClockSample> {
        None
    }

    fn service(&mut self, op: ServiceOp) {
        match op {
            ServiceOp::HttpOpen { token, req } => self.0.open_http(token, req),
            ServiceOp::HttpRead { opening, request } => {
                let target = {
                    let state = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
                    state
                        .active
                        .get(&(opening, request))
                        .map(|r| (r.hop_id, r.client.clone()))
                };
                if let Some((hop_id, client)) = target {
                    client.read_next(hop_id);
                }
            }
            ServiceOp::HttpBodyChunk {
                opening,
                request,
                bytes,
                eof,
            } => {
                let target = {
                    let state = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
                    state
                        .active
                        .get(&(opening, request))
                        .map(|r| (r.hop_id, r.client.clone()))
                };
                if let Some((hop_id, client)) = target {
                    let data = bytes.map_or_else(Vec::new, |t| t.bytes().to_vec());
                    client.push_body(hop_id, data, eof);
                }
            }
            ServiceOp::HttpCancel { opening, request } => {
                let cancelled = self
                    .0
                    .state
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .active
                    .remove(&(opening, request));
                if let Some(req) = cancelled {
                    req.client.cancel(req.hop_id);
                }
            }
            ServiceOp::Transfer { token, req } => self.0.handle_transfer(token, req),
            other => {
                exact_library_carrier::refuse_unsupported_service(
                    &self.0.replies,
                    other,
                    "this host does not provide this service",
                );
            }
        }
    }
}

impl Shared {
    fn open_http(self: &Arc<Self>, token: Token, req: HttpOpenRequest) {
        let url = req.url.clone();
        let body = match req.body {
            HttpBodySpec::None => HopBody::Empty,
            HttpBodySpec::Bytes(table) => HopBody::from_bytes(table.bytes().to_vec()),
            HttpBodySpec::Stream { length } => HopBody::Stream { length },
            HttpBodySpec::File {
                path,
                start,
                length,
            } => match resolve_transfer_path(self.file_root.as_deref(), &path) {
                Ok(resolved) => HopBody::File {
                    path: resolved,
                    start,
                    length,
                },
                Err(why) => {
                    self.replies.push_http(token, HttpStreamEvent::Failed(why));
                    return;
                }
            },
        };
        let (dest, mode) = match req.response {
            HttpResponseSpec::Stream => (HopDest::Stream, DeliveryMode::Stream),
            HttpResponseSpec::File { path } => {
                match resolve_transfer_path(self.file_root.as_deref(), &path) {
                    Ok(resolved) => (HopDest::File { path: resolved }, DeliveryMode::File),
                    Err(why) => {
                        self.replies.push_http(token, HttpStreamEvent::Failed(why));
                        return;
                    }
                }
            }
        };
        let exchange = match HttpExchange::new(
            self.session.clone(),
            exact_grants::policy::APP_PRINCIPAL,
            req.url,
            &req.method,
            req.headers,
            body,
            dest,
            None,
            map_timeout(req.timeout),
        ) {
            Ok(exchange) => exchange.with_tag(token.call_id()),
            Err(why) => {
                self.replies
                    .push_http(token, HttpStreamEvent::Failed(format_error(&url, why)));
                return;
            }
        };
        self.start_hop(token, None, exchange, mode, &url);
    }

    fn start_hop(
        self: &Arc<Self>,
        token: Token,
        prev_hop: Option<u64>,
        mut exchange: HttpExchange,
        mode: DeliveryMode,
        fallback_url: &str,
    ) {
        let key = (token.opening(), token.request_id());
        let admitted = match exchange.next_hop() {
            Ok(admitted) => admitted,
            Err(why) => {
                if self.finish_key(key, prev_hop) {
                    self.deliver_error(token, &mode, format_error(fallback_url, why));
                }
                return;
            }
        };

        let opening = token.opening();
        let existing_client = {
            let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.closed {
                return;
            }
            if let Some(prev) = prev_hop {
                if !state.active.get(&key).is_some_and(|r| r.hop_id == prev) {
                    return;
                }
            }
            state.clients.get(&opening).cloned()
        };

        let client = match existing_client {
            Some(c) => c,
            None => match (self.make_client)() {
                Ok(c) => c,
                Err(why) => {
                    if self.finish_key(key, prev_hop) {
                        self.deliver_error(token, &mode, why);
                    }
                    return;
                }
            },
        };

        let hop_url = admitted.request.url.clone();
        let hop_req = HopRequest {
            url: hop_url.clone(),
            origin: admitted.request.origin.clone(),
            method: admitted.request.method,
            headers: admitted.request.headers.clone(),
            body: admitted.request.body.clone(),
            dest: admitted.request.dest.clone(),
            timeout: admitted.request.timeout,
            writes: admitted.request.writes,
            tag: admitted.request.tag,
        };

        let (hop_id, chosen_client) = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.closed {
                return;
            }
            if let Some(prev) = prev_hop {
                if !state.active.get(&key).is_some_and(|r| r.hop_id == prev) {
                    return;
                }
            }
            let chosen = state.clients.entry(opening).or_insert(client).clone();
            state.next_hop = state.next_hop.wrapping_add(1).max(1);
            let hop_id = state.next_hop;
            state.active.insert(
                key,
                ActiveRequest {
                    token,
                    hop_id,
                    client: chosen.clone(),
                    hop_url,
                    exchange,
                    admitted,
                    mode,
                    head_accepted: false,
                },
            );
            (hop_id, chosen)
        };

        let shared = self.clone();
        chosen_client.start(
            hop_id,
            hop_req,
            Arc::new(move |event| {
                shared.on_hop_event(key, hop_id, event);
            }),
        );
    }

    fn on_hop_event(self: &Arc<Self>, key: (u64, u64), hop_id: u64, event: HopEvent) {
        enum Action {
            None,
            ReadNext(Arc<dyn AsyncHttpClient>, u64),
            Redirect {
                token: Token,
                cancel: Arc<dyn AsyncHttpClient>,
                exchange: HttpExchange,
                mode: DeliveryMode,
                hop_url: String,
            },
            GiveReply(Token, Result<Reply, String>),
            PushHttp(Token, HttpStreamEvent),
            FailAndCancel {
                token: Token,
                buffered: bool,
                reason: String,
                cancel: Arc<dyn AsyncHttpClient>,
            },
        }

        let action = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.closed {
                return;
            }
            let Some(req) = state.active.get_mut(&key) else {
                return;
            };
            if req.hop_id != hop_id {
                return;
            }
            match event {
                HopEvent::Head { status, headers } => {
                    match req.exchange.accept_head(&mut req.admitted, status, headers) {
                        Ok(HeadOutcome::Redirect) => {
                            let removed = state.active.remove(&key).unwrap();
                            Action::Redirect {
                                token: removed.token,
                                cancel: removed.client,
                                exchange: removed.exchange,
                                mode: removed.mode,
                                hop_url: removed.hop_url,
                            }
                        }
                        Ok(HeadOutcome::Final { status, headers }) => {
                            req.head_accepted = true;
                            let token = req.token;
                            match &mut req.mode {
                                DeliveryMode::Buffered {
                                    status: st,
                                    headers: hdrs,
                                    ..
                                } => {
                                    *st = status;
                                    *hdrs = headers;
                                    Action::None
                                }
                                DeliveryMode::Stream | DeliveryMode::File => Action::PushHttp(
                                    token,
                                    HttpStreamEvent::Head { status, headers },
                                ),
                            }
                        }
                        Err(why) => {
                            let removed = state.active.remove(&key).unwrap();
                            let reason = format_error(&removed.hop_url, why);
                            Action::FailAndCancel {
                                token: removed.token,
                                buffered: matches!(removed.mode, DeliveryMode::Buffered { .. }),
                                reason,
                                cancel: removed.client,
                            }
                        }
                    }
                }
                HopEvent::Chunk { bytes, done } => {
                    if !req.head_accepted {
                        return;
                    }
                    if let Err(why) = req.exchange.debit_response(&mut req.admitted, bytes.len()) {
                        let removed = state.active.remove(&key).unwrap();
                        let reason = format_error(&removed.hop_url, why);
                        Action::FailAndCancel {
                            token: removed.token,
                            buffered: matches!(removed.mode, DeliveryMode::Buffered { .. }),
                            reason,
                            cancel: removed.client,
                        }
                    } else {
                        match &mut req.mode {
                            DeliveryMode::Buffered {
                                status,
                                headers,
                                body,
                                has_body,
                            } => {
                                if done {
                                    let final_bytes = if !*has_body {
                                        bytes
                                    } else {
                                        body.extend_from_slice(&bytes);
                                        std::mem::take(body)
                                    };
                                    let status = *status;
                                    let headers = std::mem::take(headers);
                                    let token = req.token;
                                    state.active.remove(&key);
                                    Action::GiveReply(
                                        token,
                                        Ok(Reply {
                                            status,
                                            headers,
                                            body: Table::from_vec(final_bytes),
                                        }),
                                    )
                                } else {
                                    if !bytes.is_empty() {
                                        if !*has_body {
                                            *body = bytes;
                                            *has_body = true;
                                        } else {
                                            body.extend_from_slice(&bytes);
                                        }
                                    }
                                    Action::ReadNext(req.client.clone(), hop_id)
                                }
                            }
                            DeliveryMode::Stream => {
                                let token = req.token;
                                if done {
                                    state.active.remove(&key);
                                }
                                let table = (!bytes.is_empty()).then(|| Table::from_vec(bytes));
                                Action::PushHttp(
                                    token,
                                    HttpStreamEvent::Chunk { bytes: table, done },
                                )
                            }
                            DeliveryMode::File => Action::None,
                        }
                    }
                }
                HopEvent::BodyWant { max_bytes } => {
                    let token = req.token;
                    if matches!(req.mode, DeliveryMode::Buffered { .. }) {
                        Action::None
                    } else {
                        Action::PushHttp(token, HttpStreamEvent::BodyWant { max_bytes })
                    }
                }
                HopEvent::FileDone { bytes_written } => {
                    let removed = state.active.remove(&key).unwrap();
                    if let Err(why) = removed
                        .exchange
                        .debit_response(&mut { removed.admitted }, bytes_written as usize)
                    {
                        Action::PushHttp(
                            removed.token,
                            HttpStreamEvent::Failed(format_error(&removed.hop_url, why)),
                        )
                    } else {
                        Action::PushHttp(removed.token, HttpStreamEvent::FileDone { bytes_written })
                    }
                }
                HopEvent::Failed(error) => {
                    let removed = state.active.remove(&key).unwrap();
                    let why = removed.exchange.fail_hop(&removed.admitted, error);
                    let reason = format_error(&removed.hop_url, why);
                    if matches!(removed.mode, DeliveryMode::Buffered { .. }) {
                        Action::GiveReply(removed.token, Err(reason))
                    } else {
                        Action::PushHttp(removed.token, HttpStreamEvent::Failed(reason))
                    }
                }
            }
        };

        match action {
            Action::None => {}
            Action::ReadNext(client, id) => client.read_next(id),
            Action::Redirect {
                token,
                cancel,
                exchange,
                mode,
                hop_url,
            } => {
                cancel.cancel(hop_id);
                self.start_hop(token, None, exchange, mode, &hop_url);
            }
            Action::GiveReply(token, reply) => self.replies.give(token, reply),
            Action::PushHttp(token, ev) => self.replies.push_http(token, ev),
            Action::FailAndCancel {
                token,
                buffered,
                reason,
                cancel,
            } => {
                cancel.cancel(hop_id);
                if buffered {
                    self.replies.give(token, Err(reason));
                } else {
                    self.replies
                        .push_http(token, HttpStreamEvent::Failed(reason));
                }
            }
        }
    }

    fn deliver_error(&self, token: Token, mode: &DeliveryMode, reason: String) {
        if matches!(mode, DeliveryMode::Buffered { .. }) {
            self.replies.give(token, Err(reason));
        } else {
            self.replies
                .push_http(token, HttpStreamEvent::Failed(reason));
        }
    }

    fn finish_key(&self, key: (u64, u64), expected_hop: Option<u64>) -> bool {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.closed {
            return false;
        }
        match expected_hop {
            None => true,
            Some(hop_id) => {
                if state.active.get(&key).is_some_and(|r| r.hop_id == hop_id) {
                    state.active.remove(&key);
                    true
                } else {
                    false
                }
            }
        }
    }

    fn handle_transfer(self: &Arc<Self>, token: Token, req: TransferRequest) {
        let Some(backend) = self.transfers.as_ref() else {
            self.replies.give_service(
                token,
                ServiceReply::Transfer(Err(ServiceError::unsupported(
                    "this host has no background transfer service configured",
                ))),
            );
            return;
        };
        let reply = match req.action {
            abi::transfer_action::START_DOWNLOAD | abi::transfer_action::START_UPLOAD => {
                let direction = if req.action == abi::transfer_action::START_DOWNLOAD {
                    TransferDirection::Download
                } else {
                    TransferDirection::Upload
                };
                match decode_start_transfer(&req.extra) {
                    Err(msg) => Err(ServiceError::new("E_INVALID", msg)),
                    Ok((method_str, url, headers, raw_path)) => {
                        match resolve_transfer_path(self.file_root.as_deref(), &raw_path) {
                            Err(msg) => Err(ServiceError::new("E_INVALID", msg)),
                            Ok(file_path) => match admit_transfer(
                                &self.session,
                                exact_grants::policy::APP_PRINCIPAL,
                                &method_str,
                                &url,
                                headers,
                            ) {
                                Err(why) => {
                                    Err(ServiceError::new("E_DENIED", format_error(&url, why)))
                                }
                                Ok((method, normalized_url, headers)) => {
                                    let id = if req.transfer_id.is_empty() {
                                        let n =
                                            self.next_transfer_id.fetch_add(1, Ordering::Relaxed);
                                        format!("transfer-{n}")
                                    } else {
                                        req.transfer_id
                                    };
                                    let spec = TransferSpec {
                                        id,
                                        direction,
                                        method,
                                        url: normalized_url,
                                        headers,
                                        file_path,
                                    };
                                    backend
                                        .start(spec)
                                        .map(|info| TransferReply {
                                            value: encode_transfer_info(&info).to_bytes(),
                                        })
                                        .map_err(|msg| ServiceError::new("E_TRANSFER", msg))
                                }
                            },
                        }
                    }
                }
            }
            abi::transfer_action::LIST => backend
                .list()
                .map(|rows| TransferReply {
                    value: Value::list(rows.iter().map(encode_transfer_info).collect()).to_bytes(),
                })
                .map_err(|msg| ServiceError::new("E_TRANSFER", msg)),
            abi::transfer_action::STATUS => backend
                .status(&req.transfer_id)
                .map(|opt| TransferReply {
                    value: match opt {
                        Some(info) => Value::Option(Some(Rc::new(encode_transfer_info(&info)))),
                        None => Value::Option(None),
                    }
                    .to_bytes(),
                })
                .map_err(|msg| ServiceError::new("E_TRANSFER", msg)),
            abi::transfer_action::CANCEL => backend
                .cancel(&req.transfer_id)
                .map(|ok| TransferReply {
                    value: Value::Bool(ok).to_bytes(),
                })
                .map_err(|msg| ServiceError::new("E_TRANSFER", msg)),
            other => Err(ServiceError::new(
                "E_INVALID",
                format!("unknown background transfer action {other}"),
            )),
        };
        self.replies
            .give_service(token, ServiceReply::Transfer(reply));
    }
}

fn decode_start_transfer(
    extra: &[u8],
) -> Result<(String, String, Vec<(String, String)>, String), String> {
    let val = Value::from_bytes(extra).map_err(|e| format!("bad transfer payload: {e:?}"))?;
    let Value::List(items) = val else {
        return Err("transfer payload is not a list".into());
    };
    if items.len() != 4 {
        return Err("transfer payload expects 4 fields".into());
    }
    let method = items[0]
        .as_str()
        .ok_or_else(|| "missing method".to_owned())?
        .to_owned();
    let url = items[1]
        .as_str()
        .ok_or_else(|| "missing url".to_owned())?
        .to_owned();
    let Value::List(raw_hdrs) = &items[2] else {
        return Err("invalid headers".into());
    };
    let mut headers = Vec::with_capacity(raw_hdrs.len());
    for pair in raw_hdrs {
        let Value::List(fields) = pair else {
            return Err("invalid header pair".into());
        };
        if fields.len() != 2 {
            return Err("invalid header pair length".into());
        }
        let k = fields[0]
            .as_str()
            .ok_or_else(|| "header name not text".to_owned())?
            .to_owned();
        let v = fields[1]
            .as_str()
            .ok_or_else(|| "header value not text".to_owned())?
            .to_owned();
        headers.push((k, v));
    }
    let file_path = items[3]
        .as_str()
        .ok_or_else(|| "missing file path".to_owned())?
        .to_owned();
    Ok((method, url, headers, file_path))
}

fn encode_transfer_info(info: &TransferInfo) -> Value {
    let opt_num = |v: Option<u64>| match v {
        Some(n) => Value::Option(Some(Rc::new(Value::Number(n as f64)))),
        None => Value::Option(None),
    };
    let opt_str = |v: Option<&str>| match v {
        Some(s) => Value::Option(Some(Rc::new(Value::str(s)))),
        None => Value::Option(None),
    };
    Value::list(vec![
        Value::str(&info.id),
        Value::str(info.direction.as_str()),
        Value::str(&info.url),
        Value::str(&info.file_path),
        Value::str(info.state.as_str()),
        Value::Number(info.bytes_done as f64),
        opt_num(info.bytes_total),
        opt_num(info.status.map(u64::from)),
        opt_str(info.error.as_deref()),
    ])
}

fn wire_transfer_update(update: TransferUpdate) -> TransferEventWire {
    let kind = match update.kind {
        TransferEventKind::Progress => abi::transfer_event::PROGRESS,
        TransferEventKind::Completed => abi::transfer_event::COMPLETED,
        TransferEventKind::Failed => abi::transfer_event::FAILED,
        TransferEventKind::Cancelled => abi::transfer_event::CANCELLED,
    };
    TransferEventWire {
        transfer_id: update.id,
        kind,
        bytes_done: update.bytes_done,
        bytes_total: update.bytes_total,
        status: update.status,
        error: update.error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exact_library_carrier::{abi, AnswerValue, Carrier, Library};
    use exact_service_http::{HopRequest, OnHopEvent};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    };

    fn said(error: exact_app::http::Error) -> String {
        let error = exact_app::Error::from(error);
        format!("{}:{}", error.code, error.message)
    }

    #[derive(Default)]
    struct MockPoolState {
        created: AtomicUsize,
        dropped: AtomicUsize,
        cancelled: AtomicUsize,
        reads: Mutex<BTreeMap<u64, usize>>,
        pushed: Mutex<BTreeMap<u64, (Vec<u8>, bool)>>,
        in_flight: Mutex<BTreeMap<u64, (HopRequest, OnHopEvent)>>,
    }

    struct MockClient(Arc<MockPoolState>);

    impl Drop for MockClient {
        fn drop(&mut self) {
            self.0.dropped.fetch_add(1, Ordering::SeqCst);
        }
    }

    impl AsyncHttpClient for MockClient {
        fn start(&self, id: u64, req: HopRequest, on_event: OnHopEvent) {
            self.0.in_flight.lock().unwrap().insert(id, (req, on_event));
        }

        fn read_next(&self, id: u64) {
            *self.0.reads.lock().unwrap().entry(id).or_default() += 1;
        }

        fn push_body(&self, id: u64, bytes: Vec<u8>, eof: bool) {
            let mut map = self.0.pushed.lock().unwrap();
            let entry = map.entry(id).or_default();
            entry.0.extend_from_slice(&bytes);
            if eof {
                entry.1 = true;
            }
        }

        fn cancel(&self, id: u64) {
            self.0.cancelled.fetch_add(1, Ordering::SeqCst);
            self.0.in_flight.lock().unwrap().remove(&id);
        }
    }

    fn value(answer: &AnswerValue) -> exact_plan::Value {
        let AnswerValue::Bytes(bytes) = answer else {
            panic!("expected a value, got a table")
        };
        exact_plan::Value::from_bytes(bytes).unwrap()
    }

    fn emit_whole(
        on_event: &OnHopEvent,
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    ) {
        on_event(HopEvent::Head { status, headers });
        on_event(HopEvent::Chunk {
            bytes: body,
            done: true,
        });
    }

    #[test]
    fn two_hundred_requests_are_all_in_flight_at_once_on_one_client_and_closed_with_opening() {
        let pool = Arc::new(MockPoolState::default());
        let p = pool.clone();
        let make: Arc<MakeClient> = Arc::new(move || {
            p.created.fetch_add(1, Ordering::SeqCst);
            Ok(Arc::new(MockClient(p.clone())))
        });

        let (make_net, closes) = Network::new("net.fetch https://api.example.test", make).unwrap();
        #[derive(Default)]
        struct FanOut;
        impl exact_app::__private::App for FanOut {
            fn call(
                self: std::rc::Rc<Self>,
                source: &str,
                args: Vec<exact_app::__private::Value>,
                _: Vec<exact_app::__private::RawTable>,
            ) -> exact_app::__private::Answering {
                let source = source.to_owned();
                Box::pin(async move {
                    match source.as_str() {
                        "burst" => {
                            let n = match args.first() {
                                Some(exact_app::__private::Value::Number(n)) => *n as usize,
                                _ => 0,
                            };
                            let results = exact_app::join_all((0..n).map(|i| {
                                exact_app::http::get(format!("https://api.example.test/{i}"))
                                    .timeout(std::time::Duration::from_secs(5))
                                    .send()
                            }))
                            .await;
                            let mut ok = 0usize;
                            for r in results {
                                if r?.status == 200 {
                                    ok += 1;
                                }
                            }
                            Ok(exact_app::__private::Value::Number(ok as f64).into())
                        }
                        "big" => {
                            let reply = exact_app::http::get("https://api.example.test/big")
                                .no_timeout()
                                .send()
                                .await?;
                            Ok(exact_app::__private::Value::Number(reply.body.len() as f64).into())
                        }
                        "reopen" => {
                            exact_app::reopen();
                            Ok(exact_app::__private::Value::Unit.into())
                        }
                        _ => Err(exact_app::Error::code("E_UNKNOWN", source)),
                    }
                })
            }
        }
        static LIB: std::sync::OnceLock<abi::Library> = std::sync::OnceLock::new();
        let lib = LIB.get_or_init(|| {
            exact_app::__private::library::<FanOut>(
                exact_app::__private::exports(&["burst", "big", "reopen"]),
                &[],
            )
        });
        let library = unsafe { Library::new(lib) }.unwrap();
        let carrier = Carrier::start(library, make_net);

        let (tx, rx) = mpsc::channel();
        carrier.ask(
            "burst",
            exact_plan::Value::list(vec![exact_plan::Value::Number(200.0)]).to_bytes(),
            Vec::new(),
            move |ans| {
                let _ = tx.send(ans);
            },
        );

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while pool.in_flight.lock().unwrap().len() < 200 {
            assert!(
                std::time::Instant::now() < deadline,
                "only {} requests reached transport",
                pool.in_flight.lock().unwrap().len()
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(pool.created.load(Ordering::SeqCst), 1);

        let pending = std::mem::take(&mut *pool.in_flight.lock().unwrap());
        assert_eq!(pending.len(), 200);
        for (_, (req, on_ev)) in pending {
            assert!(
                matches!(req.timeout, HopTimeout::LimitMs(ms) if (4000..=5000).contains(&ms)),
                "unexpected timeout: {:?}",
                req.timeout
            );
            assert!(!req.writes);
            emit_whole(&on_ev, 200, Vec::new(), b"ok".to_vec());
        }
        let ans = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(value(&ans), exact_plan::Value::Number(200.0));

        // Reply larger than 16 MiB succeeds on native hosts.
        let (tx2, rx2) = mpsc::channel();
        carrier.ask(
            "big",
            exact_plan::Value::list(vec![]).to_bytes(),
            Vec::new(),
            move |ans| {
                let _ = tx2.send(ans);
            },
        );
        let big_size = (16 << 20) + 4096;
        loop {
            if let Some((_, (req, on_ev))) = pool.in_flight.lock().unwrap().pop_first() {
                assert_eq!(req.timeout, HopTimeout::None);
                emit_whole(&on_ev, 200, Vec::new(), vec![b'z'; big_size]);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let ans = rx2
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(value(&ans), exact_plan::Value::Number(big_size as f64));

        // Reopening closes opening 1's client.
        let (tx3, rx3) = mpsc::channel();
        carrier.ask(
            "reopen",
            exact_plan::Value::list(vec![]).to_bytes(),
            Vec::new(),
            move |ans| {
                let _ = tx3.send(ans);
            },
        );
        rx3.recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while pool.dropped.load(Ordering::SeqCst) < 1 {
            assert!(
                std::time::Instant::now() < deadline,
                "client not dropped on reopen"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(pool.dropped.load(Ordering::SeqCst), 1);

        drop(closes);
        carrier.close();
    }

    #[test]
    fn streaming_reply_pulls_chunks_on_demand_and_full_duplex_upload_streams() {
        let pool = Arc::new(MockPoolState::default());
        let p = pool.clone();
        let make: Arc<MakeClient> = Arc::new(move || Ok(Arc::new(MockClient(p.clone()))));
        let (make_net, closes) = Network::new("net.fetch https://api.example.test", make).unwrap();

        #[derive(Default)]
        struct StreamApp;
        impl exact_app::__private::App for StreamApp {
            fn call(
                self: std::rc::Rc<Self>,
                source: &str,
                _: Vec<exact_app::__private::Value>,
                _: Vec<exact_app::__private::RawTable>,
            ) -> exact_app::__private::Answering {
                let source = source.to_owned();
                Box::pin(async move {
                    match source.as_str() {
                        "stream" => {
                            let (tx, body) = exact_app::http::body_channel();
                            exact_app::spawn(async move {
                                let _ = tx.send(b"up-1-".to_vec()).await;
                                let _ = tx.send(b"up-2".to_vec()).await;
                                tx.close();
                            });
                            let mut reply =
                                exact_app::http::post("https://api.example.test/duplex")
                                    .body_stream(body)
                                    .open()
                                    .await
                                    .map_err(|e| exact_app::Error::code("E_NET", said(e)))?;
                            let tag = reply.header("x-stream").unwrap_or("").to_owned();
                            let mut got = Vec::new();
                            while let Some(part) = reply.chunk().await? {
                                got.extend_from_slice(&part);
                            }
                            Ok(exact_app::__private::Value::Text(format!(
                                "{}:{}:{}",
                                reply.status,
                                tag,
                                String::from_utf8_lossy(&got)
                            ))
                            .into())
                        }
                        _ => Err(exact_app::Error::code("E_UNKNOWN", source)),
                    }
                })
            }
        }
        static LIB: std::sync::OnceLock<abi::Library> = std::sync::OnceLock::new();
        let lib = LIB.get_or_init(|| {
            exact_app::__private::library::<StreamApp>(
                exact_app::__private::exports(&["stream"]),
                &[],
            )
        });
        let library = unsafe { Library::new(lib) }.unwrap();
        let carrier = Carrier::start(library, make_net);

        let (tx, rx) = mpsc::channel();
        carrier.ask(
            "stream",
            exact_plan::Value::list(vec![]).to_bytes(),
            Vec::new(),
            move |a| {
                let _ = tx.send(a);
            },
        );

        let (hop_id, req, on_ev) = loop {
            if let Some((id, (req, ev))) = pool.in_flight.lock().unwrap().pop_first() {
                break (id, req, ev);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!(req.body, HopBody::Stream { length: None });
        assert!(req.writes);

        // Deliver head while upload is still open (full-duplex!).
        on_ev(HopEvent::Head {
            status: 200,
            headers: vec![("X-Stream".into(), "yes".into())],
        });
        // Demand upload bytes in two small windows to prove upload backpressure.
        on_ev(HopEvent::BodyWant { max_bytes: 5 });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while pool
            .pushed
            .lock()
            .unwrap()
            .get(&hop_id)
            .is_none_or(|(b, _)| b.len() < 5)
        {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(pool.pushed.lock().unwrap()[&hop_id].0, b"up-1-");
        assert!(!pool.pushed.lock().unwrap()[&hop_id].1);

        on_ev(HopEvent::BodyWant { max_bytes: 64 });
        while pool
            .pushed
            .lock()
            .unwrap()
            .get(&hop_id)
            .is_none_or(|(_, eof)| !eof)
        {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(pool.pushed.lock().unwrap()[&hop_id].0, b"up-1-up-2");

        // Deliver chunk 1 (not done): library must issue HTTP_READ to pull chunk 2!
        on_ev(HopEvent::Chunk {
            bytes: b"part-a-".to_vec(),
            done: false,
        });
        while pool
            .reads
            .lock()
            .unwrap()
            .get(&hop_id)
            .copied()
            .unwrap_or(0)
            < 1
        {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        on_ev(HopEvent::Chunk {
            bytes: b"part-b".to_vec(),
            done: true,
        });

        let ans = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(value(&ans), exact_plan::Value::str("200:yes:part-a-part-b"));

        drop(closes);
        carrier.close();
    }
}
